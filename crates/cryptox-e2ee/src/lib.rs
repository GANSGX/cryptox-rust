//! Сквозное шифрование на устройстве пользователя.
//!
//! Чат представлен группой MLS (RFC 9420), ее участники: устройства собеседников. Сервер получает
//! от этого крейта только непрозрачные байты: пакеты ключей, приглашения и сообщения.
//!
//! Состояние устройства меняется после каждой операции. Его надо сохранить (`Device::export_state`)
//! до того, как результат уйдет в сеть: иначе после перезапуска ключ сообщения использовался бы дважды.

mod device;
mod error;
mod identity;
mod safety_code;
mod state;

pub use device::{Device, Incoming, KeyPackageBatch, StartedChat};
pub use error::E2eeError;
pub use identity::{DEVICE_ID_LEN, DeviceIdentity};
