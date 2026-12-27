//! Содержимое сообщения. Шифруется на устройстве, сервер эту структуру не видит.

use prost::Message;

#[derive(Clone, PartialEq, Eq, Message)]
pub struct MessagePayloadProto {
    #[prost(string, tag = "1")]
    pub text: String,
    #[prost(string, tag = "2")]
    pub reply_to_message_id: String,
    #[prost(string, tag = "3")]
    pub reply_to_sender: String,
    #[prost(string, tag = "4")]
    pub reply_to_text: String,
    #[prost(message, optional, tag = "5")]
    pub voice: Option<VoicePayloadProto>,
    #[prost(message, optional, tag = "6")]
    pub attachment: Option<AttachmentPayloadProto>,
    /// Каким журнал ключей видит отправитель.
    #[prost(message, optional, tag = "7")]
    pub key_log: Option<crate::KeyLogViewProto>,
    /// Имя автора, если сообщение переслано. Его вписал тот, кто переслал: доказательством
    /// авторства оно не служит.
    #[prost(string, tag = "8")]
    pub forwarded_from: String,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct VoicePayloadProto {
    #[prost(string, tag = "1")]
    pub media_id: String,
    /// Ключ, которым зашифрованы фрагменты.
    #[prost(bytes = "vec", tag = "2")]
    pub media_key: Vec<u8>,
    #[prost(uint32, tag = "3")]
    pub duration_ms: u32,
    #[prost(string, tag = "4")]
    pub mime_type: String,
    #[prost(uint32, tag = "5")]
    pub total_chunks: u32,
    #[prost(uint32, tag = "6")]
    pub total_bytes: u32,
    #[prost(bytes = "vec", tag = "7")]
    pub waveform: Vec<u8>,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct AttachmentPayloadProto {
    #[prost(string, tag = "1")]
    pub media_id: String,
    #[prost(bytes = "vec", tag = "2")]
    pub media_key: Vec<u8>,
    /// `photo`, `video`, `animation` (короткое видео без звука), `document` или `audio`.
    #[prost(string, tag = "3")]
    pub kind: String,
    #[prost(string, tag = "4")]
    pub file_name: String,
    #[prost(string, tag = "5")]
    pub mime_type: String,
    #[prost(uint64, tag = "6")]
    pub total_bytes: u64,
    #[prost(uint32, tag = "7")]
    pub total_chunks: u32,
    #[prost(uint32, tag = "8")]
    pub width: u32,
    #[prost(uint32, tag = "9")]
    pub height: u32,
    #[prost(uint32, tag = "10")]
    pub duration_ms: u32,
    /// Картинка для показа до загрузки файла: размытое фото или кадр видео.
    #[prost(bytes = "vec", tag = "11")]
    pub thumb_jpeg: Vec<u8>,
}
