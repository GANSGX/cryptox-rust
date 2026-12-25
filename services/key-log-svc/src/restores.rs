//! Записи о восстановлении базы из копии.
//!
//! Приложения помнят все прошлые восстановления и не верят журналу, в котором их нет. В копии,
//! снятой до восстановления, их и нет, поэтому список хранится еще и отдельно от базы.

use crate::{ENTRY_PREFIX, LogServiceError};
use cryptox_keylog::MIN_RESTORE_GAP_MS;
use cryptox_proto::{KeyLogRestoreProto, TenantId};
use cryptox_storage::EncryptedStorageEngine;

const RESTORES_KEY: &[u8] = b"restores";
/// Время и корень первой записи журнала.
const LOG_ID_LEN: usize = 40;

/// Список восстановлений вместе с журналом, к которому он относится.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreHistory {
    log_id: [u8; LOG_ID_LEN],
    restores: Vec<KeyLogRestoreProto>,
}

impl RestoreHistory {
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        [self.log_id.as_slice(), &encode(&self.restores)].concat()
    }

    pub fn from_bytes(raw: &[u8]) -> Result<Self, LogServiceError> {
        let (log_id, list) = raw
            .split_first_chunk::<LOG_ID_LEN>()
            .ok_or(LogServiceError::Corrupted)?;
        Ok(Self {
            log_id: *log_id,
            restores: decode(list)?,
        })
    }
}

pub struct Restored {
    /// С этого времени приложения примут восстановление: чаще, чем раз в `MIN_RESTORE_GAP_MS`,
    /// они их не принимают.
    pub accepted_from_ms: u64,
    /// Передается следующему восстановлению. Пусто, если журнала в копии еще не было.
    pub history: Option<RestoreHistory>,
}

/// Записывает в журнал, что базу восстановили из копии: приложения видели более позднее состояние
/// и иначе решили бы, что журнал переписан. `remembered`: список после прошлого восстановления.
pub fn record_restore(
    storage: &EncryptedStorageEngine,
    tenant_id: TenantId,
    remembered: Option<&RestoreHistory>,
    now_ms: u64,
) -> Result<Restored, LogServiceError> {
    let entries = storage.scan_key_log(tenant_id, &[ENTRY_PREFIX])?;
    let Some(first) = entries.first() else {
        return Ok(Restored {
            accepted_from_ms: now_ms,
            history: None,
        });
    };
    let log_id = first
        .as_slice()
        .try_into()
        .map_err(|_| LogServiceError::Corrupted)?;
    let mut restores = read_restores(storage, tenant_id)?;
    if let Some(known) = remembered.filter(|known| known.log_id == log_id)
        && !restores.starts_with(&known.restores)
    {
        restores.clone_from(&known.restores);
    }
    let kept_size = entries.len() as u64;
    let mut generation = now_ms;
    if let Some(last) = restores.last() {
        if kept_size < last.kept_size {
            return Err(LogServiceError::OlderThanRestored);
        }
        generation = now_ms.max(last.generation.saturating_add(MIN_RESTORE_GAP_MS));
    }
    restores.push(KeyLogRestoreProto {
        generation,
        kept_size,
    });
    storage.put_key_log_records(tenant_id, &[(RESTORES_KEY.to_vec(), encode(&restores))])?;
    Ok(Restored {
        accepted_from_ms: generation,
        history: Some(RestoreHistory { log_id, restores }),
    })
}

pub(crate) fn read_restores(
    storage: &EncryptedStorageEngine,
    tenant_id: TenantId,
) -> Result<Vec<KeyLogRestoreProto>, LogServiceError> {
    let raw = storage.get_key_log_record(tenant_id, RESTORES_KEY)?;
    decode(&raw.unwrap_or_default())
}

fn encode(restores: &[KeyLogRestoreProto]) -> Vec<u8> {
    restores
        .iter()
        .flat_map(|r| [r.generation.to_be_bytes(), r.kept_size.to_be_bytes()])
        .flatten()
        .collect()
}

fn decode(raw: &[u8]) -> Result<Vec<KeyLogRestoreProto>, LogServiceError> {
    let (numbers, rest) = raw.as_chunks::<8>();
    let (pairs, odd) = numbers.as_chunks::<2>();
    if !rest.is_empty() || !odd.is_empty() {
        return Err(LogServiceError::Corrupted);
    }
    let restore = |[generation, kept_size]: &[[u8; 8]; 2]| KeyLogRestoreProto {
        generation: u64::from_be_bytes(*generation),
        kept_size: u64::from_be_bytes(*kept_size),
    };
    Ok(pairs.iter().map(restore).collect())
}
