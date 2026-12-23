//! Проверки на устройстве пользователя.

use crate::{
    KeyLogError, LogConfig,
    head::{digest, verify_entry, verify_growth, verify_head},
    log_label,
};
use akd_core::{
    AkdLabel, HistoryProof, LookupProof,
    proto::specs::types as wire,
    verify::{HistoryVerificationParams, key_history_verify, lookup_verify},
};
use cryptox_proto::{
    KeyLogHeadProto, KeyLogMemoryProto, KeyLogProofProto, KeyLogViewProto, PublicKeyBundle,
};
use protobuf::Message;

/// О ком спрашивали журнал.
pub enum Subject<'a> {
    /// Собеседник и ключи, которые прислал сервер.
    Peer(&'a PublicKeyBundle),
    /// Сам владелец устройства: все его ключи от старых к новым.
    Owner(&'a [PublicKeyBundle]),
}

/// Помнит последнее проверенное состояние журнала и принимает только его продолжение.
#[derive(Default)]
pub struct KeyLogWatcher {
    memory: KeyLogMemoryProto,
}

fn parse<M: Message, T>(raw: &[u8], convert: impl Fn(&M) -> Option<T>) -> Result<T, KeyLogError> {
    M::parse_from_bytes(raw)
        .ok()
        .and_then(|message| convert(&message))
        .ok_or(KeyLogError::Malformed)
}

/// Последнее состояние каталога и его номер.
fn directory_state(head: &KeyLogHeadProto) -> Result<([u8; 32], u64), KeyLogError> {
    let latest = head.latest.as_ref().ok_or(KeyLogError::Malformed)?;
    let epoch = head.size.checked_sub(1).ok_or(KeyLogError::Malformed)?;
    Ok((digest(&latest.directory_root)?, epoch))
}

impl KeyLogWatcher {
    #[must_use]
    pub const fn resume(memory: KeyLogMemoryProto) -> Self {
        Self { memory }
    }

    #[must_use]
    pub const fn memory(&self) -> &KeyLogMemoryProto {
        &self.memory
    }

    #[must_use]
    pub fn view(&self) -> KeyLogViewProto {
        self.memory.view.clone().unwrap_or_default()
    }

    /// Проверяет заголовок и запоминает его. Прошлое журнала не должно измениться.
    fn accept(&mut self, proof: &KeyLogProofProto) -> Result<KeyLogHeadProto, KeyLogError> {
        let head = proof.head.as_ref().ok_or(KeyLogError::Malformed)?;
        verify_head(head)?;
        let (_, epoch) = directory_state(head)?;
        let latest = head.latest.as_ref().ok_or(KeyLogError::Malformed)?;
        verify_entry(head, epoch, latest, &proof.latest_inclusion)?;

        let view = head.view();
        if let Some(known) = &self.memory.view {
            if head.log_public_key != self.memory.log_public_key
                || head.vrf_public_key != self.memory.vrf_public_key
            {
                return Err(KeyLogError::WrongSigner);
            }
            // После восстановления из копии журнал продолжается с более раннего места, поэтому
            // сравнить его с прежним нельзя. Запомненные ключи собеседников остаются в силе
            if view.generation < known.generation {
                return Err(KeyLogError::Rewritten);
            }
            if view.generation == known.generation {
                verify_growth(known, &view, &proof.consistency)?;
            }
        }
        self.memory = KeyLogMemoryProto {
            view: Some(view),
            log_public_key: head.log_public_key.clone(),
            vrf_public_key: head.vrf_public_key.clone(),
        };
        Ok(head.clone())
    }

    /// Принимает новое состояние журнала и проверяет, какие ключи числятся за человеком.
    pub fn check(
        &mut self,
        subject: &Subject<'_>,
        proof: &KeyLogProofProto,
    ) -> Result<(), KeyLogError> {
        let head = self.accept(proof)?;
        let (root, epoch) = directory_state(&head)?;
        let vrf = &head.vrf_public_key;
        let label = |keys: &PublicKeyBundle| AkdLabel(log_label(&keys.tenant_id, &keys.username));
        let is_logged = |keys: &PublicKeyBundle, version: u64, value: &[u8]| {
            keys.key_version == version && value == keys.fingerprint()
        };
        let is_match = match subject {
            Subject::Peer(keys) => {
                let lookup = parse(&proof.lookup, |raw: &wire::LookupProof| {
                    LookupProof::try_from(raw).ok()
                })?;
                let found = lookup_verify::<LogConfig>(vrf, root, epoch, label(keys), lookup)
                    .map_err(|_| KeyLogError::KeysMismatch)?;
                is_logged(keys, found.version, &found.value.0)
            }
            Subject::Owner(versions) => {
                let newest = versions.last().ok_or(KeyLogError::KeysMismatch)?;
                let history = parse(&proof.history, |raw: &wire::HistoryProof| {
                    HistoryProof::try_from(raw).ok()
                })?;
                let params = HistoryVerificationParams::default();
                let found = key_history_verify::<LogConfig>(
                    vrf,
                    root,
                    epoch,
                    label(newest),
                    history,
                    params,
                )
                .map_err(|_| KeyLogError::KeysMismatch)?;
                // Журнал отдает записи от новых к старым
                found.len() == versions.len()
                    && found
                        .iter()
                        .zip(versions.iter().rev())
                        .all(|(entry, keys)| is_logged(keys, entry.version, &entry.value.0))
            }
        };
        if is_match {
            Ok(())
        } else {
            Err(KeyLogError::KeysMismatch)
        }
    }

    /// Объединяет с памятью другого своего устройства: остается более позднее состояние.
    /// Возвращает более раннее, если его нужно сверить через `compare`.
    pub fn absorb(
        &mut self,
        other: KeyLogMemoryProto,
    ) -> Result<Option<KeyLogViewProto>, KeyLogError> {
        let Some(theirs) = other.view.clone() else {
            return Ok(None);
        };
        let Some(mine) = self.memory.view.clone() else {
            self.memory = other;
            return Ok(None);
        };
        if other.log_public_key != self.memory.log_public_key
            || other.vrf_public_key != self.memory.vrf_public_key
        {
            return Err(KeyLogError::WrongSigner);
        }
        let is_later = (theirs.generation, theirs.size) > (mine.generation, mine.size);
        let earlier = if is_later {
            self.memory = other;
            mine
        } else {
            theirs
        };
        Ok(self.needs_comparison(&earlier).then_some(earlier))
    }

    /// Нужно ли сверять журнал собеседника: свой и более ранний уже сверены.
    #[must_use]
    pub fn needs_comparison(&self, theirs: &KeyLogViewProto) -> bool {
        let mine = self.view();
        theirs.size > 0 && theirs.generation >= mine.generation && *theirs != mine
    }

    /// Принимает новое состояние журнала и проверяет, что собеседник видит тот же журнал.
    pub fn compare(
        &mut self,
        theirs: &KeyLogViewProto,
        proof: &KeyLogProofProto,
    ) -> Result<(), KeyLogError> {
        let mine = self.accept(proof)?.view();
        if theirs.generation < mine.generation {
            return Ok(());
        }
        if theirs.generation > mine.generation {
            return Err(KeyLogError::Rewritten);
        }
        verify_growth(theirs, &mine, &proof.peer_consistency)
    }
}
