//! Код безопасности чата. Если у собеседников он совпал при личной сверке,
//! сервер не подменил ничьи ключи.

use sha2::{Digest, Sha512};

const GROUPS: usize = 12;

/// Двенадцать групп по пять цифр. Порядок участников на результат не влияет.
pub(crate) fn compute(mut members: Vec<(Vec<u8>, Vec<u8>)>) -> String {
    members.sort();
    let mut hash = Sha512::new();
    hash.update(b"cryptox.e2ee.safety-code.v1");
    for (identity, signature_key) in &members {
        for part in [identity, signature_key] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
    }
    let digest = hash.finalize();
    let (chunks, _) = digest.as_chunks::<5>();
    chunks
        .iter()
        .take(GROUPS)
        .map(|chunk| {
            let value = chunk
                .iter()
                .fold(0u64, |acc, byte| (acc << 8) | u64::from(*byte));
            format!("{:05}", value % 100_000)
        })
        .collect::<Vec<_>>()
        .join(" ")
}
