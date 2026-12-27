//! Ключи чата: создание, выдача участникам и проверка.

use crate::{
    AccountKeys, E2eeError, KeyChain,
    account::verify_signature_with,
    primitives::{Secret, derive, random},
    verify_public_keys,
};
use cryptox_proto::{ChannelId, ChatKeyMemberProto, ChatKeyProto, PublicKeyBundle, TenantId};
use hpke::{
    Deserializable as _, Kem, OpModeR, OpModeS, Serializable as _, aead::ChaCha20Poly1305,
    kdf::HkdfSha256, kem::XWing, single_shot_open, single_shot_seal,
};
use zeroize::Zeroizing;

/// Открытый ключ чата в памяти устройства.
pub struct ChatKey {
    pub(crate) channel_id: Vec<u8>,
    pub(crate) message_key: Secret,
    epoch: u32,
    created_at_ms: u64,
    /// Ключи участников, на которые он выдан. Только их подписи годятся для сообщений.
    pub(crate) mine: PublicKeyBundle,
    pub(crate) peer: PublicKeyBundle,
}

impl ChatKey {
    fn new(
        record: &ChatKeyProto,
        raw: &Secret,
        mine: &PublicKeyBundle,
        peer: &PublicKeyBundle,
    ) -> Self {
        Self {
            channel_id: record.channel_id.clone(),
            message_key: derive("cryptox 2026 chat messages v1", raw.as_slice()),
            epoch: record.epoch,
            created_at_ms: record.created_at_ms,
            mine: mine.clone(),
            peer: peer.clone(),
        }
    }

    #[must_use]
    pub const fn epoch(&self) -> u32 {
        self.epoch
    }

    #[must_use]
    pub const fn created_at_ms(&self) -> u64 {
        self.created_at_ms
    }

    /// Выдан ли он на действующие ключи обоих. Иначе пора создать следующий.
    #[must_use]
    pub fn is_current(&self, me: &AccountKeys, peer: &KeyChain) -> bool {
        self.mine == *me.public() && self.peer == *peer.current()
    }
}

/// Организация и номер личного чата. Ключи обоих участников проверяются. В чате с самим собой
/// оба участника это один человек.
fn direct_channel(
    first: &PublicKeyBundle,
    second: &PublicKeyBundle,
) -> Result<(TenantId, ChannelId), E2eeError> {
    let (tenant, first_id) = verify_public_keys(first)?;
    let (other_tenant, second_id) = verify_public_keys(second)?;
    if tenant != other_tenant {
        return Err(E2eeError::UntrustedKeys);
    }
    let channel = ChannelId::deterministic_direct(tenant, first_id, second_id);
    Ok((tenant, channel))
}

fn sorted_members<'a>(
    me: &'a PublicKeyBundle,
    peer: &'a PublicKeyBundle,
) -> [&'a PublicKeyBundle; 2] {
    if me.user_id < peer.user_id {
        [me, peer]
    } else {
        [peer, me]
    }
}

/// Создает ключ чата номер `epoch` и запечатывает его обоим участникам.
pub fn create_chat_key(
    me: &AccountKeys,
    peer: &PublicKeyBundle,
    epoch: u32,
    now_ms: u64,
) -> Result<(ChatKeyProto, ChatKey), E2eeError> {
    let (tenant, channel) = direct_channel(me.public(), peer)?;
    let members = sorted_members(me.public(), peer);
    let mut record = ChatKeyProto {
        tenant_id: tenant.to_vec(),
        channel_id: channel.to_vec(),
        epoch,
        created_at_ms: now_ms,
        creator_user_id: me.public().user_id.clone(),
        members: members
            .iter()
            .map(|keys| ChatKeyMemberProto {
                user_id: keys.user_id.clone(),
                fingerprint: keys.fingerprint().to_vec(),
                ..ChatKeyMemberProto::default()
            })
            .collect(),
        signature: Vec::new(),
    };
    let context = record.canonical_context();
    let raw: Secret = Zeroizing::new(random());
    for (member, keys) in record.members.iter_mut().zip(members) {
        let public = <XWing as Kem>::PublicKey::from_bytes(&keys.sealing_public_key)
            .map_err(|_| E2eeError::UntrustedKeys)?;
        let (encapsulated, sealed) = single_shot_seal::<ChaCha20Poly1305, HkdfSha256, XWing>(
            &OpModeS::Base,
            &public,
            &context,
            raw.as_slice(),
            &member.user_id,
        )
        .map_err(|_| E2eeError::Internal)?;
        member.encapsulated_key = encapsulated.to_bytes().to_vec();
        member.sealed_key = sealed;
    }
    record.signature = me.sign(&record.canonical_signing_bytes());
    let key = ChatKey::new(&record, &raw, me.public(), peer);
    Ok((record, key))
}

/// Длина ключа, запечатанного X-Wing: 1088 байт ML-KEM-768 и 32 байта X25519.
const ENCAPSULATED_LEN: usize = 1_120;
/// 32 байта ключа и 16 байт проверки.
const SEALED_LEN: usize = 48;

/// Проверяет открытую часть ключа чата: он создан одним из двух участников и выдан ровно
/// им обоим, причем на указанные здесь ключи. Доступно и серверу: открыть поля он не может, но
/// длину сверяет, иначе под видом ключа можно хранить что угодно.
pub fn verify_chat_key_record(
    first: &PublicKeyBundle,
    second: &PublicKeyBundle,
    record: &ChatKeyProto,
) -> Result<(), E2eeError> {
    let (tenant, channel) = direct_channel(first, second)?;
    let members = sorted_members(first, second);
    let is_expected = record.tenant_id == tenant.to_vec()
        && record.channel_id == channel.to_vec()
        && record.epoch > 0
        && record.members.len() == members.len()
        && record.members.iter().zip(members).all(|(member, keys)| {
            member.user_id == keys.user_id
                && member.fingerprint == keys.fingerprint()
                && member.encapsulated_key.len() == ENCAPSULATED_LEN
                && member.sealed_key.len() == SEALED_LEN
        });
    let creator = members
        .into_iter()
        .find(|keys| keys.user_id == record.creator_user_id);
    let (true, Some(creator)) = (is_expected, creator) else {
        return Err(E2eeError::UntrustedKeys);
    };
    verify_signature_with(
        creator,
        &record.canonical_signing_bytes(),
        &record.signature,
    )
}

/// Доказывает ли этот ключ чата, что `peer` подменен: владелец сам когда-то выдал его на другие
/// ключи собеседника. Подделать такую запись не может ни сервер, ни вор пароля: сервер
/// принимает ключи чатов только для настоящих участников.
#[must_use]
pub fn disproves_peer(me: &AccountKeys, peer: &KeyChain, record: &ChatKeyProto) -> bool {
    let names_another = record.members.iter().any(|member| {
        member.user_id != me.public().user_id && peer.find(&member.fingerprint).is_none()
    });
    let signed = record.canonical_signing_bytes();
    names_another
        && me
            .chain()
            .versions()
            .any(|keys| verify_signature_with(keys, &signed, &record.signature).is_ok())
}

/// Проверяет и открывает ключ чата с `peer`. Подходят и прежние ключи участников: ими
/// запечатана история.
pub fn open_chat_key(
    me: &AccountKeys,
    peer: &KeyChain,
    record: &ChatKeyProto,
) -> Result<ChatKey, E2eeError> {
    let named = |chain: &KeyChain| {
        record
            .members
            .iter()
            .find_map(|member| chain.find(&member.fingerprint).cloned())
            .ok_or(E2eeError::UntrustedKeys)
    };
    let (mine, theirs) = (named(me.chain())?, named(peer)?);
    verify_chat_key_record(&mine, &theirs, record)?;
    let private = me
        .sealing_key(mine.key_version)
        .ok_or(E2eeError::UntrustedKeys)?;
    let sealed = record
        .members
        .iter()
        .find(|member| member.user_id == mine.user_id)
        .ok_or(E2eeError::UntrustedKeys)?;
    let encapsulated = <XWing as Kem>::EncappedKey::from_bytes(&sealed.encapsulated_key)
        .map_err(|_| E2eeError::Undecryptable)?;
    let raw = Zeroizing::new(
        single_shot_open::<ChaCha20Poly1305, HkdfSha256, XWing>(
            &OpModeR::Base,
            private,
            &encapsulated,
            &record.canonical_context(),
            &sealed.sealed_key,
            &sealed.user_id,
        )
        .map_err(|_| E2eeError::Undecryptable)?,
    );
    let raw: [u8; 32] = raw
        .as_slice()
        .try_into()
        .map_err(|_| E2eeError::Undecryptable)?;
    Ok(ChatKey::new(record, &Zeroizing::new(raw), &mine, &theirs))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_record_with_extra_data_is_rejected() {
        let now = 1_790_000_000_000;
        let tenant = TenantId::from_parts(now, [7; 10]);
        let person = |name| AccountKeys::generate(tenant, name, now).unwrap();
        let (anna, boris) = (person("anna"), person("boris"));
        let (record, _) = create_chat_key(&anna, boris.public(), 1, now).unwrap();
        let check = |change: fn(&mut ChatKeyMemberProto)| {
            let mut record = record.clone();
            change(&mut record.members[1]);
            // Участник чата может подписать что угодно
            record.signature = anna.sign(&record.canonical_signing_bytes());
            verify_chat_key_record(anna.public(), boris.public(), &record)
        };
        assert!(check(|_| ()).is_ok());
        assert!(check(|member| member.sealed_key = vec![7; 250_000]).is_err());
        assert!(check(|member| member.encapsulated_key.push(0)).is_err());
        assert!(check(|member| member.sealed_key.clear()).is_err());
    }
}
