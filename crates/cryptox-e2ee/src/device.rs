//! Устройство пользователя: ключи, чаты, шифрование и расшифровка.

use crate::{
    DEVICE_ID_LEN, DeviceIdentity, E2eeError, error::crypto, safety_code, state::DeviceState,
};
use openmls::prelude::{
    BasicCredential, Ciphersuite, CredentialWithKey, GroupId, KeyPackage, KeyPackageIn, MlsGroup,
    MlsGroupCreateConfig, MlsGroupJoinConfig, MlsMessageBodyIn, MlsMessageIn,
    PURE_CIPHERTEXT_WIRE_FORMAT_POLICY, ProcessedMessageContent, ProtocolVersion,
    SenderRatchetConfiguration, StagedWelcome,
    tls_codec::{Deserialize, Serialize},
};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::OpenMlsProvider;
use std::sync::PoisonError;
use zeroize::Zeroizing;

/// ChaCha20 выбран вместо AES: в браузере нет доступа к аппаратному AES, а программный медленнее.
const SUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_CHACHA20POLY1305_SHA256_Ed25519;
/// Длина сообщения округляется до этого числа байт, чтобы по ней нельзя было угадать текст.
const PADDING: usize = 128;
/// Сколько сообщений одного отправителя может прийти не по порядку.
const OUT_OF_ORDER: u32 = 64;
const MAX_SKIPPED: u32 = 2_000;
const MAX_KEY_PACKAGES: usize = 100;

pub struct Device {
    identity: DeviceIdentity,
    provider: OpenMlsRustCrypto,
    signer: SignatureKeyPair,
}

/// Открытые ключи, которые устройство публикует на сервере, чтобы ему могли написать.
pub struct KeyPackageBatch {
    /// Каждый пакет годится для одного нового чата.
    pub one_time: Vec<Vec<u8>>,
    /// Запасной многоразовый пакет на случай, если одноразовые закончились.
    pub last_resort: Option<Vec<u8>>,
}

pub struct StartedChat {
    pub chat_id: Vec<u8>,
    /// Приглашение для всех устройств, чьи пакеты ключей были переданы.
    pub welcome: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Incoming {
    pub sender: DeviceIdentity,
    pub plaintext: Vec<u8>,
}

fn ratchet_config() -> SenderRatchetConfiguration {
    SenderRatchetConfiguration::new(OUT_OF_ORDER, MAX_SKIPPED)
}

fn members_of(group: &MlsGroup) -> Result<Vec<DeviceIdentity>, E2eeError> {
    group
        .members()
        .map(|m| DeviceIdentity::from_credential(&m.credential))
        .collect()
}

impl Device {
    pub fn create(username: &str, device_id: [u8; DEVICE_ID_LEN]) -> Result<Self, E2eeError> {
        let provider = OpenMlsRustCrypto::default();
        let signer = SignatureKeyPair::new(SUITE.signature_algorithm()).map_err(crypto)?;
        signer.store(provider.storage()).map_err(crypto)?;
        Ok(Self {
            identity: DeviceIdentity::new(username, device_id)?,
            provider,
            signer,
        })
    }

    #[must_use]
    pub fn identity(&self) -> &DeviceIdentity {
        &self.identity
    }

    /// Закрытые части остаются в состоянии устройства, поэтому запасной пакет создается один раз.
    pub fn create_key_packages(
        &self,
        one_time: usize,
        with_last_resort: bool,
    ) -> Result<KeyPackageBatch, E2eeError> {
        if one_time > MAX_KEY_PACKAGES {
            return Err(E2eeError::InvalidInput("количество пакетов ключей"));
        }
        Ok(KeyPackageBatch {
            one_time: (0..one_time)
                .map(|_| self.key_package(false))
                .collect::<Result<_, _>>()?,
            last_resort: with_last_resort
                .then(|| self.key_package(true))
                .transpose()?,
        })
    }

    /// Создает чат с устройствами пользователя `peer`. В `key_packages` могут быть и другие
    /// устройства самого владельца. Пакет с любым другим именем отклоняется: сервер мог его подменить.
    pub fn start_chat(
        &self,
        peer: &str,
        key_packages: &[Vec<u8>],
    ) -> Result<StartedChat, E2eeError> {
        let packages = key_packages
            .iter()
            .map(|raw| self.verify_key_package(peer, raw))
            .collect::<Result<Vec<_>, _>>()?;
        if packages.is_empty() {
            return Err(E2eeError::InvalidInput("нет устройств собеседника"));
        }
        let config = MlsGroupCreateConfig::builder()
            .ciphersuite(SUITE)
            .wire_format_policy(PURE_CIPHERTEXT_WIRE_FORMAT_POLICY)
            .padding_size(PADDING)
            .sender_ratchet_configuration(ratchet_config())
            .use_ratchet_tree_extension(true)
            .build();
        let mut group = MlsGroup::new(&self.provider, &self.signer, &config, self.credential())
            .map_err(crypto)?;
        let (_commit, welcome, _info) = group
            .add_members(&self.provider, &self.signer, &packages)
            .map_err(crypto)?;
        group.merge_pending_commit(&self.provider).map_err(crypto)?;
        Ok(StartedChat {
            chat_id: group.group_id().as_slice().to_vec(),
            welcome: welcome.to_bytes().map_err(crypto)?,
        })
    }

    /// Принимает приглашение от `inviter` и возвращает идентификатор чата. В чате не должно быть
    /// никого, кроме устройств приглашающего и владельца.
    pub fn join_chat(&self, inviter: &str, welcome: &[u8]) -> Result<Vec<u8>, E2eeError> {
        let message =
            MlsMessageIn::tls_deserialize_exact(welcome).map_err(|_| E2eeError::Undecryptable)?;
        let MlsMessageBodyIn::Welcome(welcome) = message.extract() else {
            return Err(E2eeError::Undecryptable);
        };
        let config = MlsGroupJoinConfig::builder()
            .wire_format_policy(PURE_CIPHERTEXT_WIRE_FORMAT_POLICY)
            .padding_size(PADDING)
            .sender_ratchet_configuration(ratchet_config())
            .use_ratchet_tree_extension(true)
            .build();
        let staged = StagedWelcome::new_from_welcome(&self.provider, &config, welcome, None)
            .map_err(|_| E2eeError::Undecryptable)?;
        let sender = staged
            .welcome_sender()
            .map_err(|_| E2eeError::Undecryptable)?;
        if DeviceIdentity::from_credential(sender.credential())?.username != inviter {
            return Err(E2eeError::UntrustedKeyPackage);
        }
        for member in staged.members() {
            self.check_owner(
                inviter,
                &DeviceIdentity::from_credential(&member.credential)?,
            )?;
        }
        let group = staged.into_group(&self.provider).map_err(crypto)?;
        Ok(group.group_id().as_slice().to_vec())
    }

    pub fn encrypt(&self, chat_id: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, E2eeError> {
        self.group(chat_id)?
            .create_message(&self.provider, &self.signer, plaintext)
            .map_err(crypto)?
            .to_bytes()
            .map_err(crypto)
    }

    pub fn decrypt(&self, chat_id: &[u8], ciphertext: &[u8]) -> Result<Incoming, E2eeError> {
        let mut group = self.group(chat_id)?;
        let message = MlsMessageIn::tls_deserialize_exact(ciphertext)
            .map_err(|_| E2eeError::Undecryptable)?
            .try_into_protocol_message()
            .map_err(|_| E2eeError::Undecryptable)?;
        let processed = group
            .process_message(&self.provider, message)
            .map_err(|_| E2eeError::Undecryptable)?;
        let sender = DeviceIdentity::from_credential(processed.credential())?;
        match processed.into_content() {
            ProcessedMessageContent::ApplicationMessage(message) => Ok(Incoming {
                sender,
                plaintext: message.into_bytes(),
            }),
            // Изменение состава чата пока не поддержано и молча не применяется
            _ => Err(E2eeError::Undecryptable),
        }
    }

    pub fn members(&self, chat_id: &[u8]) -> Result<Vec<DeviceIdentity>, E2eeError> {
        members_of(&self.group(chat_id)?)
    }

    /// Код для личной сверки с собеседником.
    pub fn safety_code(&self, chat_id: &[u8]) -> Result<String, E2eeError> {
        let members = self
            .group(chat_id)?
            .members()
            .map(|m| {
                let identity = DeviceIdentity::from_credential(&m.credential)?;
                Ok((identity.to_bytes(), m.signature_key))
            })
            .collect::<Result<_, E2eeError>>()?;
        Ok(safety_code::compute(members))
    }

    /// Все секреты устройства. Хранить только в зашифрованном виде.
    #[must_use]
    pub fn export_state(&self) -> Zeroizing<Vec<u8>> {
        let records = self
            .provider
            .storage()
            .values
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        DeviceState::encode(
            &self.identity.username,
            &self.identity.device_id,
            self.signer.public(),
            &records,
        )
    }

    pub fn import_state(raw: &[u8]) -> Result<Self, E2eeError> {
        let state = DeviceState::decode(raw)?;
        let provider = OpenMlsRustCrypto::default();
        *provider
            .storage()
            .values
            .write()
            .unwrap_or_else(PoisonError::into_inner) = state.records;
        let signer = SignatureKeyPair::read(
            provider.storage(),
            &state.signature_public,
            SUITE.signature_algorithm(),
        )
        .ok_or(E2eeError::CorruptState)?;
        Ok(Self {
            identity: DeviceIdentity::new(&state.username, state.device_id)
                .map_err(|_| E2eeError::CorruptState)?,
            provider,
            signer,
        })
    }

    fn credential(&self) -> CredentialWithKey {
        CredentialWithKey {
            credential: BasicCredential::new(self.identity.to_bytes()).into(),
            signature_key: self.signer.to_public_vec().into(),
        }
    }

    fn key_package(&self, last_resort: bool) -> Result<Vec<u8>, E2eeError> {
        let mut builder = KeyPackage::builder();
        if last_resort {
            builder = builder.mark_as_last_resort();
        }
        builder
            .build(SUITE, &self.provider, &self.signer, self.credential())
            .map_err(crypto)?
            .key_package()
            .tls_serialize_detached()
            .map_err(crypto)
    }

    fn verify_key_package(&self, peer: &str, raw: &[u8]) -> Result<KeyPackage, E2eeError> {
        let package = KeyPackageIn::tls_deserialize_exact(raw)
            .map_err(|_| E2eeError::UntrustedKeyPackage)?
            .validate(self.provider.crypto(), ProtocolVersion::Mls10)
            .map_err(|_| E2eeError::UntrustedKeyPackage)?;
        let identity = DeviceIdentity::from_credential(package.leaf_node().credential())?;
        if package.ciphersuite() != SUITE || identity == self.identity {
            return Err(E2eeError::UntrustedKeyPackage);
        }
        self.check_owner(peer, &identity)?;
        Ok(package)
    }

    fn check_owner(&self, peer: &str, identity: &DeviceIdentity) -> Result<(), E2eeError> {
        if identity.username == peer || identity.username == self.identity.username {
            Ok(())
        } else {
            Err(E2eeError::UntrustedKeyPackage)
        }
    }

    fn group(&self, chat_id: &[u8]) -> Result<MlsGroup, E2eeError> {
        MlsGroup::load(self.provider.storage(), &GroupId::from_slice(chat_id))
            .map_err(crypto)?
            .ok_or(E2eeError::UnknownChat)
    }
}
