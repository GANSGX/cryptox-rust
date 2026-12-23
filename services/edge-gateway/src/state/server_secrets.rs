//! Долговременные секреты сервера: создаются при первом запуске и лежат в базе, запертые
//! служебным ключом.

use cryptox_proto::TenantId;
use cryptox_storage::{EncryptedStorageEngine, SecretName, ServiceKey, StorageError};
use std::sync::Arc;
use zeroize::Zeroizing;

pub struct ServerSecretStore {
    pub storage: Arc<EncryptedStorageEngine>,
    pub tenant_id: TenantId,
    pub service_key: ServiceKey,
}

impl ServerSecretStore {
    pub fn load_or_create(
        &self,
        name: SecretName,
        create: impl FnOnce() -> Zeroizing<Vec<u8>>,
    ) -> Result<Zeroizing<Vec<u8>>, String> {
        let failed = |e: StorageError| format!("секрет сервера не прочитан: {e}");
        if let Some(saved) = self
            .storage
            .get_server_secret(self.tenant_id, name, &self.service_key)
            .map_err(failed)?
        {
            return Ok(saved);
        }
        let fresh = create();
        self.storage
            .put_server_secret(self.tenant_id, name, &self.service_key, &fresh)
            .map_err(failed)?;
        Ok(fresh)
    }

    /// Случайный ключ на 32 байта.
    pub fn key(&self, name: SecretName) -> Result<ServiceKey, String> {
        self.load_or_create(name, || {
            Zeroizing::new(crate::secrets::random_key().to_vec())
        })?
        .as_slice()
        .try_into()
        .map(Zeroizing::new)
        .map_err(|_| "секрет сервера поврежден".to_string())
    }
}
