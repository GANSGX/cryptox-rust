//! Типизированные идентификаторы (`UUIDv7`).

use crate::{MAX_FUTURE_CLOCK_SKEW_MS, ProtoError};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use uuid::Uuid;

/// Макрос для создания строго типизированных 16-байтных идентификаторов (Newtype Pattern),
/// чтобы компилятор Rust физически не позволил перепутать `UserId`, `ChannelId` и `TenantId`.
macro_rules! define_typed_id {
    ($name:ident, $doc:expr) => {
        #[doc = $doc]
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
        )]
        pub struct $name(pub Uuid);

        impl $name {
            /// Создает новый монотонно возрастающий по времени идентификатор `UUIDv7` (IETF RFC 9562).
            #[must_use]
            pub fn new_v7() -> Self {
                Self(Uuid::now_v7())
            }

            /// `UUIDv7` с заданным временем: на устройстве часы сверены с сервером, а не системные.
            #[must_use]
            pub const fn from_parts(timestamp_ms: u64, random: [u8; 10]) -> Self {
                Self(uuid::Builder::from_unix_timestamp_millis(timestamp_ms, &random).into_uuid())
            }

            /// Возвращает сырые 16 байт идентификатора для бинарной передачи по сети.
            #[must_use]
            pub const fn as_bytes(&self) -> &[u8; 16] {
                self.0.as_bytes()
            }

            /// Преобразует в `Vec<u8>` (16 байт) для записи в Protobuf-поле.
            #[must_use]
            pub fn to_vec(self) -> Vec<u8> {
                self.0.as_bytes().to_vec()
            }

            /// Восстанавливает типизированный ID из байтового среза (ровно 16 байт).
            pub fn from_slice(bytes: &[u8]) -> Result<Self, ProtoError> {
                let arr: [u8; 16] = bytes
                    .try_into()
                    .map_err(|_| ProtoError::InvalidUuidLength(bytes.len()))?;
                Ok(Self(Uuid::from_bytes(arr)))
            }

            /// Извлекает встроенный Unix-таймстемп в миллисекундах напрямую из первых 48 бит UUIDv7 за O(1).
            #[must_use]
            pub const fn timestamp_ms(&self) -> u64 {
                let b = self.0.as_bytes();
                ((b[0] as u64) << 40)
                    | ((b[1] as u64) << 32)
                    | ((b[2] as u64) << 24)
                    | ((b[3] as u64) << 16)
                    | ((b[4] as u64) << 8)
                    | (b[5] as u64)
            }

            /// Сравнение за константное время (`subtle::ConstantTimeEq`) для защиты от Timing Attacks.
            #[must_use]
            pub fn ct_eq_id(&self, other: &Self) -> bool {
                self.0.as_bytes().ct_eq(other.0.as_bytes()).into()
            }

            /// Проверяет, что идентификатор не сгенерирован со злонамеренным таймстемпом из далекого будущего
            /// (защита от `UUIDv7 Future Timestamp Poisoning`).
            pub fn validate_not_in_future(&self, now_ms: u64) -> Result<(), ProtoError> {
                let os_now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(now_ms);
                let effective_now = now_ms.max(os_now_ms);
                let ts = self.timestamp_ms();
                if ts > effective_now.saturating_add(MAX_FUTURE_CLOCK_SKEW_MS) {
                    return Err(ProtoError::InvalidUuidV7OrTimestamp(
                        "UUIDv7 timestamp exceeds allowed future clock skew window",
                    ));
                }
                Ok(())
            }
        }
    };
}

define_typed_id!(
    TenantId,
    "Идентификатор компании-арендатора (Multi-Tenancy Isolation)."
);

define_typed_id!(
    UserId,
    "Неизменяемый идентификатор сотрудника (вместо мутабельного @username)."
);

define_typed_id!(
    DeviceId,
    "Идентификатор конкретного клиентского устройства сотрудника."
);

define_typed_id!(
    ChannelId,
    "Идентификатор личного диалога или корпоративного канала."
);

define_typed_id!(
    MessageId,
    "Идентификатор сообщения UUIDv7 (используется для идемпотентности и курсорной пагинации без OFFSET)."
);

define_typed_id!(
    TokenId,
    "Уникальный идентификатор сессионного токена (UUIDv7) для мгновенного точечного отзыва при увольнении."
);

define_typed_id!(
    ChallengeId,
    "Одноразовый идентификатор криптографического челленджа входа (защита от Replay-атак)."
);

impl ChannelId {
    /// Детерминированно вычисляет неизменяемый 16-байтный `ChannelId` для личного чата (1-на-1)
    /// между двумя сотрудниками внутри одной организации (`tenant_id`).
    ///
    /// В отличие от старого `cryptox` (`alice_bob`), этот ID не ломается при смене `@username`
    /// и криптографически изолирован между разными компаниями (`tenant_id`).
    #[must_use]
    pub fn deterministic_direct(tenant_id: TenantId, user_a: UserId, user_b: UserId) -> Self {
        let (first, second) = if user_a.as_bytes() <= user_b.as_bytes() {
            (user_a, user_b)
        } else {
            (user_b, user_a)
        };

        let mut hasher = blake3::Hasher::new_derive_key("cryptox.direct-channel-id.v1");
        hasher.update(tenant_id.as_bytes());
        hasher.update(first.as_bytes());
        hasher.update(second.as_bytes());
        let hash = hasher.finalize();

        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&hash.as_bytes()[..16]);
        Self(Uuid::from_bytes(bytes))
    }
}
