//! Протокол между приложением и сервером: `POST /rpc/v1/client-wire` и события `/ws`.
//!
//! Текста сообщений, паролей и ключей в этих структурах нет: сервер получает их только
//! зашифрованными.

mod message;
mod ops;
mod request;
mod response;

pub use message::*;
pub use ops::*;
pub use request::*;
pub use response::*;
