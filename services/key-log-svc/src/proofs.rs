//! Доказательства для приложений и контролёров.

use crate::{KeyLog, LogServiceError, directory_error};
use akd::{AkdLabel, HistoryParams};
use akd_core::proto::specs::types as wire;
use cryptox_keylog::{LogTree, log_label};
use cryptox_proto::{
    KeyLogAuditProto, KeyLogEntryProto, KeyLogGrowthProto, KeyLogHeadProto, KeyLogKnownProto,
    KeyLogProofProto, PublicKeyBundle,
};
use ed25519_dalek::Signer;
use protobuf::Message;

/// Переходов каталога в одном ответе контролёру.
const MAX_AUDITED_STEPS: u64 = 32;
/// Доказательств роста в одном ответе.
const MAX_GROWTH_PROOFS: usize = 48;

/// Что помнят устройства.
#[derive(Clone, Default)]
pub struct ProofRequest {
    /// Что устройство уже проверило. Пусто: не видело журнала.
    pub known: KeyLogKnownProto,
    /// Размер журнала, который видел собеседник.
    pub peer_size: u64,
}

fn encode(message: &impl Message) -> Result<Vec<u8>, LogServiceError> {
    message.write_to_bytes().map_err(directory_error)
}

fn index(epoch: u64) -> Result<usize, LogServiceError> {
    usize::try_from(epoch).map_err(|_| LogServiceError::UnknownEpoch)
}

fn inclusion(tree: &LogTree, epoch: u64) -> Result<Vec<u8>, LogServiceError> {
    if epoch >= tree.len() {
        return Err(LogServiceError::UnknownEpoch);
    }
    Ok(tree.prove_inclusion(index(epoch)?).as_bytes().to_vec())
}

/// Пусто, если доказывать нечего: устройство само увидит, что размеры равны или невозможны.
fn growth_since(tree: &LogTree, size: u64) -> Result<Vec<u8>, LogServiceError> {
    match tree.len().checked_sub(size) {
        Some(added) if added > 0 && size > 0 => {
            Ok(tree.prove_consistency(index(added)?).as_bytes().to_vec())
        }
        _ => Ok(Vec::new()),
    }
}

fn entry(tree: &LogTree, epoch: u64) -> Result<KeyLogEntryProto, LogServiceError> {
    tree.get(index(epoch)?)
        .map(|leaf| leaf.0.clone())
        .ok_or(LogServiceError::UnknownEpoch)
}

fn label(keys: &PublicKeyBundle) -> AkdLabel {
    AkdLabel(log_label(&keys.tenant_id, &keys.username))
}

impl KeyLog {
    fn sign_head(&self, tree: &LogTree) -> Result<KeyLogHeadProto, LogServiceError> {
        let last = tree
            .len()
            .checked_sub(1)
            .ok_or(LogServiceError::Corrupted)?;
        let mut head = KeyLogHeadProto {
            generation: self.generation(),
            restores: self.restores.clone(),
            size: tree.len(),
            tree_root: tree.root().as_bytes().to_vec(),
            latest: Some(entry(tree, last)?),
            vrf_public_key: self.vrf_public_key.clone(),
            log_public_key: self.signing.verifying_key().to_bytes().to_vec(),
            signature: Vec::new(),
        };
        head.signature = self
            .signing
            .sign(&head.canonical_signing_bytes())
            .to_bytes()
            .to_vec();
        Ok(head)
    }

    /// После восстановления из копии неизвестно, какое из проверенных состояний сохранилось,
    /// поэтому доказывается рост с каждого.
    fn growth(
        &self,
        tree: &LogTree,
        known: &KeyLogKnownProto,
    ) -> Result<Vec<KeyLogGrowthProto>, LogServiceError> {
        let is_same_generation = known.generation == self.generation();
        let needed = if is_same_generation {
            1
        } else {
            MAX_GROWTH_PROOFS
        };
        let sizes = known.sizes.iter().take(needed);
        sizes
            .map(|size| {
                Ok(KeyLogGrowthProto {
                    from_size: *size,
                    proof: growth_since(tree, *size)?,
                })
            })
            .collect()
    }

    fn state_proof(
        &self,
        tree: &LogTree,
        request: &ProofRequest,
    ) -> Result<KeyLogProofProto, LogServiceError> {
        let head = self.sign_head(tree)?;
        Ok(KeyLogProofProto {
            latest_inclusion: inclusion(tree, head.size - 1)?,
            growth: self.growth(tree, &request.known)?,
            peer_consistency: growth_since(tree, request.peer_size)?,
            head: Some(head),
            ..KeyLogProofProto::default()
        })
    }

    /// Состояние журнала без сведений о людях.
    pub fn prove_state(&self, request: &ProofRequest) -> Result<KeyLogProofProto, LogServiceError> {
        self.state_proof(&self.read(), request)
    }

    /// Какие ключи сейчас числятся за человеком. `None`, если в журнале не эти ключи.
    pub fn prove_current(
        &self,
        keys: &PublicKeyBundle,
        request: &ProofRequest,
    ) -> Result<Option<KeyLogProofProto>, LogServiceError> {
        let tree = self.read();
        let Some((lookup, _)) = found(pollster::block_on(self.directory.lookup(label(keys))))?
        else {
            return Ok(None);
        };
        if lookup.value.0 != keys.fingerprint() {
            return Ok(None);
        }
        Ok(Some(KeyLogProofProto {
            lookup: encode(&wire::LookupProof::from(&lookup))?,
            ..self.state_proof(&tree, request)?
        }))
    }

    /// Все ключи, которые числились за человеком. `None`, если последние в журнале не эти.
    pub fn prove_history(
        &self,
        keys: &PublicKeyBundle,
        request: &ProofRequest,
    ) -> Result<Option<KeyLogProofProto>, LogServiceError> {
        let tree = self.read();
        let params = HistoryParams::Complete;
        let Some((history, _)) = found(pollster::block_on(
            self.directory.key_history(&label(keys), params),
        ))?
        else {
            return Ok(None);
        };
        let is_latest = history
            .update_proofs
            .first()
            .is_some_and(|newest| newest.value.0 == keys.fingerprint());
        if !is_latest {
            return Ok(None);
        }
        Ok(Some(KeyLogProofProto {
            history: encode(&wire::HistoryProof::from(&history))?,
            ..self.state_proof(&tree, request)?
        }))
    }

    /// Доказывает, что после состояния `first_epoch` каталог только дополнялся. Если дальше
    /// ничего нет, отдает только последнее состояние: по нему контролёр увидит, что журнал
    /// укоротили или начали заново.
    pub fn audit(&self, first_epoch: u64, steps: u64) -> Result<KeyLogAuditProto, LogServiceError> {
        let tree = self.read();
        let newest = tree.len().saturating_sub(1);
        let first_epoch = first_epoch.min(newest);
        let last_epoch = first_epoch
            .saturating_add(steps.clamp(1, MAX_AUDITED_STEPS))
            .min(newest);
        let append_only = if first_epoch == last_epoch {
            Vec::new()
        } else {
            let proof = pollster::block_on(self.directory.audit(first_epoch, last_epoch))
                .map_err(directory_error)?;
            encode(&wire::AppendOnlyProof::from(&proof))?
        };
        let epochs = first_epoch..=last_epoch;
        Ok(KeyLogAuditProto {
            head: Some(self.sign_head(&tree)?),
            first_epoch,
            entries: epochs
                .clone()
                .map(|epoch| entry(&tree, epoch))
                .collect::<Result<_, _>>()?,
            inclusions: epochs
                .map(|epoch| inclusion(&tree, epoch))
                .collect::<Result<_, _>>()?,
            append_only,
        })
    }
}

/// Отличает «такого человека нет» от сбоя.
fn found<T>(result: Result<T, akd::errors::AkdError>) -> Result<Option<T>, LogServiceError> {
    use akd::errors::{AkdError, StorageError};
    match result {
        Ok(value) => Ok(Some(value)),
        Err(AkdError::Storage(StorageError::NotFound(_))) => Ok(None),
        Err(e) => Err(directory_error(e)),
    }
}
