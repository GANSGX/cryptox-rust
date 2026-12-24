//! Проверка, что каталог ключей только дополняется: записи нельзя убрать или подменить задним
//! числом. Доказательства не раскрывают имен, поэтому проверять может кто угодно.

use crate::{
    KeyLogError, LogConfig,
    head::{LogTree, TreeLeaf, digest, verify_entry, verify_head},
};
use akd::{
    AppendOnlyProof, Azks, AzksElement, AzksParallelismConfig, AzksValue, Configuration,
    SingleAppendOnlyProof,
    append_only_zks::InsertMode,
    errors::AkdError,
    storage::{StorageManager, memory::AsyncInMemoryDatabase},
};
use akd_core::proto::specs::types as wire;
use cryptox_proto::{KeyLogAuditProto, KeyLogEntryProto, KeyLogHeadProto};
use protobuf::Message;

/// Корень каталога, собранного из этих узлов. `last_epoch`: состояние перед добавлением листьев.
async fn root_of_nodes(
    nodes: Vec<AzksElement>,
    last_epoch: Option<u64>,
) -> Result<[u8; 32], AkdError> {
    let storage = StorageManager::new_no_cache(
        AsyncInMemoryDatabase::new_with_remove_child_nodes_on_insertion(),
    );
    let mut directory = Azks::new::<LogConfig, _>(&storage).await?;
    if let Some(epoch) = last_epoch {
        directory.latest_epoch = epoch;
    }
    directory
        .batch_insert_nodes::<LogConfig, _>(
            &storage,
            nodes,
            InsertMode::Auditor,
            AzksParallelismConfig::disabled(),
        )
        .await?;
    directory.get_root_hash::<LogConfig, _>(&storage).await
}

/// То же, что `akd::auditor::verify_consecutive_append_only`, но без потоков: в браузере их нет.
async fn verify_step(
    proof: &SingleAppendOnlyProof,
    epoch: u64,
    before: [u8; 32],
    after: [u8; 32],
) -> Result<bool, AkdError> {
    let unchanged = proof.unchanged_nodes.clone();
    if root_of_nodes(unchanged.clone(), None).await? != before {
        return Ok(false);
    }
    let added = proof.inserted.iter().map(|node| AzksElement {
        label: node.label,
        value: AzksValue(LogConfig::hash_leaf_with_commitment(node.value, epoch + 1).0),
    });
    let all = unchanged.into_iter().chain(added).collect();
    Ok(root_of_nodes(all, Some(epoch)).await? == after)
}

/// Проверяет переходы между соседними состояниями каталога.
fn verify_transitions(
    first_epoch: u64,
    entries: &[KeyLogEntryProto],
    raw: &[u8],
) -> Result<(), KeyLogError> {
    let proof = wire::AppendOnlyProof::parse_from_bytes(raw)
        .ok()
        .and_then(|message| AppendOnlyProof::try_from(&message).ok())
        .ok_or(KeyLogError::Malformed)?;
    let roots = entries
        .iter()
        .map(|entry| digest(&entry.directory_root))
        .collect::<Result<Vec<_>, _>>()?;
    let is_expected = roots.len() > 1
        && proof.proofs.len() == proof.epochs.len()
        && proof.epochs.len() + 1 == roots.len()
        && (first_epoch..)
            .zip(&proof.epochs)
            .all(|(expected, epoch)| expected == *epoch);
    if !is_expected {
        return Err(KeyLogError::Malformed);
    }
    for ((step, epoch), pair) in proof.proofs.iter().zip(first_epoch..).zip(roots.windows(2)) {
        let [before, after] = pair else {
            return Err(KeyLogError::Malformed);
        };
        if !matches!(
            pollster::block_on(verify_step(step, epoch, *before, *after)),
            Ok(true)
        ) {
            return Err(KeyLogError::Rewritten);
        }
    }
    Ok(())
}

/// Выборочная проверка: шаг действительно лежит в журнале, который описывает заголовок ответа.
pub fn verify_audit(audit: &KeyLogAuditProto) -> Result<(), KeyLogError> {
    let head = audit.head.as_ref().ok_or(KeyLogError::Malformed)?;
    verify_head(head)?;
    if audit.entries.len() != audit.inclusions.len() {
        return Err(KeyLogError::Malformed);
    }
    for (epoch, (entry, proof)) in
        (audit.first_epoch..).zip(audit.entries.iter().zip(&audit.inclusions))
    {
        verify_entry(head, epoch, entry, proof)?;
    }
    verify_transitions(audit.first_epoch, &audit.entries, &audit.append_only)
}

/// Журнал, который контролёр проверил целиком с самого начала.
#[derive(Default)]
pub struct AuditedLog {
    tree: LogTree,
}

impl AuditedLog {
    /// Продолжает проверку с сохраненного места.
    #[must_use]
    pub fn resume(entries: Vec<KeyLogEntryProto>) -> Self {
        let mut tree = LogTree::new();
        for entry in entries {
            tree.push(TreeLeaf(entry));
        }
        Self { tree }
    }

    #[must_use]
    pub fn size(&self) -> u64 {
        self.tree.len()
    }

    /// Уже проверенные состояния, их надо сохранять между запусками.
    pub fn entries(&self) -> impl Iterator<Item = &KeyLogEntryProto> {
        self.tree.items().iter().map(|leaf| &leaf.0)
    }

    /// Оставляет первые `size` состояний: остальные потеряны при восстановлении из копии.
    #[must_use]
    pub fn keep(self, size: u64) -> Self {
        let kept = usize::try_from(size).unwrap_or(usize::MAX);
        Self::resume(self.entries().take(kept).cloned().collect())
    }

    /// Проверяет следующий участок. Он начинается с последнего уже проверенного состояния.
    pub fn extend(&mut self, audit: &KeyLogAuditProto) -> Result<(), KeyLogError> {
        let start = self.size().saturating_sub(1);
        let known = self.tree.items().last().map(|leaf| &leaf.0);
        if audit.first_epoch != start
            || known.is_some_and(|last| audit.entries.first() != Some(last))
        {
            return Err(KeyLogError::Rewritten);
        }
        verify_transitions(start, &audit.entries, &audit.append_only)?;
        for entry in audit.entries.iter().skip(usize::from(known.is_some())) {
            self.tree.push(TreeLeaf(entry.clone()));
        }
        Ok(())
    }

    /// Совпадает ли проверенное с тем, что подписал сервер.
    pub fn matches(&self, head: &KeyLogHeadProto) -> Result<(), KeyLogError> {
        verify_head(head)?;
        if head.size == self.size() && head.tree_root == self.tree.root().as_bytes().as_slice() {
            Ok(())
        } else {
            Err(KeyLogError::Rewritten)
        }
    }
}
