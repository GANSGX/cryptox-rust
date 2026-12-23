//! Подписанный заголовок журнала и дерево состояний каталога.

use crate::KeyLogError;
use cryptox_proto::{KeyLogEntryProto, KeyLogHeadProto, KeyLogViewProto};
use ct_merkle::{
    ConsistencyProof, HashableLeaf, InclusionProof, RootHash, mem_backed_tree::MemoryBackedTree,
};
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::Sha256;

/// Лист дерева: одно состояние каталога.
#[derive(Clone, Debug)]
pub struct TreeLeaf(pub KeyLogEntryProto);

impl HashableLeaf for TreeLeaf {
    fn hash<H: sha2::digest::Update>(&self, hasher: &mut H) {
        hasher.update(&self.0.canonical_bytes());
    }
}

/// Дерево всех состояний каталога. Лежит в памяти сервера и контролёра.
pub type LogTree = MemoryBackedTree<Sha256, TreeLeaf>;

pub(crate) fn digest(raw: &[u8]) -> Result<[u8; 32], KeyLogError> {
    raw.try_into().map_err(|_| KeyLogError::Malformed)
}

fn root_of(view: &KeyLogViewProto) -> Result<RootHash<Sha256>, KeyLogError> {
    Ok(RootHash::new(digest(&view.tree_root)?.into(), view.size))
}

/// Проверяет подпись заголовка.
pub(crate) fn verify_head(head: &KeyLogHeadProto) -> Result<(), KeyLogError> {
    let key = VerifyingKey::from_bytes(&digest(&head.log_public_key)?)
        .map_err(|_| KeyLogError::Malformed)?;
    let signature = Signature::from_slice(&head.signature).map_err(|_| KeyLogError::Malformed)?;
    key.verify_strict(&head.canonical_signing_bytes(), &signature)
        .map_err(|_| KeyLogError::WrongSigner)
}

/// Проверяет, что `entry` лежит в журнале под номером `epoch`.
pub(crate) fn verify_entry(
    head: &KeyLogHeadProto,
    epoch: u64,
    entry: &KeyLogEntryProto,
    proof: &[u8],
) -> Result<(), KeyLogError> {
    let proof =
        InclusionProof::try_from_bytes(proof.to_vec()).map_err(|_| KeyLogError::Malformed)?;
    root_of(&head.view())?
        .verify_inclusion(&TreeLeaf(entry.clone()), epoch, &proof)
        .map_err(|_| KeyLogError::Rewritten)
}

/// Проверяет, что журнал `newer` продолжает `older`, ничего в нем не меняя.
pub(crate) fn verify_growth(
    older: &KeyLogViewProto,
    newer: &KeyLogViewProto,
    proof: &[u8],
) -> Result<(), KeyLogError> {
    if older.size == newer.size {
        return if older.tree_root == newer.tree_root {
            Ok(())
        } else {
            Err(KeyLogError::Rewritten)
        };
    }
    if older.size == 0 || older.size > newer.size {
        return Err(KeyLogError::Rewritten);
    }
    let proof =
        ConsistencyProof::try_from_bytes(proof.to_vec()).map_err(|_| KeyLogError::Malformed)?;
    root_of(newer)?
        .verify_consistency(&root_of(older)?, &proof)
        .map_err(|_| KeyLogError::Rewritten)
}
