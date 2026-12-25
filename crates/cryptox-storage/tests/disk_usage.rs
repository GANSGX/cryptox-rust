//! Место в квоте должно совпадать с местом на диске, иначе люди займут его вдвое больше.

#![allow(clippy::cast_precision_loss, clippy::unwrap_used)]

use cryptox_proto::{TenantId, UserId};
use cryptox_storage::{EncryptedStorageEngine, NewChunk};
use redb::Database;

/// Отношение занятых страниц к тому, что посчитала квота, и ко всей длине файла.
fn measure(chunk_bytes: usize) -> (f64, f64) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.redb");
    let tenant = TenantId::from_parts(1_790_000_000_000, [7; 10]);
    let owner = UserId::from_parts(1_790_000_000_000, [3; 10]);
    let pages = || {
        let db = Database::open(&path).unwrap();
        let txn = db.begin_write().unwrap();
        let stats = txn.stats().unwrap();
        let used = stats.allocated_pages() * stats.page_size() as u64;
        txn.abort().unwrap();
        used
    };
    let open = || EncryptedStorageEngine::open_or_create(&path, &[9; 32], 64).unwrap();
    drop(open());
    let empty = pages();
    let count = u32::try_from((4_000_000 / chunk_bytes).min(300)).unwrap();
    let storage = open();
    for index in 0..count {
        let chunk = NewChunk {
            media_id: [1; 16],
            index,
            data: &vec![7; chunk_bytes],
            owner,
            now_ms: 1,
            max_media_bytes: u64::MAX,
        };
        storage.put_media_chunk(tenant, &chunk).unwrap();
    }
    let counted = storage.get_media(tenant, [1; 16]).unwrap().unwrap().bytes;
    drop(storage);
    let used = (pages() - empty) as f64;
    let total = f64::from(count) * chunk_bytes as f64;
    (used / counted as f64, used / total)
}

#[test]
fn a_quota_counts_the_real_place_on_the_disk() {
    // Размеры приложения со служебными данными шифра, а дальше неудобные для базы
    let sizes = [130_040, 32_040, 100, 700, 3_000, 5_000, 33_000, 66_000];
    let measured: Vec<(f64, f64)> = std::thread::scope(|scope| {
        let threads = sizes.map(|size| scope.spawn(move || measure(size)));
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    for (size, (by_quota, by_length)) in sizes.into_iter().zip(measured) {
        println!("{size}: к квоте {by_quota:.2}, к длине {by_length:.2}");
        assert!((0.4..1.35).contains(&by_quota), "{size}: {by_quota:.2}");
        if size == 130_040 || size == 32_040 {
            assert!(by_length < 1.15, "{size}: {by_length:.2}");
        }
    }
}
