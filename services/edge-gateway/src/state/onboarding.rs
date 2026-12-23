//! Создание аккаунта и смена пароля.

use super::{ClientDeviceEnclave, GatewayState};
use cryptox_core::{Argon2Profile, CloudKeyVault, UserIdentity};
use cryptox_proto::{
    CipherSuiteId, DeviceId, EncryptedVaultBlob, PersistedUserAccountProto, RegisterUserRequest,
    UserId,
};
use dashmap::{DashMap, mapref::entry::Entry};
use rand_core::{OsRng, RngCore};
use std::sync::{
    Arc, RwLock,
    atomic::{AtomicU64, Ordering},
};

const DEMO_PASSWORD: &str = "CryptoX#Enterprise#2026";
const DEMO_EMPLOYEES: [(&str, &str); 4] = [
    ("alice_ceo", "Алиса (CEO / Генеральный директор)"),
    ("bob_architect", "Боб (Principal System Architect)"),
    ("charlie_sec", "Чарли (Директор ИБ / CISO)"),
    ("dmitry_backend", "Дмитрий (Lead Rust Engineer)"),
];

pub struct NewAccount<'a> {
    pub username: &'a str,
    pub display_name: &'a str,
    pub email: &'a str,
    pub password: &'a str,
}

/// 80 бит случайности: 16 символов по 5 бит.
fn generate_recovery_key() -> String {
    const CHARSET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
    let mut rnd = [0u8; 16];
    OsRng.fill_bytes(&mut rnd);
    let mut key = String::from("CX");
    for (idx, byte) in rnd.iter().enumerate() {
        if idx % 4 == 0 {
            key.push('-');
        }
        key.push(char::from(CHARSET[usize::from(*byte) % CHARSET.len()]));
    }
    key
}

impl GatewayState {
    /// Ключ восстановления случайный (80 бит), перебор ему не грозит, поэтому дорогой `Argon2id` не нужен.
    pub(super) const fn recovery_key_profile() -> Argon2Profile {
        Argon2Profile {
            m_cost_kib: 256,
            t_cost: 1,
            p_cost: 1,
        }
    }

    /// Создает аккаунт. Возвращает имя пользователя и ключ восстановления.
    pub fn create_account(&self, new: &NewAccount<'_>) -> Result<(String, String), String> {
        let username = new
            .username
            .trim()
            .trim_start_matches('@')
            .to_ascii_lowercase();
        if self.client_enclaves.contains_key(&username) {
            return Err("Имя пользователя уже занято".to_string());
        }
        // Почта резервируется до создания аккаунта, иначе две одновременные регистрации заняли бы ее обе
        if !new.email.is_empty() {
            match self.email_to_username.entry(new.email.to_string()) {
                Entry::Occupied(_) => {
                    return Err(
                        "Аккаунт с такой электронной почтой уже зарегистрирован".to_string()
                    );
                }
                Entry::Vacant(slot) => {
                    slot.insert(username.clone());
                }
            }
        }
        let created = self.create_reserved_account(&username, new);
        if created.is_err() && !new.email.is_empty() {
            self.email_to_username
                .remove_if(new.email, |_, owner| *owner == username);
        }
        created.map(|recovery_key| (username, recovery_key))
    }

    fn create_reserved_account(
        &self,
        username: &str,
        new: &NewAccount<'_>,
    ) -> Result<String, String> {
        let now_ms = Self::now_ms();
        let (user_id, device_id) = (UserId::new_v7(), DeviceId::new_v7());
        let identity = UserIdentity::generate(
            self.tenant_id,
            user_id,
            device_id,
            CipherSuiteId::X25519XChaCha20Poly1305Blake3,
            1,
        );
        let bundle = identity.export_public_bundle().map_err(|e| e.to_string())?;
        let (vault, auth_key) = self.seal_password_vault(&identity, new.password, 1)?;
        let recovery_key = generate_recovery_key();
        let recovery_vault = CloudKeyVault::seal_to_cloud_blob(
            &identity,
            &[],
            recovery_key.as_bytes(),
            1,
            Self::recovery_key_profile(),
        )
        .map_err(|e| e.to_string())?;

        let auth = self.gateway.auth_service();
        auth.register_user(RegisterUserRequest {
            tenant_id: self.tenant_id.to_vec(),
            user_id: user_id.to_vec(),
            username: username.to_string(),
            auth_verifying_key: auth_key.to_vec(),
            public_key_bundle: Some(bundle.clone()),
            initial_vault_blob: Some(vault.clone()),
        })
        .map_err(|e| e.to_string())?;
        let token = auth
            .mint_restored_session_token(self.tenant_id, user_id, device_id, now_ms)
            .map_err(|e| e.to_string())?;
        let entry = self
            .gateway
            .directory_service()
            .publish_or_rotate_entry(
                &token,
                username,
                new.display_name,
                bundle.clone(),
                now_ms + 1,
            )
            .map_err(|e| e.to_string())?;

        let account = PersistedUserAccountProto {
            tenant_id: self.tenant_id.to_vec(),
            user_id: user_id.to_vec(),
            username: username.to_string(),
            display_name: new.display_name.to_string(),
            email: new.email.to_string(),
            auth_verifying_key: auth_key.to_vec(),
            public_key_bundle: Some(bundle),
            password_vault_blob: Some(vault),
            recovery_key: recovery_key.clone(),
            recovery_vault_blob: Some(recovery_vault.clone()),
            ..PersistedUserAccountProto::default()
        };
        if let Some(storage) = &self.disk_storage {
            storage
                .put_directory_entries_batch(&[(*entry).clone()])
                .and_then(|()| storage.put_user_account(&account))
                .map_err(|e| {
                    tracing::error!(error = %e, "не удалось сохранить новый аккаунт");
                    "Не удалось сохранить аккаунт".to_string()
                })?;
        }
        self.persisted_accounts
            .insert(username.to_string(), account);
        self.client_enclaves.insert(
            username.to_string(),
            Arc::new(ClientDeviceEnclave {
                username: username.to_string(),
                display_name: new.display_name.to_string(),
                identity,
                service_token: RwLock::new(token),
                device_number: 1,
                vault_version: AtomicU64::new(1),
                recovery_key: recovery_key.clone(),
                recovery_vault_blob: recovery_vault,
                sessions: DashMap::new(),
            }),
        );
        Ok(recovery_key)
    }

    fn seal_password_vault(
        &self,
        identity: &UserIdentity,
        password: &str,
        version: u64,
    ) -> Result<(EncryptedVaultBlob, [u8; 32]), String> {
        let profile = self.password_profile;
        let vault =
            CloudKeyVault::seal_to_cloud_blob(identity, &[], password.as_bytes(), version, profile)
                .map_err(|e| e.to_string())?;
        let auth_key = CloudKeyVault::derive_auth_verifying_key(
            password.as_bytes(),
            &vault.argon2_salt,
            profile,
        )
        .map_err(|e| e.to_string())?;
        Ok((vault, auth_key))
    }

    /// Перешифровывает сейф под пароль с текущими параметрами `Argon2id`. Возвращает новую версию сейфа.
    pub fn set_password(
        &self,
        enclave: &ClientDeviceEnclave,
        password: &str,
    ) -> Result<u64, String> {
        let version = enclave
            .vault_version
            .load(Ordering::SeqCst)
            .saturating_add(1);
        let (vault, auth_key) = self.seal_password_vault(&enclave.identity, password, version)?;
        // Сначала диск: если запись не удалась, в памяти остается прежний пароль
        self.update_account(&enclave.username, |acc| {
            acc.auth_verifying_key = auth_key.to_vec();
            acc.password_vault_blob = Some(vault.clone());
        })?;
        self.gateway
            .auth_service()
            .rotate_password_and_vault(self.tenant_id, &enclave.username, &auth_key, vault)
            .map_err(|e| e.to_string())?;
        enclave.vault_version.store(version, Ordering::SeqCst);
        Ok(version)
    }

    pub(super) fn create_demo_accounts(&self) -> Result<(), String> {
        for (username, display_name) in DEMO_EMPLOYEES {
            if !self.client_enclaves.contains_key(username) {
                self.create_account(&NewAccount {
                    username,
                    display_name,
                    email: "",
                    password: DEMO_PASSWORD,
                })?;
            }
        }
        Ok(())
    }
}
