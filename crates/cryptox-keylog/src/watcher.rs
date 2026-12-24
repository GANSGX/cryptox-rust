//! Проверки на устройстве пользователя.

use crate::{
    KeyLogError, LogConfig,
    head::{digest, verify_entry, verify_growth, verify_head},
    log_label,
    restores::{
        CLOCK_SLACK_MS, MAX_LOSS_MS, is_known_generation, new_restores, survived, verify_restores,
    },
    verify_audit,
};
use akd_core::{
    AkdLabel, HistoryProof, LookupProof,
    proto::specs::types as wire,
    verify::{HistoryVerificationParams, key_history_verify, lookup_verify},
};
use cryptox_proto::{
    KeyLogAuditProto, KeyLogCheckpointProto, KeyLogHeadProto, KeyLogKnownProto, KeyLogMemoryProto,
    KeyLogProofProto, KeyLogViewProto, PublicKeyBundle,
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

/// Недавние состояния помнятся часто, давние редко: за год их набирается около трех десятков.
/// Поэтому запись старше `MAX_LOSS_MS` пропустит только тот промежуток, что в полтора раза длиннее.
const MIN_CHECKPOINT_GAP_MS: u64 = 60 * 60 * 1_000;

/// Убирает состояние, если промежуток без него не больше половины возраста следующего.
fn thin_out(checkpoints: &mut Vec<KeyLogCheckpointProto>, now_ms: u64) {
    let mut at = checkpoints.len().saturating_sub(1);
    while at > 1 {
        at -= 1;
        let (before, after) = (
            checkpoints[at - 1].seen_at_ms,
            checkpoints[at + 1].seen_at_ms,
        );
        let allowed = (now_ms.saturating_sub(after) / 2).max(MIN_CHECKPOINT_GAP_MS);
        if after.saturating_sub(before) <= allowed {
            checkpoints.remove(at);
        }
    }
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

    /// Последнее проверенное состояние.
    #[must_use]
    pub fn view(&self) -> KeyLogViewProto {
        let last = self.memory.checkpoints.last();
        last.and_then(|checkpoint| checkpoint.view.clone())
            .unwrap_or_default()
    }

    /// Что отправить серверу, чтобы он доказал рост журнала.
    #[must_use]
    pub fn known(&self) -> KeyLogKnownProto {
        KeyLogKnownProto {
            generation: self.view().generation,
            sizes: self.views().rev().map(|view| view.size).collect(),
        }
    }

    fn views(&self) -> impl DoubleEndedIterator<Item = &KeyLogViewProto> {
        let checkpoints = self.memory.checkpoints.iter();
        checkpoints.filter_map(|checkpoint| checkpoint.view.as_ref())
    }

    fn check_signer(&self, head: &KeyLogHeadProto) -> Result<(), KeyLogError> {
        let is_same = head.log_public_key == self.memory.log_public_key
            && head.vrf_public_key == self.memory.vrf_public_key;
        if is_same || self.memory.checkpoints.is_empty() {
            Ok(())
        } else {
            Err(KeyLogError::WrongSigner)
        }
    }

    /// Могло ли восстановление случиться на самом деле, условия описаны в `restores`.
    fn check_new_restores(&self, head: &KeyLogHeadProto) -> Result<(), KeyLogError> {
        let Some(restore) = new_restores(&self.memory.restores, &head.restores)?.first() else {
            return Ok(());
        };
        let was_seen_later =
            self.memory.last_seen_ms > restore.generation.saturating_add(CLOCK_SLACK_MS);
        let lost_old_records = self.memory.checkpoints.iter().any(|checkpoint| {
            let is_old = checkpoint.seen_at_ms.saturating_add(MAX_LOSS_MS) < restore.generation;
            let view = checkpoint.view.as_ref();
            is_old && view.is_some_and(|view| !survived(&head.restores, view))
        });
        if was_seen_later || lost_old_records {
            return Err(KeyLogError::Rewritten);
        }
        Ok(())
    }

    /// Проверяет заголовок и запоминает его. Прошлое журнала не должно измениться.
    fn accept(
        &mut self,
        proof: &KeyLogProofProto,
        now_ms: u64,
    ) -> Result<KeyLogHeadProto, KeyLogError> {
        let head = proof.head.as_ref().ok_or(KeyLogError::Malformed)?;
        verify_head(head)?;
        verify_restores(head, now_ms)?;
        let (_, epoch) = directory_state(head)?;
        let latest = head.latest.as_ref().ok_or(KeyLogError::Malformed)?;
        verify_entry(head, epoch, latest, &proof.latest_inclusion)?;

        self.check_signer(head)?;
        if !self.memory.checkpoints.is_empty() {
            self.check_new_restores(head)?;
            // Самое позднее из того, что обязано было сохраниться
            let base = self.views().rev().find(|v| survived(&head.restores, v));
            if let Some(base) = base {
                let growth = proof.growth.iter().find(|g| g.from_size == base.size);
                let growth = growth.map_or(&[][..], |growth| growth.proof.as_slice());
                verify_growth(base, &head.view(), growth)?;
            }
        }
        self.remember(head, now_ms);
        Ok(head.clone())
    }

    fn remember(&mut self, head: &KeyLogHeadProto, now_ms: u64) {
        let memory = &mut self.memory;
        memory.log_public_key.clone_from(&head.log_public_key);
        memory.vrf_public_key.clone_from(&head.vrf_public_key);
        memory.restores.clone_from(&head.restores);
        memory.last_seen_ms = now_ms;
        let view = head.view();
        // Журнал мог давно не расти, а важно, как давно устройство знает эти записи
        let first_seen = memory.checkpoints.iter().find_map(|checkpoint| {
            (checkpoint.view.as_ref() == Some(&view)).then_some(checkpoint.seen_at_ms)
        });
        memory.checkpoints.retain(|checkpoint| {
            let known = checkpoint.view.as_ref();
            known.is_some_and(|known| *known != view && survived(&head.restores, known))
        });
        for checkpoint in &mut memory.checkpoints {
            // Часы могли спешить и потом исправиться
            checkpoint.seen_at_ms = checkpoint.seen_at_ms.min(now_ms);
        }
        memory.checkpoints.push(KeyLogCheckpointProto {
            view: Some(view),
            seen_at_ms: first_seen.map_or(now_ms, |seen| seen.min(now_ms)),
        });
        thin_out(&mut memory.checkpoints, now_ms);
    }

    /// Принимает новое состояние журнала и проверяет, какие ключи числятся за человеком.
    pub fn check(
        &mut self,
        subject: &Subject<'_>,
        proof: &KeyLogProofProto,
        now_ms: u64,
    ) -> Result<(), KeyLogError> {
        let head = self.accept(proof, now_ms)?;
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
        let other = Self::resume(other);
        if other.memory.checkpoints.is_empty() {
            return Ok(None);
        }
        if self.memory.checkpoints.is_empty() {
            *self = other;
            return Ok(None);
        }
        if other.memory.log_public_key != self.memory.log_public_key
            || other.memory.vrf_public_key != self.memory.vrf_public_key
        {
            return Err(KeyLogError::WrongSigner);
        }
        let last_seen_ms = self.memory.last_seen_ms.max(other.memory.last_seen_ms);
        let order = |watcher: &Self| {
            let view = watcher.view();
            (view.generation, view.size)
        };
        let earlier = if order(&other) > order(self) {
            std::mem::replace(self, other)
        } else {
            other
        };
        new_restores(&earlier.memory.restores, &self.memory.restores)?;
        self.memory.last_seen_ms = last_seen_ms;
        self.adopt_checkpoints(&earlier.memory.checkpoints);
        let earlier = earlier.view();
        Ok(self.needs_comparison(&earlier).then_some(earlier))
    }

    /// Дополняет память состояниями, которые другое устройство увидело раньше.
    fn adopt_checkpoints(&mut self, others: &[KeyLogCheckpointProto]) {
        let memory = &mut self.memory;
        for other in others {
            let known = memory.checkpoints.iter_mut().find(|c| c.view == other.view);
            if let Some(known) = known {
                known.seen_at_ms = known.seen_at_ms.min(other.seen_at_ms);
                continue;
            }
            let view = other.view.as_ref();
            if view.is_some_and(|view| survived(&memory.restores, view)) {
                memory.checkpoints.push(other.clone());
            }
        }
        memory.checkpoints.sort_by_key(|checkpoint| {
            let view = checkpoint.view.as_ref();
            view.map_or((0, 0), |view| (view.generation, view.size))
        });
        thin_out(&mut memory.checkpoints, memory.last_seen_ms);
    }

    /// Поколение журнала, которое устройство видело последним. Ноль: журнала еще не видело.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.view().generation
    }

    /// Нужно ли сверять журнал собеседника. Свой уже проверен, а потерянное при восстановлении
    /// сверить не с чем.
    #[must_use]
    pub fn needs_comparison(&self, theirs: &KeyLogViewProto) -> bool {
        let restores = &self.memory.restores;
        let is_lost =
            is_known_generation(restores, theirs.generation) && !survived(restores, theirs);
        theirs.size > 0 && *theirs != self.view() && !is_lost
    }

    /// Принимает новое состояние журнала и проверяет, что собеседник видит тот же журнал.
    pub fn compare(
        &mut self,
        theirs: &KeyLogViewProto,
        proof: &KeyLogProofProto,
        now_ms: u64,
    ) -> Result<(), KeyLogError> {
        let head = self.accept(proof, now_ms)?;
        // У собеседника есть восстановление, о котором этому устройству не сказали
        if !is_known_generation(&head.restores, theirs.generation) {
            return Err(KeyLogError::Rewritten);
        }
        if !survived(&head.restores, theirs) {
            return Ok(());
        }
        verify_growth(theirs, &head.view(), &proof.peer_consistency)
    }

    /// Проверяет шаг журнала, который выбрало устройство. Возвращает состояние, к которому он относится: его
    /// осталось сверить через `compare`, если журнал успел вырасти.
    pub fn check_audit(
        &self,
        epoch: u64,
        audit: &KeyLogAuditProto,
    ) -> Result<KeyLogViewProto, KeyLogError> {
        let head = audit.head.as_ref().ok_or(KeyLogError::Malformed)?;
        self.check_signer(head)?;
        // Шаг из потерянного поколения сверить было бы не с чем, поэтому он не принимается
        new_restores(&self.memory.restores, &head.restores)?;
        if head.generation < self.generation() {
            return Err(KeyLogError::Rewritten);
        }
        // Иначе вместо неудобного шага сервер показал бы другой
        if audit.first_epoch != epoch {
            return Err(KeyLogError::Rewritten);
        }
        verify_audit(audit)?;
        Ok(head.view())
    }
}
