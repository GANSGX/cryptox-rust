//! Метка устройства, с которого в аккаунт уже входили.
//!
//! Она не дает войти, а только отделяет попытки хозяина от попыток посторонних
//! (`auth_vault_svc::DeviceNonce`). Имя аккаунта в ней не записано, но подпись действует только
//! вместе с ним.

use crate::hex::{from_hex, to_hex};
use auth_vault_svc::DeviceNonce;
use cryptox_storage::ServiceKey;
use rand_core::{OsRng, RngCore};

pub const DEVICE_COOKIE: &str = "cryptox_device";
/// Дольше браузеры cookie не хранят.
pub const DEVICE_COOKIE_TTL_MS: u64 = 400 * 24 * 60 * 60 * 1000;

pub struct DeviceMarks {
    key: ServiceKey,
}

impl DeviceMarks {
    #[must_use]
    pub const fn new(key: ServiceKey) -> Self {
        Self { key }
    }

    fn signature(&self, username: &str, nonce: &DeviceNonce) -> blake3::Hash {
        blake3::Hasher::new_keyed(&self.key)
            .update(nonce)
            .update(username.as_bytes())
            .finalize()
    }

    #[must_use]
    pub fn issue(&self, username: &str) -> String {
        let mut nonce = DeviceNonce::default();
        OsRng.fill_bytes(&mut nonce);
        let signature = self.signature(username, &nonce);
        format!("{}.{}", to_hex(&nonce), signature.to_hex())
    }

    /// Метка, если она выдана этому аккаунту.
    #[must_use]
    pub fn verify(&self, username: &str, cookie: &str) -> Option<DeviceNonce> {
        let (nonce, signature) = cookie.split_once('.')?;
        let nonce: DeviceNonce = from_hex(nonce)?;
        let signature = blake3::Hash::from_hex(signature).ok()?;
        // Сравнение `blake3::Hash` занимает одинаковое время
        (self.signature(username, &nonce) == signature).then_some(nonce)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_belongs_to_one_account_and_one_server() {
        let marks = DeviceMarks::new([1; 32].into());
        let cookie = marks.issue("anna");
        assert!(marks.verify("anna", &cookie).is_some());
        assert!(marks.verify("boris", &cookie).is_none());
        assert!(
            DeviceMarks::new([2; 32].into())
                .verify("anna", &cookie)
                .is_none()
        );
        let forged = format!("{}{}", "00".repeat(16), &cookie[32..]);
        for bad in ["", ".", "x.y", &forged, &cookie[..40]] {
            assert!(marks.verify("anna", bad).is_none(), "{bad}");
        }
    }
}
