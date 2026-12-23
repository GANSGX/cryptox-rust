//! Хранилище каталога `akd` в зашифрованной базе сервера.

use akd::{
    AkdLabel, AkdValue,
    errors::StorageError as AkdStorageError,
    storage::{
        Database, DbSetState, Storable,
        types::{DbRecord, KeyData, StorageType, ValueState, ValueStateRetrievalFlag},
    },
};
use async_trait::async_trait;
use cryptox_proto::TenantId;
use cryptox_storage::EncryptedStorageEngine;
use std::{collections::HashMap, sync::Arc};

/// Записи о людях лежат отдельно от узлов дерева: по человеку их надо находить все сразу.
const VALUE_PREFIX: u8 = b'v';
const NODE_PREFIX: u8 = b'n';

#[derive(Clone)]
pub struct LogDatabase {
    pub storage: Arc<EncryptedStorageEngine>,
    pub tenant_id: TenantId,
}

fn broken(e: impl std::fmt::Display) -> AkdStorageError {
    AkdStorageError::Other(e.to_string())
}

fn not_found(what: &str) -> AkdStorageError {
    AkdStorageError::NotFound(what.to_string())
}

impl LogDatabase {
    fn value_prefix(&self, label: &AkdLabel) -> Vec<u8> {
        let mut key = vec![VALUE_PREFIX];
        key.extend(self.storage.blind_key_log_id(self.tenant_id, &label.0));
        key
    }

    fn value_key(&self, label: &AkdLabel, epoch: u64) -> Vec<u8> {
        let mut key = self.value_prefix(label);
        key.extend(epoch.to_be_bytes());
        key
    }

    fn node_key(id: &[u8]) -> Vec<u8> {
        [&[NODE_PREFIX], id].concat()
    }

    fn encode(&self, record: &DbRecord) -> Result<(Vec<u8>, Vec<u8>), AkdStorageError> {
        let key = match record {
            DbRecord::ValueState(state) => self.value_key(&state.username, state.epoch),
            other => Self::node_key(&other.get_full_binary_id()),
        };
        Ok((key, postcard::to_stdvec(record).map_err(broken)?))
    }

    /// Все записи о человеке, от старых к новым.
    fn values_of(&self, label: &AkdLabel) -> Result<Vec<ValueState>, AkdStorageError> {
        self.storage
            .scan_key_log(self.tenant_id, &self.value_prefix(label))
            .map_err(broken)?
            .iter()
            .map(|raw| match postcard::from_bytes(raw).map_err(broken)? {
                DbRecord::ValueState(state) => Ok(state),
                _ => Err(broken("в журнале запись другого вида")),
            })
            .collect()
    }

    fn find(&self, key: &[u8]) -> Result<Option<DbRecord>, AkdStorageError> {
        self.storage
            .get_key_log_record(self.tenant_id, key)
            .map_err(broken)?
            .map(|raw| postcard::from_bytes(&raw).map_err(broken))
            .transpose()
    }

    fn find_by_id<St: Storable>(
        &self,
        id: &St::StorageKey,
    ) -> Result<Option<DbRecord>, AkdStorageError> {
        let raw = St::get_full_binary_key_id(id);
        if St::data_type() != StorageType::ValueState {
            return self.find(&Self::node_key(&raw));
        }
        let key = ValueState::key_from_full_binary(&raw).map_err(broken)?;
        self.find(&self.value_key(&AkdLabel(key.0), key.1))
    }

    fn state_of(
        &self,
        label: &AkdLabel,
        flag: ValueStateRetrievalFlag,
    ) -> Result<ValueState, AkdStorageError> {
        let states = self.values_of(label)?;
        let found = match flag {
            ValueStateRetrievalFlag::MaxEpoch => states.into_iter().next_back(),
            ValueStateRetrievalFlag::MinEpoch => states.into_iter().next(),
            ValueStateRetrievalFlag::SpecificVersion(version) => {
                states.into_iter().find(|state| state.version == version)
            }
            ValueStateRetrievalFlag::SpecificEpoch(epoch) => {
                states.into_iter().find(|state| state.epoch == epoch)
            }
            ValueStateRetrievalFlag::LeqEpoch(epoch) => {
                states.into_iter().rfind(|state| state.epoch <= epoch)
            }
        };
        found.ok_or_else(|| not_found("запись о человеке"))
    }
}

#[async_trait]
impl Database for LogDatabase {
    async fn set(&self, record: DbRecord) -> Result<(), AkdStorageError> {
        self.batch_set(vec![record], DbSetState::General).await
    }

    async fn batch_set(
        &self,
        records: Vec<DbRecord>,
        _state: DbSetState,
    ) -> Result<(), AkdStorageError> {
        let encoded = records
            .iter()
            .map(|record| self.encode(record))
            .collect::<Result<Vec<_>, _>>()?;
        self.storage
            .put_key_log_records(self.tenant_id, &encoded)
            .map_err(broken)
    }

    async fn get<St: Storable>(&self, id: &St::StorageKey) -> Result<DbRecord, AkdStorageError> {
        self.find_by_id::<St>(id)?
            .ok_or_else(|| not_found("запись журнала"))
    }

    async fn batch_get<St: Storable>(
        &self,
        ids: &[St::StorageKey],
    ) -> Result<Vec<DbRecord>, AkdStorageError> {
        ids.iter()
            .filter_map(|id| self.find_by_id::<St>(id).transpose())
            .collect()
    }

    async fn get_user_data(&self, username: &AkdLabel) -> Result<KeyData, AkdStorageError> {
        let states = self.values_of(username)?;
        if states.is_empty() {
            return Err(not_found("записи о человеке"));
        }
        Ok(KeyData { states })
    }

    async fn get_user_state(
        &self,
        username: &AkdLabel,
        flag: ValueStateRetrievalFlag,
    ) -> Result<ValueState, AkdStorageError> {
        self.state_of(username, flag)
    }

    async fn get_user_state_versions(
        &self,
        usernames: &[AkdLabel],
        flag: ValueStateRetrievalFlag,
    ) -> Result<HashMap<AkdLabel, (u64, AkdValue)>, AkdStorageError> {
        let mut found = HashMap::with_capacity(usernames.len());
        for username in usernames {
            match self.state_of(username, flag) {
                Ok(state) => {
                    found.insert(username.clone(), (state.version, state.value));
                }
                Err(AkdStorageError::NotFound(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(found)
    }
}
