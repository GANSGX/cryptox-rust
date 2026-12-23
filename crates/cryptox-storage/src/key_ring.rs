//! Ключ данных и его обертки.
//!
//! Записи шифрует случайный ключ данных. Он лежит в самой базе, запертый корневым ключом из
//! файла вне базы. Поэтому корневой ключ меняется мгновенно, без перешифровки всей переписки.
//! На время замены обертки две: сервер откроет базу и со старым ключом, и с новым.

use crate::{
    StorageError,
    aead::{self, Key},
    redb_err,
    tables::{ACCOUNTS_TABLE, KEY_RING_TABLE},
};
use rand_core::{OsRng, RngCore};
use redb::{Database, ReadableTable, ReadableTableMetadata, Table};
use std::path::Path;
use zeroize::Zeroizing;

const AAD: &[u8] = b"cryptox.storage.data-key.v1";

type RingTable<'txn> = Table<'txn, [u8; 16], &'static [u8]>;

/// Номер корневого ключа: по нему видно, подходит ли ключ к базе.
fn key_id(root: &[u8; 32]) -> [u8; 16] {
    let hash = blake3::derive_key("cryptox 2026 storage root key id v1", root);
    let mut id = [0u8; 16];
    id.copy_from_slice(&hash[..16]);
    id
}

fn wrapping_key(root: &[u8; 32]) -> Key {
    Zeroizing::new(blake3::derive_key(
        "cryptox 2026 storage root key wrap v1",
        root,
    ))
}

fn read_data_key(
    table: &impl ReadableTable<[u8; 16], &'static [u8]>,
    root: &[u8; 32],
) -> Result<Key, StorageError> {
    let wrapped = table
        .get(key_id(root))
        .map_err(redb_err)?
        .ok_or(StorageError::WrongRootKey)?;
    let raw = Zeroizing::new(aead::open(&wrapping_key(root), AAD, wrapped.value())?);
    raw.as_slice()
        .try_into()
        .map(Zeroizing::new)
        .map_err(|_| StorageError::DiskTamperDetected)
}

fn wrap(table: &mut RingTable<'_>, root: &[u8; 32], data_key: &Key) -> Result<(), StorageError> {
    let wrapped = aead::seal(&wrapping_key(root), AAD, &**data_key)?;
    table
        .insert(key_id(root), wrapped.as_slice())
        .map_err(redb_err)?;
    Ok(())
}

/// Открывает ключ данных существующей базы, ничего в ней не меняя.
pub(crate) fn load(db: &Database, root: &[u8; 32]) -> Result<Key, StorageError> {
    let txn = db.begin_read().map_err(redb_err)?;
    let ring = txn
        .open_table(KEY_RING_TABLE)
        .map_err(|_| StorageError::UnsupportedFormat)?;
    read_data_key(&ring, root)
}

/// Открывает ключ данных. В новой базе создает его.
pub(crate) fn load_or_create(db: &Database, root: &[u8; 32]) -> Result<Key, StorageError> {
    let txn = db.begin_write().map_err(redb_err)?;
    let data_key = {
        let mut ring = txn.open_table(KEY_RING_TABLE).map_err(redb_err)?;
        let accounts = txn.open_table(ACCOUNTS_TABLE).map_err(redb_err)?;
        if !ring.is_empty().map_err(redb_err)? {
            read_data_key(&ring, root)?
        } else if accounts.is_empty().map_err(redb_err)? {
            let mut fresh = Zeroizing::new([0u8; 32]);
            OsRng.fill_bytes(&mut *fresh);
            wrap(&mut ring, root, &fresh)?;
            fresh
        } else {
            return Err(StorageError::UnsupportedFormat);
        }
    };
    txn.commit().map_err(redb_err)?;
    Ok(data_key)
}

/// Первый шаг замены: базу открывают оба ключа. Сервер должен быть остановлен.
pub fn add_root_key(path: &Path, current: &[u8; 32], next: &[u8; 32]) -> Result<(), StorageError> {
    let db = Database::open(path).map_err(redb_err)?;
    let txn = db.begin_write().map_err(redb_err)?;
    {
        let mut ring = txn.open_table(KEY_RING_TABLE).map_err(redb_err)?;
        let data_key = read_data_key(&ring, current)?;
        wrap(&mut ring, next, &data_key)?;
    }
    txn.commit().map_err(redb_err)
}

/// Последний шаг замены: базу открывает только `current`.
pub fn retire_other_root_keys(path: &Path, current: &[u8; 32]) -> Result<(), StorageError> {
    let db = Database::open(path).map_err(redb_err)?;
    let txn = db.begin_write().map_err(redb_err)?;
    {
        let mut ring = txn.open_table(KEY_RING_TABLE).map_err(redb_err)?;
        read_data_key(&ring, current)?;
        let own = key_id(current);
        ring.retain(|id, _| id == own).map_err(redb_err)?;
    }
    txn.commit().map_err(redb_err)
}
