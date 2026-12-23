//! Код безопасности чата. Если у собеседников он совпал при личной сверке,
//! сервер не подменил ничьи ключи.

use cryptox_proto::PublicKeyBundle;
use sha2::{Digest, Sha512};

const GROUPS: usize = 12;

/// Двенадцать групп по пять цифр. У обоих собеседников код одинаковый.
#[must_use]
pub fn safety_code(first: &PublicKeyBundle, second: &PublicKeyBundle) -> String {
    let mut fingerprints = [first.fingerprint(), second.fingerprint()];
    fingerprints.sort_unstable();
    let mut hash = Sha512::new();
    hash.update(b"cryptox.safety-code.v1");
    hash.update(fingerprints.concat());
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
