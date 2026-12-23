//! Клиентский бинарный протокол Protobuf (`ClientWireOp`, конверты с медиа-вложениями и сессионные DTO).

use crate::{DeviceKeyPackageProto, SealedDeliveryProto, SealedItemProto};
use prost::Message;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
#[repr(i32)]
pub enum ClientWireOp {
    Unspecified = 0,
    Login = 1,
    Register = 2,
    SsoLogin = 3,
    RecoverPassword = 4,
    GetState = 5,
    SearchDirectory = 6,
    SendChatMessage = 7,
    FetchChatHistory = 8,
    MarkChatRead = 9,
    CloudSyncNewDevice = 10,
    CheckUsername = 11,
    EditChatMessage = 12,
    DeleteChatMessage = 13,
    SearchChatMessages = 14,
    UploadVoiceChunk = 15,
    FetchVoiceChunks = 16,
    DiscardVoiceUpload = 17,
    PublishKeyPackages = 18,
    ClaimKeyPackages = 19,
    SendSealed = 20,
    FetchSealed = 21,
}

impl ClientWireOp {
    #[must_use]
    pub const fn try_from_proto(val: i32) -> Option<Self> {
        match val {
            1 => Some(Self::Login),
            2 => Some(Self::Register),
            3 => Some(Self::SsoLogin),
            4 => Some(Self::RecoverPassword),
            5 => Some(Self::GetState),
            6 => Some(Self::SearchDirectory),
            7 => Some(Self::SendChatMessage),
            8 => Some(Self::FetchChatHistory),
            9 => Some(Self::MarkChatRead),
            10 => Some(Self::CloudSyncNewDevice),
            11 => Some(Self::CheckUsername),
            12 => Some(Self::EditChatMessage),
            13 => Some(Self::DeleteChatMessage),
            14 => Some(Self::SearchChatMessages),
            15 => Some(Self::UploadVoiceChunk),
            16 => Some(Self::FetchVoiceChunks),
            17 => Some(Self::DiscardVoiceUpload),
            18 => Some(Self::PublishKeyPackages),
            19 => Some(Self::ClaimKeyPackages),
            20 => Some(Self::SendSealed),
            21 => Some(Self::FetchSealed),
            _ => None,
        }
    }
}

/// Внутренняя E2EE-полезная нагрузка сообщения (текст/подпись + цитата + голосовое + медиа-вложения),
/// шифруемая внутри `EncryptedEnvelope.ciphertext` (`XChaCha20-Poly1305`) с магическим префиксом `CXR1`.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct E2eeRichMessagePayloadProto {
    #[prost(string, tag = "1")]
    pub text: String,
    #[prost(string, tag = "2")]
    pub reply_to_message_id_short: String,
    #[prost(string, tag = "3")]
    pub reply_to_sender: String,
    #[prost(string, tag = "4")]
    pub reply_to_text: String,
    #[prost(bool, tag = "5")]
    pub is_edited: bool,
    #[prost(string, tag = "6")]
    pub voice_media_id: String,
    #[prost(uint32, tag = "7")]
    pub voice_duration_ms: u32,
    #[prost(string, tag = "8")]
    pub voice_mime_type: String,
    #[prost(uint32, tag = "9")]
    pub voice_total_chunks: u32,
    #[prost(uint32, tag = "10")]
    pub voice_total_bytes: u32,
    #[prost(bytes = "vec", tag = "11")]
    pub voice_waveform: Vec<u8>,
    /// 32-символьный hex идентификатора медиа-вложения (`16B`).
    #[prost(string, tag = "12")]
    pub attachment_media_id: String,
    /// Тип вложения: `"photo" | "video" | "document" | "audio"`.
    #[prost(string, tag = "13")]
    pub attachment_kind: String,
    #[prost(string, tag = "14")]
    pub attachment_file_name: String,
    #[prost(string, tag = "15")]
    pub attachment_mime_type: String,
    #[prost(uint64, tag = "16")]
    pub attachment_total_bytes: u64,
    #[prost(uint32, tag = "17")]
    pub attachment_total_chunks: u32,
    #[prost(uint32, tag = "18")]
    pub attachment_width: u32,
    #[prost(uint32, tag = "19")]
    pub attachment_height: u32,
    #[prost(uint32, tag = "20")]
    pub attachment_duration_ms: u32,
    /// Компактное размытое превью (`<= 16 КБ`) внутри конверта для мгновенного показа пропорций фото/видео.
    #[prost(bytes = "vec", tag = "21")]
    pub attachment_thumb_jpeg: Vec<u8>,
}

impl E2eeRichMessagePayloadProto {
    pub const MAGIC_PREFIX: &'static [u8; 4] = b"CXR1";

    #[must_use]
    pub fn encode_prefixed(&self) -> Vec<u8> {
        if self.reply_to_message_id_short.is_empty()
            && self.reply_to_sender.is_empty()
            && self.reply_to_text.is_empty()
            && !self.is_edited
            && self.voice_media_id.is_empty()
            && self.attachment_media_id.is_empty()
        {
            return self.text.as_bytes().to_vec();
        }
        let body = self.encode_to_vec();
        let mut out = Vec::with_capacity(4 + body.len());
        out.extend_from_slice(Self::MAGIC_PREFIX);
        out.extend_from_slice(&body);
        out
    }

    #[must_use]
    pub fn decode_or_plain_utf8(raw_decrypted: &[u8]) -> Self {
        if raw_decrypted.starts_with(Self::MAGIC_PREFIX)
            && let Ok(parsed) = Self::decode(&raw_decrypted[4..])
        {
            return parsed;
        }
        Self {
            text: String::from_utf8_lossy(raw_decrypted).to_string(),
            ..Self::default()
        }
    }
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct ClientWireRequestProto {
    #[prost(enumeration = "ClientWireOp", tag = "1")]
    pub op: i32,
    #[prost(string, tag = "2")]
    pub caller_username: String,
    #[prost(string, tag = "3")]
    pub peer_username: String,
    #[prost(string, tag = "4")]
    pub email: String,
    #[prost(string, tag = "5")]
    pub display_name: String,
    #[prost(string, tag = "6")]
    pub password: String,
    #[prost(string, tag = "7")]
    pub recovery_key: String,
    #[prost(string, tag = "8")]
    pub domain: String,
    #[prost(string, tag = "9")]
    pub search_query: String,
    #[prost(string, tag = "10")]
    pub plaintext_message: String,
    #[prost(string, tag = "11")]
    pub target_message_id_short: String,
    #[prost(string, tag = "12")]
    pub reply_to_message_id_short: String,
    #[prost(string, tag = "13")]
    pub reply_to_sender: String,
    #[prost(string, tag = "14")]
    pub reply_to_text: String,
    #[prost(bool, tag = "15")]
    pub delete_for_everyone: bool,
    #[prost(uint64, tag = "16")]
    pub date_from_ms: u64,
    #[prost(uint64, tag = "17")]
    pub date_to_ms: u64,
    #[prost(string, tag = "18")]
    pub before_message_id_short: String,
    #[prost(uint32, tag = "19")]
    pub limit: u32,
    #[prost(string, tag = "20")]
    pub voice_media_id: String,
    #[prost(uint32, tag = "21")]
    pub voice_chunk_index: u32,
    #[prost(uint32, tag = "22")]
    pub voice_total_chunks: u32,
    #[prost(bytes = "vec", tag = "23")]
    pub voice_chunk_data: Vec<u8>,
    #[prost(uint32, tag = "24")]
    pub voice_duration_ms: u32,
    #[prost(string, tag = "25")]
    pub voice_mime_type: String,
    #[prost(uint32, tag = "26")]
    pub voice_total_bytes: u32,
    #[prost(bytes = "vec", tag = "27")]
    pub voice_waveform: Vec<u8>,
    #[prost(string, tag = "28")]
    pub attachment_media_id: String,
    #[prost(string, tag = "29")]
    pub attachment_kind: String,
    #[prost(string, tag = "30")]
    pub attachment_file_name: String,
    #[prost(string, tag = "31")]
    pub attachment_mime_type: String,
    #[prost(uint64, tag = "32")]
    pub attachment_total_bytes: u64,
    #[prost(uint32, tag = "33")]
    pub attachment_total_chunks: u32,
    #[prost(uint32, tag = "34")]
    pub attachment_width: u32,
    #[prost(uint32, tag = "35")]
    pub attachment_height: u32,
    #[prost(uint32, tag = "36")]
    pub attachment_duration_ms: u32,
    #[prost(bytes = "vec", tag = "37")]
    pub attachment_thumb_jpeg: Vec<u8>,
    /// Устройство вызывающего: владелец пакетов ключей или почтового ящика.
    #[prost(bytes = "vec", tag = "38")]
    pub device_id: Vec<u8>,
    #[prost(bytes = "vec", repeated, tag = "39")]
    pub key_packages: Vec<Vec<u8>>,
    /// Запасной многоразовый пакет ключей.
    #[prost(bytes = "vec", tag = "40")]
    pub last_resort_key_package: Vec<u8>,
    #[prost(message, repeated, tag = "41")]
    pub sealed_deliveries: Vec<SealedDeliveryProto>,
    /// Конверты до этого номера включительно устройство уже сохранило у себя.
    #[prost(uint64, tag = "42")]
    pub acknowledged_sequence: u64,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct ClientDirectoryPeerProto {
    #[prost(string, tag = "1")]
    pub username: String,
    #[prost(string, tag = "2")]
    pub display_name: String,
    #[prost(uint64, tag = "3")]
    pub key_version: u64,
    #[prost(uint64, tag = "4")]
    pub transparency_seq: u64,
    #[prost(string, tag = "5")]
    pub ed25519_pub_hex_short: String,
    #[prost(string, tag = "6")]
    pub x25519_pub_hex_short: String,
    #[prost(uint32, tag = "7")]
    pub device_number: u32,
    #[prost(uint64, tag = "8")]
    pub vault_version: u64,
    #[prost(bool, tag = "9")]
    pub is_online: bool,
    #[prost(uint64, tag = "10")]
    pub last_seen_ms: u64,
    /// Последнее сообщение чата. Заполняется в списке чатов.
    #[prost(message, optional, tag = "11")]
    pub last_message: Option<ClientDecryptedMessageItemProto>,
    #[prost(uint32, tag = "12")]
    pub unread_count: u32,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct ClientDecryptedMessageItemProto {
    #[prost(string, tag = "1")]
    pub sender_username: String,
    #[prost(uint64, tag = "2")]
    pub ratchet_step: u64,
    #[prost(string, tag = "3")]
    pub message_id_short: String,
    #[prost(uint64, tag = "4")]
    pub timestamp_ms: u64,
    #[prost(bool, tag = "5")]
    pub is_read_by_peer: bool,
    #[prost(string, tag = "6")]
    pub decrypted_text: String,
    #[prost(uint32, tag = "7")]
    pub wire_bytes_len: u32,
    #[prost(string, tag = "8")]
    pub nonce_hex: String,
    #[prost(string, tag = "9")]
    pub ciphertext_hex: String,
    #[prost(string, tag = "10")]
    pub signature_hex_short: String,
    #[prost(string, tag = "11")]
    pub reply_to_message_id_short: String,
    #[prost(string, tag = "12")]
    pub reply_to_sender: String,
    #[prost(string, tag = "13")]
    pub reply_to_text: String,
    #[prost(bool, tag = "14")]
    pub is_edited: bool,
    #[prost(string, tag = "15")]
    pub voice_media_id: String,
    #[prost(uint32, tag = "16")]
    pub voice_duration_ms: u32,
    #[prost(string, tag = "17")]
    pub voice_mime_type: String,
    #[prost(uint32, tag = "18")]
    pub voice_total_chunks: u32,
    #[prost(uint32, tag = "19")]
    pub voice_total_bytes: u32,
    #[prost(bytes = "vec", tag = "20")]
    pub voice_waveform: Vec<u8>,
    #[prost(string, tag = "21")]
    pub attachment_media_id: String,
    #[prost(string, tag = "22")]
    pub attachment_kind: String,
    #[prost(string, tag = "23")]
    pub attachment_file_name: String,
    #[prost(string, tag = "24")]
    pub attachment_mime_type: String,
    #[prost(uint64, tag = "25")]
    pub attachment_total_bytes: u64,
    #[prost(uint32, tag = "26")]
    pub attachment_total_chunks: u32,
    #[prost(uint32, tag = "27")]
    pub attachment_width: u32,
    #[prost(uint32, tag = "28")]
    pub attachment_height: u32,
    #[prost(uint32, tag = "29")]
    pub attachment_duration_ms: u32,
    #[prost(bytes = "vec", tag = "30")]
    pub attachment_thumb_jpeg: Vec<u8>,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct ClientWireResponseProto {
    #[prost(bool, tag = "1")]
    pub ok: bool,
    #[prost(string, tag = "2")]
    pub error_message: String,
    #[prost(string, tag = "3")]
    pub username: String,
    #[prost(string, tag = "4")]
    pub display_name: String,
    #[prost(string, tag = "5")]
    pub recovery_key: String,
    #[prost(string, tag = "6")]
    pub channel_id_hex: String,
    #[prost(uint32, tag = "7")]
    pub wire_bytes_len: u32,
    #[prost(uint64, tag = "8")]
    pub ratchet_step: u64,
    #[prost(uint32, tag = "9")]
    pub device_number: u32,
    #[prost(uint64, tag = "10")]
    pub vault_version: u64,
    #[prost(uint64, tag = "11")]
    pub storage_l1_hits: u64,
    #[prost(uint64, tag = "12")]
    pub storage_l2_reads: u64,
    #[prost(uint64, tag = "13")]
    pub storage_disk_commits: u64,
    #[prost(uint64, tag = "14")]
    pub storage_records_written: u64,
    #[prost(uint64, tag = "15")]
    pub absorbed_sidecar_failures: u64,
    #[prost(message, repeated, tag = "16")]
    pub peers: Vec<ClientDirectoryPeerProto>,
    #[prost(message, repeated, tag = "17")]
    pub messages: Vec<ClientDecryptedMessageItemProto>,
    #[prost(bool, tag = "18")]
    pub has_more: bool,
    #[prost(string, tag = "19")]
    pub next_before_message_id_short: String,
    #[prost(string, tag = "20")]
    pub voice_media_id: String,
    #[prost(bytes = "vec", repeated, tag = "21")]
    pub voice_chunks: Vec<Vec<u8>>,
    #[prost(uint32, tag = "22")]
    pub voice_total_chunks: u32,
    #[prost(message, repeated, tag = "23")]
    pub device_key_packages: Vec<DeviceKeyPackageProto>,
    #[prost(message, repeated, tag = "24")]
    pub sealed_items: Vec<SealedItemProto>,
    /// Сколько одноразовых пакетов ключей осталось у устройства.
    #[prost(uint32, tag = "25")]
    pub key_packages_left: u32,
    /// Устройство уже публиковало запасной пакет ключей.
    #[prost(bool, tag = "26")]
    pub is_device_known: bool,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct ClientWireWsEventProto {
    #[prost(string, tag = "1")]
    pub event_type: String,
    #[prost(string, tag = "2")]
    pub sender: String,
    #[prost(string, tag = "3")]
    pub recipient: String,
    #[prost(uint32, tag = "4")]
    pub wire_bytes_len: u32,
    #[prost(uint64, tag = "5")]
    pub timestamp_ms: u64,
}
