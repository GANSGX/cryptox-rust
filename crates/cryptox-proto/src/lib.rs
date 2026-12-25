//! `cryptox-proto` — Бинарные контракты и типизированные идентификаторы (IETF RFC 9562).
//!
//! Никакого текстового JSON + Base64 для сообщений: все сетевые пакеты кодируются
//! в компактный бинарный Protobuf (`prost`) с жесткой привязкой метаданных к AEAD AAD.

mod auth;
mod client_wire;
mod envelope;
mod error;
mod ids;
mod key_log;
mod keys;
mod persisted;
mod rpc;
mod services;

pub use auth::*;
pub use client_wire::*;
pub use envelope::*;
pub use error::*;
pub use ids::*;
pub use key_log::*;
pub use keys::*;
pub use persisted::*;
pub use rpc::*;
pub use services::*;

/// Максимальный допустимый размер одного бинарного конверта сообщения (1 МБ).
/// Защита от OOM DDoS по стандарту OWASP ASVS v5.0 Level 3 (V5).
pub const MAX_ENVELOPE_WIRE_BYTES: usize = 1024 * 1024;

/// Вложений в одном сообщении.
pub const MAX_MEDIA_PER_MESSAGE: usize = 10;

/// Максимально допустимое расхождение часов клиента в будущее относительно сервера (60 секунд).
/// Защита от атаки «Сообщение из 2099 года» (`Future Timestamp Poisoning`).
pub const MAX_FUTURE_CLOCK_SKEW_MS: u64 = 60_000;

/// Текущая версия бинарного протокола CryptoX.
pub const PROTOCOL_VERSION_V1: u32 = 1;

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn test_uuid_v7_monotonic_and_timestamp() {
        let id1 = MessageId::new_v7();
        let id2 = MessageId::new_v7();
        assert!(id2.timestamp_ms() >= id1.timestamp_ms());
        assert_eq!(MessageId::from_slice(&id1.to_vec()), Ok(id1));
    }

    #[test]
    fn test_deterministic_direct_channel_id_is_symmetric_and_tenant_isolated() {
        let tenant_a = TenantId::new_v7();
        let tenant_b = TenantId::new_v7();
        let alice = UserId::new_v7();
        let bob = UserId::new_v7();

        let chat_ab = ChannelId::deterministic_direct(tenant_a, alice, bob);
        let chat_ba = ChannelId::deterministic_direct(tenant_a, bob, alice);
        assert_eq!(
            chat_ab, chat_ba,
            "ChannelId должен совпадать независимо от порядка (Alice, Bob)"
        );

        let chat_other_tenant = ChannelId::deterministic_direct(tenant_b, alice, bob);
        assert_ne!(
            chat_ab, chat_other_tenant,
            "Разные компании должны иметь строго изолированные ChannelId"
        );
    }

    fn envelope() -> EncryptedEnvelope {
        EncryptedEnvelope {
            protocol_version: PROTOCOL_VERSION_V1,
            tenant_id: vec![1; 16],
            channel_id: vec![2; 16],
            message_id: vec![3; 16],
            sender_user_id: vec![4; 16],
            key_epoch: 1,
            media_ids: vec![vec![5; 16]; MAX_MEDIA_PER_MESSAGE],
            nonce: vec![6; 24],
            ciphertext: vec![7; 17],
            ed25519_signature: vec![8; 64],
            ..EncryptedEnvelope::default()
        }
    }

    #[test]
    fn an_envelope_with_any_wrong_field_is_refused() {
        assert_eq!(envelope().validate_structure(), Ok(()));
        let spoil: [fn(&mut EncryptedEnvelope); 12] = [
            |e| e.protocol_version = 2,
            |e| e.tenant_id.truncate(15),
            |e| e.channel_id.push(0),
            |e| e.message_id.clear(),
            |e| e.sender_user_id.truncate(1),
            |e| e.key_epoch = 0,
            |e| e.media_ids.push(vec![5; 16]),
            |e| e.media_ids[0].truncate(15),
            |e| e.nonce.truncate(12),
            |e| e.ciphertext.truncate(16),
            |e| e.ed25519_signature.truncate(63),
            |e| e.ed25519_signature.push(0),
        ];
        for (number, change) in spoil.iter().enumerate() {
            let mut bad = envelope();
            change(&mut bad);
            assert!(bad.validate_structure().is_err(), "поле {number}");
        }
    }

    #[test]
    fn oversized_messages_are_refused_before_decoding() {
        let huge = vec![0; MAX_ENVELOPE_WIRE_BYTES + 1];
        let too_large = |result: Result<(), ProtoError>| {
            assert!(matches!(result, Err(ProtoError::PayloadTooLarge { .. })));
        };
        too_large(EncryptedEnvelope::from_wire_bytes(&huge).map(drop));
        too_large(PublicKeyBundle::from_wire_bytes(&huge).map(drop));
        too_large(EncryptedVaultBlob::from_wire_bytes(&huge).map(drop));
        too_large(SignedSessionToken::from_wire_bytes(&huge[..2_049]).map(drop));
        let sent = envelope();
        assert_eq!(
            EncryptedEnvelope::from_wire_bytes(&sent.to_wire_bytes()),
            Ok(sent)
        );
    }

    proptest! {
        #[test]
        fn proptest_arbitrary_corrupted_bytes_never_panic_on_decode(random_bytes in proptest::collection::vec(any::<u8>(), 0..2048)) {
            // Любой мусор из сети должен безопасно возвращать Result, никогда не вызывая panic!
            let _ = EncryptedEnvelope::from_wire_bytes(&random_bytes);
            let _ = PublicKeyBundle::from_wire_bytes(&random_bytes);
            let _ = EncryptedVaultBlob::from_wire_bytes(&random_bytes);
            let _ = ChatKeyProto::from_wire_bytes(&random_bytes);
            let _ = PublicKeyChainProto::from_wire_bytes(&random_bytes);
            let _ = KeyLogProofProto::from_wire_bytes(&random_bytes);
            let _ = KeyLogAuditProto::from_wire_bytes(&random_bytes);
        }
    }
}
