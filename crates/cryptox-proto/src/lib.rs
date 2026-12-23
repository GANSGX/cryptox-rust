//! `cryptox-proto` — Бинарные контракты и типизированные идентификаторы (IETF RFC 9562 / RFC 9750).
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
