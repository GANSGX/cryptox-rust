//! Резервная копия работающей базы.
//!
//! Копия снимается одной транзакцией чтения: все таблицы в ней на один момент, а запись
//! сообщений в это время не останавливается. Копия зашифрована так же, как база, и подписана
//! ключом данных: пропажа или подмена любой строки обнаружится до восстановления.
//! Сессий в копии нет, чтобы восстановление не вернуло в аккаунт тех, кого из него вывели.

use crate::{
    EncryptedStorageEngine, StorageError,
    aead::Key,
    key_ring, redb_err,
    tables::{
        ACCOUNTS_TABLE, BACKUP_TABLE, CHAT_KEYS_TABLE, CHATS_TABLE, HIDDEN_MESSAGES_TABLE,
        KEY_LOG_TABLE, KEY_RING_TABLE, LOGIN_NOTICES_TABLE, MEDIA_CHUNKS_TABLE, MEDIA_TABLE,
        MESSAGE_BYTES_TABLE, MESSAGES_TIMELINE_TABLE, PRIVATE_DATA_TABLE, READ_WATERMARKS_TABLE,
        SERVER_SECRETS_TABLE,
    },
};
use prost::Message;
use redb::{Builder, Database, Key as TableKey, ReadTransaction, TableDefinition};
use std::{
    fs, io,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

/// Столько данных пишется одной транзакцией: больше памяти копирование не занимает.
const BATCH_BYTES: usize = 32 * 1024 * 1024;
const CACHE_BYTES: usize = 64 * 1024 * 1024;
const SEAL_ROW: &[u8] = b"seal";

type Rows<K> = TableDefinition<'static, K, &'static [u8]>;

#[derive(Clone, PartialEq, Eq, Message)]
pub struct BackupInfo {
    #[prost(uint64, tag = "1")]
    pub created_ms: u64,
    #[prost(uint64, tag = "2")]
    pub records: u64,
    #[prost(bytes = "vec", tag = "3")]
    seal: Vec<u8>,
}

trait TableVisitor {
    fn visit<K: TableKey + 'static>(&mut self, table: Rows<K>) -> Result<(), StorageError>;
}

/// Новую таблицу нужно добавить и сюда, иначе она не попадет в копию.
fn visit_data_tables(visitor: &mut impl TableVisitor) -> Result<(), StorageError> {
    visitor.visit(ACCOUNTS_TABLE)?;
    visitor.visit(CHATS_TABLE)?;
    visitor.visit(CHAT_KEYS_TABLE)?;
    visitor.visit(MESSAGES_TIMELINE_TABLE)?;
    visitor.visit(MESSAGE_BYTES_TABLE)?;
    visitor.visit(HIDDEN_MESSAGES_TABLE)?;
    visitor.visit(READ_WATERMARKS_TABLE)?;
    visitor.visit(MEDIA_TABLE)?;
    visitor.visit(MEDIA_CHUNKS_TABLE)?;
    visitor.visit(PRIVATE_DATA_TABLE)?;
    visitor.visit(LOGIN_NOTICES_TABLE)?;
    visitor.visit(SERVER_SECRETS_TABLE)?;
    visitor.visit(KEY_LOG_TABLE)
}

/// Подпись содержимого. Обертки ключа данных в нее не входят: корневой ключ копии меняется.
struct Seal {
    hasher: blake3::Hasher,
    records: u64,
}

impl Seal {
    fn new(data_key: &Key) -> Self {
        let key = blake3::derive_key("cryptox 2026 storage backup seal v1", &**data_key);
        Self {
            hasher: blake3::Hasher::new_keyed(&key),
            records: 0,
        }
    }

    fn part(&mut self, bytes: &[u8]) {
        self.hasher.update(&(bytes.len() as u64).to_be_bytes());
        self.hasher.update(bytes);
    }

    fn row(&mut self, table: &str, key: &[u8], value: &[u8]) {
        for part in [table.as_bytes(), key, value] {
            self.part(part);
        }
        self.records += 1;
    }

    fn finish(mut self, created_ms: u64) -> BackupInfo {
        self.part(&created_ms.to_be_bytes());
        BackupInfo {
            created_ms,
            records: self.records,
            seal: self.hasher.finalize().as_bytes().to_vec(),
        }
    }
}

struct Copier<'a> {
    source: ReadTransaction,
    target: &'a Database,
    seal: Seal,
    cancel: &'a AtomicBool,
}

impl TableVisitor for Copier<'_> {
    fn visit<K: TableKey + 'static>(&mut self, table: Rows<K>) -> Result<(), StorageError> {
        use redb::TableHandle;
        let source = self.source.open_table(table).map_err(redb_err)?;
        let mut rows = source.range::<K::SelfType<'_>>(..).map_err(redb_err)?;
        let mut is_done = false;
        while !is_done {
            let txn = self.target.begin_write().map_err(redb_err)?;
            {
                let mut copy = txn.open_table(table).map_err(redb_err)?;
                let mut written = 0;
                while written < BATCH_BYTES {
                    if self.cancel.load(Ordering::Relaxed) {
                        return Err(StorageError::Cancelled);
                    }
                    let Some(row) = rows.next() else {
                        is_done = true;
                        break;
                    };
                    let (key, value) = row.map_err(redb_err)?;
                    let (key, value) = (key.value(), value.value());
                    self.seal
                        .row(table.name(), K::as_bytes(&key).as_ref(), value);
                    written += value.len();
                    copy.insert(key, value).map_err(redb_err)?;
                }
            }
            txn.commit().map_err(redb_err)?;
        }
        Ok(())
    }
}

struct Checker {
    source: ReadTransaction,
    seal: Seal,
}

impl TableVisitor for Checker {
    fn visit<K: TableKey + 'static>(&mut self, table: Rows<K>) -> Result<(), StorageError> {
        use redb::TableHandle;
        let source = self.source.open_table(table).map_err(redb_err)?;
        for row in source.range::<K::SelfType<'_>>(..).map_err(redb_err)? {
            let (key, value) = row.map_err(redb_err)?;
            let key = key.value();
            self.seal
                .row(table.name(), K::as_bytes(&key).as_ref(), value.value());
        }
        Ok(())
    }
}

fn io_err(e: &io::Error) -> StorageError {
    StorageError::File(e.to_string())
}

/// Файл появляется под своим именем, только когда он полностью записан и проверен.
fn publish(draft: &Path, path: &Path) -> io::Result<()> {
    fs::File::options().write(true).open(draft)?.sync_all()?;
    fs::rename(draft, path)?;
    #[cfg(unix)]
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        fs::File::open(dir)?.sync_all()?;
    }
    Ok(())
}

/// Выполняет работу с черновиком файла. При ошибке черновик не остается на диске.
fn with_draft<T>(
    path: &Path,
    work: impl FnOnce(&Path) -> Result<T, StorageError>,
) -> Result<T, StorageError> {
    if path.exists() {
        return Err(StorageError::File(format!("{} уже есть", path.display())));
    }
    let draft = path.with_extension("partial");
    // Черновик мог остаться после отключения питания
    match fs::remove_file(&draft) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(io_err(&e)),
        _ => {}
    }
    let result = work(&draft).and_then(|done| {
        publish(&draft, path).map_err(|e| io_err(&e))?;
        Ok(done)
    });
    if result.is_err() {
        let _ = fs::remove_file(&draft);
    }
    result
}

fn create_file(path: &Path) -> Result<Database, StorageError> {
    Builder::new()
        .set_cache_size(CACHE_BYTES)
        .create(path)
        .map_err(redb_err)
}

impl EncryptedStorageEngine {
    /// Снимает копию в новый файл и сразу проверяет ее. `cancel` прерывает работу.
    pub fn backup_to(
        &self,
        path: &Path,
        now_ms: u64,
        cancel: &AtomicBool,
    ) -> Result<BackupInfo, StorageError> {
        with_draft(path, |draft| {
            let target = create_file(draft)?;
            let mut copier = Copier {
                source: self.db.begin_read().map_err(redb_err)?,
                target: &target,
                seal: Seal::new(&self.data_key),
                cancel,
            };
            visit_data_tables(&mut copier)?;
            // Обертки ключа читаются тем же снимком, но в подпись не входят
            let unsigned = Seal::new(&self.data_key);
            let seal = std::mem::replace(&mut copier.seal, unsigned);
            copier.visit(KEY_RING_TABLE)?;
            let info = seal.finish(now_ms);
            drop(copier);

            let txn = target.begin_write().map_err(redb_err)?;
            txn.open_table(BACKUP_TABLE)
                .map_err(redb_err)?
                .insert(SEAL_ROW, info.encode_to_vec().as_slice())
                .map_err(redb_err)?;
            txn.commit().map_err(redb_err)?;
            check(&target, &self.data_key)?;
            Ok(info)
        })
    }
}

fn check(db: &Database, data_key: &Key) -> Result<BackupInfo, StorageError> {
    let source = db.begin_read().map_err(redb_err)?;
    let saved = {
        let table = source
            .open_table(BACKUP_TABLE)
            .map_err(|_| StorageError::NotABackup)?;
        let row = table
            .get(SEAL_ROW)
            .map_err(redb_err)?
            .ok_or(StorageError::NotABackup)?;
        BackupInfo::decode(row.value()).map_err(|_| StorageError::NotABackup)?
    };
    let mut checker = Checker {
        source,
        seal: Seal::new(data_key),
    };
    visit_data_tables(&mut checker).map_err(|_| StorageError::DiskTamperDetected)?;
    if checker.seal.finish(saved.created_ms) == saved {
        Ok(saved)
    } else {
        Err(StorageError::DiskTamperDetected)
    }
}

/// Проверяет, что в копии ничего не пропало и не изменилось.
pub fn verify_backup(path: &Path, root_key: &[u8; 32]) -> Result<BackupInfo, StorageError> {
    let db = Builder::new()
        .set_cache_size(CACHE_BYTES)
        .open(path)
        .map_err(redb_err)?;
    check(&db, &key_ring::load(&db, root_key)?)
}

/// Копирует резервную копию на место базы. Существующую базу не заменяет.
/// `finish` дорабатывает базу до того, как она появится под своим именем.
pub fn restore_backup(
    backup: &Path,
    root_key: &[u8; 32],
    path: &Path,
    finish: impl FnOnce(&EncryptedStorageEngine) -> Result<(), StorageError>,
) -> Result<BackupInfo, StorageError> {
    with_draft(path, |draft| {
        fs::copy(backup, draft).map_err(|e| io_err(&e))?;
        let info = verify_backup(draft, root_key)?;
        let engine = EncryptedStorageEngine::open_or_create(draft, root_key, 0)?;
        finish(&engine)?;
        let txn = engine.db.begin_write().map_err(redb_err)?;
        txn.delete_table(BACKUP_TABLE).map_err(redb_err)?;
        txn.commit().map_err(redb_err)?;
        Ok(info)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::tables::SESSIONS_TABLE;
    use redb::TableHandle;
    use std::collections::BTreeSet;

    #[derive(Default)]
    struct Names(BTreeSet<String>);

    impl TableVisitor for Names {
        fn visit<K: TableKey + 'static>(&mut self, table: Rows<K>) -> Result<(), StorageError> {
            self.0.insert(table.name().to_string());
            Ok(())
        }
    }

    #[test]
    fn every_table_is_copied_except_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.redb");
        let engine = EncryptedStorageEngine::open_or_create(path, &[1; 32], 64).unwrap();
        let mut copied = Names::default();
        visit_data_tables(&mut copied).unwrap();
        for special in [KEY_RING_TABLE.name(), SESSIONS_TABLE.name()] {
            copied.0.insert(special.to_string());
        }
        let txn = engine.db.begin_read().unwrap();
        let existing: BTreeSet<_> = txn
            .list_tables()
            .unwrap()
            .map(|table| table.name().to_string())
            .collect();
        assert_eq!(copied.0, existing);
    }
}
