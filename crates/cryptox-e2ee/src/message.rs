//! Шифрование и проверка сообщений.

use crate::{
    AccountKeys, ChatKey, E2eeError,
    account::verify_signature_with,
    primitives::{open, random, seal},
};
use cryptox_proto::{EncryptedEnvelope, MessageId, PROTOCOL_VERSION_V1, PublicKeyBundle};
use zeroize::Zeroizing;

/// Размер содержимого округляется до этого числа байт, чтобы по нему нельзя было угадать текст.
const PADDING: usize = 128;
const LEN_PREFIX: usize = 4;

pub struct NewMessage<'a> {
    pub payload: &'a [u8],
    /// Идентификаторы вложений: по ним сервер удаляет файлы вместе с сообщением.
    pub media_ids: Vec<Vec<u8>>,
}

fn pad(payload: &[u8]) -> Result<Zeroizing<Vec<u8>>, E2eeError> {
    let len = u32::try_from(payload.len()).map_err(|_| E2eeError::InvalidInput("сообщение"))?;
    let size = (LEN_PREFIX + payload.len()).next_multiple_of(PADDING);
    let mut out = Zeroizing::new(Vec::with_capacity(size));
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(payload);
    out.resize(size, 0);
    Ok(out)
}

fn unpad(padded: &[u8]) -> Result<Vec<u8>, E2eeError> {
    let (len, rest) = padded
        .split_first_chunk::<LEN_PREFIX>()
        .ok_or(E2eeError::Undecryptable)?;
    usize::try_from(u32::from_be_bytes(*len))
        .ok()
        .and_then(|len| rest.get(..len))
        .map(<[u8]>::to_vec)
        .ok_or(E2eeError::Undecryptable)
}

/// Шифрует сообщение. Для правки передается прежний конверт: номер сообщения сохраняется.
pub fn seal_message(
    me: &AccountKeys,
    key: &ChatKey,
    message: NewMessage<'_>,
    replaces: Option<&EncryptedEnvelope>,
    now_ms: u64,
) -> Result<EncryptedEnvelope, E2eeError> {
    if key.mine != *me.public() {
        return Err(E2eeError::InvalidInput("ключ чата выдан на прежние ключи"));
    }
    let (message_id, revision) = match replaces {
        Some(old) => (old.message_id.clone(), old.revision.saturating_add(1)),
        None => (MessageId::from_parts(now_ms, random()).to_vec(), 0),
    };
    let mut envelope = EncryptedEnvelope {
        protocol_version: PROTOCOL_VERSION_V1,
        tenant_id: me.public().tenant_id.clone(),
        channel_id: key.channel_id.clone(),
        message_id,
        sender_user_id: me.public().user_id.clone(),
        key_epoch: key.epoch(),
        revision,
        media_ids: message.media_ids,
        ..EncryptedEnvelope::default()
    };
    let (nonce, ciphertext) = seal(
        &key.message_key,
        &envelope.canonical_aad(),
        &pad(message.payload)?,
    )?;
    envelope.nonce = nonce.to_vec();
    envelope.ciphertext = ciphertext;
    envelope.ed25519_signature = me.sign(&envelope.canonical_signing_bytes());
    envelope.validate_structure()?;
    Ok(envelope)
}

/// Проверяет подпись отправителя. Доступно и серверу: содержимое для этого не нужно.
pub fn verify_message_signature(
    sender: &PublicKeyBundle,
    envelope: &EncryptedEnvelope,
) -> Result<(), E2eeError> {
    if envelope.sender_user_id != sender.user_id || envelope.tenant_id != sender.tenant_id {
        return Err(E2eeError::BadSignature);
    }
    verify_signature_with(
        sender,
        &envelope.canonical_signing_bytes(),
        &envelope.ed25519_signature,
    )
}

/// Проверяет отправителя и расшифровывает сообщение.
pub fn open_message(key: &ChatKey, envelope: &EncryptedEnvelope) -> Result<Vec<u8>, E2eeError> {
    envelope.validate_structure()?;
    if envelope.channel_id != key.channel_id || envelope.key_epoch != key.epoch() {
        return Err(E2eeError::Undecryptable);
    }
    let is_mine = envelope.sender_user_id == key.mine.user_id;
    verify_message_signature(if is_mine { &key.mine } else { &key.peer }, envelope)?;
    unpad(&open(
        &key.message_key,
        &envelope.nonce,
        &envelope.canonical_aad(),
        &envelope.ciphertext,
    )?)
}
