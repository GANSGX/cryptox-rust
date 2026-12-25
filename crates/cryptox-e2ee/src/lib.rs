//! Сквозное шифрование на устройстве пользователя.
//!
//! - У аккаунта один главный секрет. Из него выводятся ключ подписи (Ed25519) и ключ, на который
//!   запечатывают ключи чатов (X-Wing: X25519 вместе с ML-KEM-768).
//! - На сервере главный секрет лежит в двух сейфах: один открывает пароль, другой ключ
//!   восстановления. Сами они на сервер не уходят (`OPAQUE`).
//! - Ключ чата случайный, запечатан каждому участнику (HPKE, RFC 9180) и подписан создателем.
//! - Сообщение шифруется ключом чата (`XChaCha20-Poly1305`) и подписывается отправителем.
//!
//! - Ключи аккаунта можно сменить: новые подписаны прежними, прежний секрет заперт новым.
//!
//! Все, что нужно для чтения истории, восстанавливается из данных сервера и главного секрета,
//! поэтому новое устройство видит переписку сразу после входа. Обратная сторона: кто получил
//! главный секрет, прочитает и старые сообщения.

mod account;
mod chat_key;
mod chat_key_ring;
mod error;
mod key_chain;
mod media;
mod message;
pub mod password;
mod primitives;
mod vault;

pub use account::{AccountKeys, verify_public_keys};
pub use chat_key::{
    ChatKey, create_chat_key, disproves_peer, open_chat_key, verify_chat_key_record,
};
pub use chat_key_ring::ChatKeyRing;
pub use error::E2eeError;
pub use key_chain::{KeyChain, verify_handover};
pub use media::{MEDIA_KEY_LEN, new_media_key, open_media_chunk, seal_media_chunk};
pub use message::{NewMessage, open_message, seal_message, verify_message_signature};
pub use vault::{open_previous_private_data, open_private_data, seal_private_data};
