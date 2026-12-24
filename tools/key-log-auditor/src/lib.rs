//! Проверяет журнал ключей сервера от первой записи до последней и помнит проверенное.
//!
//! Запускать нужно не на самом сервере: смысл контролёра в том, что его не взломают вместе с ним.

use cryptox_keylog::{AuditedLog, KeyLogError, new_restores, verify_head, verify_restores};
use cryptox_proto::{KeyLogAuditProto, KeyLogEntryProto, KeyLogHeadProto};
use prost::Message;
use std::{
    fs, io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AuditError {
    /// Сервер не ответил: это еще не нарушение.
    #[error("сервер не ответил: {0}")]
    Unavailable(String),

    #[error("файл проверенного журнала: {0}")]
    State(#[from] io::Error),

    #[error("НАРУШЕНИЕ: {0}")]
    Violation(#[from] KeyLogError),

    #[error(
        "сервер сообщает, что базу восстановили из копии, потеряно записей журнала: {lost}. Если \
         это так, повторите с --accept-generation {offered}"
    )]
    NewGeneration { offered: u64, lost: u64 },
}

/// Проверенный журнал, каким он лежит в файле.
#[derive(Clone, PartialEq, Message)]
struct SavedLog {
    #[prost(message, optional, tag = "1")]
    head: Option<KeyLogHeadProto>,
    #[prost(message, repeated, tag = "2")]
    entries: Vec<KeyLogEntryProto>,
}

fn load(path: &Path) -> Result<SavedLog, AuditError> {
    match fs::read(path) {
        Ok(raw) => SavedLog::decode(raw.as_slice())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e).into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(SavedLog::default()),
        Err(e) => Err(e.into()),
    }
}

/// Файл заменяется целиком: обрыв питания не оставит его наполовину записанным.
fn save(path: &Path, head: Option<KeyLogHeadProto>, log: &AuditedLog) -> io::Result<()> {
    let entries = log.entries().cloned().collect();
    let saved = SavedLog { head, entries };
    let draft = path.with_extension("new");
    fs::write(&draft, saved.encode_to_vec())?;
    fs::File::options().write(true).open(&draft)?.sync_all()?;
    fs::rename(&draft, path)
}

fn now_ms() -> u64 {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH);
    since_epoch.map_or(0, |time| {
        u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
    })
}

fn check_signer(known: &KeyLogHeadProto, offered: &KeyLogHeadProto) -> Result<(), KeyLogError> {
    let is_same = known.log_public_key == offered.log_public_key
        && known.vrf_public_key == offered.vrf_public_key;
    if is_same {
        Ok(())
    } else {
        Err(KeyLogError::WrongSigner)
    }
}

/// Проверяет все новое в журнале и возвращает его размер. `fetch` отдает переходы каталога
/// начиная с указанного состояния.
pub fn follow(
    path: &Path,
    accepted_generation: Option<u64>,
    mut fetch: impl FnMut(u64) -> Result<KeyLogAuditProto, AuditError>,
) -> Result<u64, AuditError> {
    let saved = load(path)?;
    let mut known = saved.head;
    let mut log = AuditedLog::resume(saved.entries);
    let saved_size = log.size();
    loop {
        // Последнее проверенное состояние запрашивается вместе со следующими
        let audit = match fetch(log.size().saturating_sub(1)) {
            Ok(audit) => audit,
            Err(e) => {
                // Длинный журнал после обрыва связи не проверяется с начала. Корень сверится,
                // когда журнал будет пройден до конца
                if log.size() > saved_size {
                    save(path, known, &log)?;
                }
                return Err(e);
            }
        };
        let head = audit.head.clone().ok_or(KeyLogError::Malformed)?;
        verify_head(&head)?;
        verify_restores(&head, now_ms())?;
        if let Some(previous) = &known {
            check_signer(previous, &head)?;
            if let Some(restore) = new_restores(&previous.restores, &head.restores)?.first() {
                if accepted_generation != Some(head.generation) {
                    return Err(AuditError::NewGeneration {
                        offered: head.generation,
                        lost: log.size().saturating_sub(restore.kept_size),
                    });
                }
                // Все, что было до копии, обязано остаться прежним: это покажет общий корень
                log = log.keep(restore.kept_size);
                known = Some(head);
                continue;
            }
        }
        if head.size < log.size() {
            return Err(KeyLogError::Rewritten.into());
        }
        if head.size > log.size() {
            let before = log.size();
            log.extend(&audit)?;
            if log.size() <= before {
                return Err(KeyLogError::Malformed.into());
            }
        }
        // Пока журнал пройден не весь, сверять корень рано
        if log.size() == head.size {
            log.matches(&head)?;
            save(path, Some(head), &log)?;
            return Ok(log.size());
        }
        known = Some(head);
    }
}
