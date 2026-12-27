//! Аккаунт на устройстве: регистрация, вход и сброс пароля.

use super::{
    HttpReply, TestServer,
    device::{PASSWORD, clock},
    request,
};
use cryptox_e2ee::{
    AccountKeys, KeyChain, first_private_version,
    password::{Enrollment, Login, UnlockedLogin, new_recovery_key},
    seal_private_data,
};
use cryptox_proto::{
    AuthRequestProto, AuthResponseProto, ClientWireOp, ClientWireRequestProto,
    ClientWireResponseProto, CredentialKind, EncryptedVaultBlob, PublicKeyChainProto, TenantId,
};
use prost::Message;
use std::sync::Arc;

fn with_auth(op: ClientWireOp, user: &str, auth: AuthRequestProto) -> ClientWireRequestProto {
    ClientWireRequestProto {
        auth: Some(auth),
        ..request(op, user)
    }
}

/// Личные данные, с которых начинаются эти ключи аккаунта.
pub fn first_private_data(keys: &AccountKeys) -> EncryptedVaultBlob {
    let version = first_private_version(keys.public().key_version);
    seal_private_data(keys, version, &[]).unwrap()
}

fn step(resp: ClientWireResponseProto) -> Result<AuthResponseProto, String> {
    if resp.ok {
        Ok(resp.auth.unwrap())
    } else {
        Err(resp.error_message)
    }
}

impl TestServer {
    pub fn keys_of(&self, user: &str) -> Arc<AccountKeys> {
        Arc::clone(&self.accounts.lock().unwrap()[user])
    }

    fn unlock(&self, keys: AccountKeys) {
        let name = keys.public().username.clone();
        self.accounts.lock().unwrap().insert(name, Arc::new(keys));
    }

    /// Регистрирует пользователя и возвращает его ключ восстановления.
    pub async fn register(&self, user: &str) -> String {
        let email = format!("{user}@mail.ru");
        self.try_register(user, &email).await.unwrap()
    }

    pub async fn try_register(&self, user: &str, email: &str) -> Result<String, String> {
        let (keys, request, recovery_key) = self.prepare_register(user, email).await?;
        let done = self.proto(request).await;
        if !done.ok {
            return Err(done.error_message);
        }
        self.unlock(keys);
        Ok(recovery_key)
    }

    /// Ключи, последний запрос регистрации и ключ восстановления.
    pub async fn prepare_register(
        &self,
        user: &str,
        email: &str,
    ) -> Result<(AccountKeys, ClientWireRequestProto, String), String> {
        let recovery_key = new_recovery_key();
        let (password, first) = Enrollment::start(CredentialKind::Password, PASSWORD).unwrap();
        let (recovery, second) =
            Enrollment::start(CredentialKind::RecoveryKey, &recovery_key).unwrap();
        let started = AuthRequestProto {
            opaque_message: first,
            opaque_recovery_message: second,
            email: email.to_string(),
            ..AuthRequestProto::default()
        };
        let reply = self
            .proto(with_auth(ClientWireOp::StartRegister, user, started))
            .await;
        let reply = step(reply)?;

        let tenant = TenantId::from_slice(&reply.tenant_id).unwrap();
        let keys = AccountKeys::generate(tenant, user, clock()).unwrap();
        let password = password.finish(&keys, &reply.opaque_message).unwrap();
        let recovery = recovery
            .finish(&keys, &reply.opaque_recovery_message)
            .unwrap();
        let finished = AuthRequestProto {
            opaque_message: password.record,
            opaque_recovery_message: recovery.record,
            email: email.to_string(),
            display_name: user.to_uppercase(),
            public_keys: Some(keys.public().clone()),
            password_vault: Some(password.vault),
            recovery_vault: Some(recovery.vault),
            ..AuthRequestProto::default()
        };
        let request = ClientWireRequestProto {
            private_data: Some(first_private_data(&keys)),
            ..with_auth(ClientWireOp::FinishRegister, user, finished)
        };
        Ok((keys, request, recovery_key))
    }

    /// Первый шаг и доказательство для второго.
    pub async fn prove(
        &self,
        login: &str,
        kind: CredentialKind,
        secret: &str,
    ) -> Result<(UnlockedLogin, AuthRequestProto), String> {
        let (flow, message) = Login::start(kind, secret).unwrap();
        let started = AuthRequestProto {
            credential: kind as i32,
            opaque_message: message,
            ..AuthRequestProto::default()
        };
        let reply = self
            .proto(with_auth(ClientWireOp::StartLogin, login, started))
            .await;
        let reply = step(reply)?;
        let (unlocked, proof) = flow
            .finish(&reply.opaque_message)
            .map_err(|e| e.to_string())?;
        let finished = AuthRequestProto {
            credential: kind as i32,
            login_id: reply.login_id,
            opaque_message: proof,
            ..AuthRequestProto::default()
        };
        Ok((unlocked, finished))
    }

    /// Вход на новом устройстве: ключи берутся только из сейфа на сервере.
    pub async fn login(&self, login: &str, password: &str) -> Result<String, String> {
        let kind = CredentialKind::Password;
        let (unlocked, finish) = self.prove(login, kind, password).await?;
        let done = self
            .proto(with_auth(ClientWireOp::FinishLogin, login, finish))
            .await;
        if !done.ok {
            return Err(done.error_message);
        }
        self.unlock(open_vault(&unlocked, &done));
        Ok(done.username)
    }

    /// Принимает ли сервер начало входа с этой cookie устройства.
    pub async fn may_start_login(&self, user: &str, device_cookie: &str) -> bool {
        let (_, message) = Login::start(CredentialKind::Password, PASSWORD).unwrap();
        let started = AuthRequestProto {
            opaque_message: message,
            ..AuthRequestProto::default()
        };
        let headers = format!("Cookie: {device_cookie}\r\n");
        let reply = self
            .proto_with(
                &headers,
                &with_auth(ClientWireOp::StartLogin, user, started),
            )
            .await;
        ClientWireResponseProto::decode(reply.body.as_slice())
            .unwrap()
            .ok
    }

    /// Последний шаг входа с произвольными заголовками.
    pub async fn login_reply(&self, user: &str, headers: &str) -> HttpReply {
        let kind = CredentialKind::Password;
        let (_, finish) = self.prove(user, kind, PASSWORD).await.unwrap();
        self.proto_with(headers, &with_auth(ClientWireOp::FinishLogin, user, finish))
            .await
    }

    /// Вход по ключу восстановления, новый пароль и новые ключи аккаунта.
    pub async fn recover(&self, user: &str, key: &str, password: &str) -> Result<(), String> {
        let kind = CredentialKind::RecoveryKey;
        let (unlocked, finish) = self.prove(user, kind, key).await?;
        let done = self
            .proto(with_auth(ClientWireOp::FinishLogin, user, finish))
            .await;
        if !done.ok {
            return Err(done.error_message);
        }
        let keys = open_vault(&unlocked, &done).rotate().unwrap();
        let finished = self
            .prepare_reset(user, &keys, key, password, done.auth.unwrap().login_id)
            .await?;
        let request = ClientWireRequestProto {
            private_data: Some(first_private_data(&keys)),
            ..with_auth(ClientWireOp::FinishPasswordReset, user, finished)
        };
        let done = self.proto(request).await;
        if !done.ok {
            return Err(done.error_message);
        }
        self.unlock(keys);
        Ok(())
    }

    /// Смена пароля в настройках: последний запрос, в котором доказан старый пароль.
    pub async fn prepare_password_change(
        &self,
        user: &str,
        old: &str,
        new: &str,
    ) -> Result<ClientWireRequestProto, String> {
        let (flow, message) = Login::start(CredentialKind::Password, old).unwrap();
        let (password, first) = Enrollment::start(CredentialKind::Password, new).unwrap();
        let started = AuthRequestProto {
            opaque_message: message,
            opaque_new_password: first,
            ..AuthRequestProto::default()
        };
        let op = ClientWireOp::StartPasswordChange;
        let reply = step(self.proto(with_auth(op, user, started)).await)?;
        let (_, proof) = flow
            .finish(&reply.opaque_message)
            .map_err(|e| e.to_string())?;
        let password = password
            .finish(&self.keys_of(user), &reply.opaque_new_password)
            .unwrap();
        let finished = AuthRequestProto {
            login_id: reply.login_id,
            opaque_message: proof,
            opaque_new_password: password.record,
            password_vault: Some(password.vault),
            ..AuthRequestProto::default()
        };
        Ok(with_auth(
            ClientWireOp::FinishPasswordChange,
            user,
            finished,
        ))
    }

    /// Все для последнего шага смены пароля.
    pub async fn prepare_reset(
        &self,
        user: &str,
        keys: &AccountKeys,
        recovery_key: &str,
        password: &str,
        ticket: Vec<u8>,
    ) -> Result<AuthRequestProto, String> {
        let (password, first) = Enrollment::start(CredentialKind::Password, password).unwrap();
        let (recovery, second) =
            Enrollment::start(CredentialKind::RecoveryKey, recovery_key).unwrap();
        let started = AuthRequestProto {
            login_id: ticket.clone(),
            opaque_message: first,
            opaque_recovery_message: second,
            ..AuthRequestProto::default()
        };
        let op = ClientWireOp::StartPasswordReset;
        let reply = step(self.proto(with_auth(op, user, started)).await)?;
        let password = password.finish(keys, &reply.opaque_message).unwrap();
        let recovery = recovery
            .finish(keys, &reply.opaque_recovery_message)
            .unwrap();
        Ok(AuthRequestProto {
            login_id: ticket,
            opaque_message: password.record,
            opaque_recovery_message: recovery.record,
            public_keys: Some(keys.public().clone()),
            password_vault: Some(password.vault),
            recovery_vault: Some(recovery.vault),
            previous_master: keys.previous_masters().last().cloned(),
            ..AuthRequestProto::default()
        })
    }
}

pub fn open_vault(unlocked: &UnlockedLogin, done: &ClientWireResponseProto) -> AccountKeys {
    let auth = done.auth.as_ref().unwrap();
    // Те же байты прошли бы через сеть и в браузере
    let public = done.public_keys.as_ref().unwrap().encode_to_vec();
    let public = PublicKeyChainProto::decode(public.as_slice()).unwrap();
    unlocked
        .open_vault(
            &KeyChain::verify(&public).unwrap(),
            &auth.previous_masters.as_ref().unwrap().vaults,
            auth.vault.as_ref().unwrap(),
        )
        .unwrap()
}
