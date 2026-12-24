//! Открытый журнал ключей: заголовок, доказательства и то, что помнит устройство.

use crate::{ProtoError, keys::decode_limited, push_field};
use prost::Message;

/// Состояние журнала, подписанное сервером.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct KeyLogHeadProto {
    /// Поколение журнала: время последнего восстановления из копии или 1, если их не было.
    #[prost(uint64, tag = "1")]
    pub generation: u64,
    /// Число записанных состояний каталога.
    #[prost(uint64, tag = "2")]
    pub size: u64,
    /// Корень дерева всех состояний каталога (RFC 6962).
    #[prost(bytes = "vec", tag = "3")]
    pub tree_root: Vec<u8>,
    /// Последнее состояние каталога, оно же последний лист дерева.
    #[prost(message, optional, tag = "4")]
    pub latest: Option<KeyLogEntryProto>,
    /// Ключ, которым сервер прячет имена в журнале (VRF).
    #[prost(bytes = "vec", tag = "5")]
    pub vrf_public_key: Vec<u8>,
    /// Ключ подписи журнала (Ed25519). Устройство запоминает его при первом знакомстве.
    #[prost(bytes = "vec", tag = "6")]
    pub log_public_key: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub signature: Vec<u8>,
    /// Все восстановления из копии, от старых к новым. Скрыть или переписать их нельзя.
    #[prost(message, repeated, tag = "8")]
    pub restores: Vec<KeyLogRestoreProto>,
}

/// Базу восстановили из копии: записи журнала после `kept_size` потеряны.
#[derive(Clone, Copy, PartialEq, Eq, Message)]
pub struct KeyLogRestoreProto {
    #[prost(uint64, tag = "1")]
    pub generation: u64,
    #[prost(uint64, tag = "2")]
    pub kept_size: u64,
}

/// Одно состояние каталога ключей.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct KeyLogEntryProto {
    #[prost(bytes = "vec", tag = "1")]
    pub directory_root: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub published_at_ms: u64,
}

impl KeyLogEntryProto {
    /// Байты листа дерева.
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = b"cryptox.key-log.entry.v1".to_vec();
        push_field(&mut buf, &self.directory_root);
        push_field(&mut buf, &self.published_at_ms.to_be_bytes());
        buf
    }
}

impl KeyLogHeadProto {
    #[must_use]
    pub fn canonical_signing_bytes(&self) -> Vec<u8> {
        let latest = self.latest.as_ref();
        let mut buf = b"cryptox.key-log.head.v1".to_vec();
        for field in [
            self.generation.to_be_bytes().as_slice(),
            &self.size.to_be_bytes(),
            &self.tree_root,
            &latest
                .map(KeyLogEntryProto::canonical_bytes)
                .unwrap_or_default(),
            &self.vrf_public_key,
            &self.log_public_key,
        ] {
            push_field(&mut buf, field);
        }
        for restore in &self.restores {
            push_field(&mut buf, &restore.generation.to_be_bytes());
            push_field(&mut buf, &restore.kept_size.to_be_bytes());
        }
        buf
    }

    #[must_use]
    pub fn view(&self) -> KeyLogViewProto {
        KeyLogViewProto {
            generation: self.generation,
            size: self.size,
            tree_root: self.tree_root.clone(),
        }
    }
}

/// Каким журнал видит одно устройство. Едет внутри зашифрованных сообщений: по нему собеседники
/// сверяют, что сервер показывает им один и тот же журнал.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct KeyLogViewProto {
    #[prost(uint64, tag = "1")]
    pub generation: u64,
    #[prost(uint64, tag = "2")]
    pub size: u64,
    #[prost(bytes = "vec", tag = "3")]
    pub tree_root: Vec<u8>,
}

/// Состояние журнала, которое устройство проверило.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct KeyLogCheckpointProto {
    #[prost(message, optional, tag = "1")]
    pub view: Option<KeyLogViewProto>,
    /// Когда увидело впервые, по часам устройства.
    #[prost(uint64, tag = "2")]
    pub seen_at_ms: u64,
}

/// То, что устройство помнит о журнале между запусками.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct KeyLogMemoryProto {
    /// От старых к новым. Старые нужны, чтобы после восстановления из копии доказать общую часть.
    #[prost(message, repeated, tag = "4")]
    pub checkpoints: Vec<KeyLogCheckpointProto>,
    #[prost(message, repeated, tag = "5")]
    pub restores: Vec<KeyLogRestoreProto>,
    /// Когда устройство последний раз видело журнал целым, по его часам.
    #[prost(uint64, tag = "6")]
    pub last_seen_ms: u64,
    #[prost(bytes = "vec", tag = "2")]
    pub log_public_key: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub vrf_public_key: Vec<u8>,
}

/// Что устройство уже проверило: с этих мест сервер доказывает рост журнала.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct KeyLogKnownProto {
    #[prost(uint64, tag = "1")]
    pub generation: u64,
    /// От новых к старым.
    #[prost(uint64, repeated, tag = "2")]
    pub sizes: Vec<u64>,
}

/// Журнал только дополнен с размера `from_size`.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct KeyLogGrowthProto {
    #[prost(uint64, tag = "1")]
    pub from_size: u64,
    #[prost(bytes = "vec", tag = "2")]
    pub proof: Vec<u8>,
}

/// Ответ журнала. Деревья доказательств закодированы библиотеками `akd` и `ct-merkle`.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct KeyLogProofProto {
    #[prost(message, optional, tag = "1")]
    pub head: Option<KeyLogHeadProto>,
    /// Последнее состояние каталога действительно лежит в дереве.
    #[prost(bytes = "vec", tag = "2")]
    pub latest_inclusion: Vec<u8>,
    /// Рост с размеров, которые помнит устройство.
    #[prost(message, repeated, tag = "8")]
    pub growth: Vec<KeyLogGrowthProto>,
    /// То же для размера, который видел собеседник.
    #[prost(bytes = "vec", tag = "4")]
    pub peer_consistency: Vec<u8>,
    /// Действующие ключи собеседника.
    #[prost(bytes = "vec", tag = "5")]
    pub lookup: Vec<u8>,
    /// Все ключи, которые когда-либо числились за самим владельцем.
    #[prost(bytes = "vec", tag = "6")]
    pub history: Vec<u8>,
}

/// Доказательство, что очередное состояние каталога только добавило записи.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct KeyLogAuditProto {
    #[prost(message, optional, tag = "1")]
    pub head: Option<KeyLogHeadProto>,
    /// Номер первого из `entries`.
    #[prost(uint64, tag = "2")]
    pub first_epoch: u64,
    #[prost(message, repeated, tag = "3")]
    pub entries: Vec<KeyLogEntryProto>,
    /// По одному на каждую запись из `entries`.
    #[prost(bytes = "vec", repeated, tag = "4")]
    pub inclusions: Vec<Vec<u8>>,
    /// Переходы между соседними `entries`.
    #[prost(bytes = "vec", tag = "5")]
    pub append_only: Vec<u8>,
}

macro_rules! from_wire {
    ($($name:ty),+) => {$(
        impl $name {
            pub fn from_wire_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
                decode_limited(bytes)
            }
        }
    )+};
}
from_wire!(
    KeyLogViewProto,
    KeyLogMemoryProto,
    KeyLogProofProto,
    KeyLogAuditProto
);
