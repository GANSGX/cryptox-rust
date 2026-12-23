//! Нагрузочный стенд Этапа 6 (`stage6_storage_bench.rs`).
//!
//! Замеряет реальную производительность зашифрованного дискового движка `cryptox-storage` (`redb` + `XChaCha20-Poly1305` + `AAD`):
//! 1. Пакетная запись с шифрованием на физический SSD (`Group Commit`: 50 000 сообщений пачками по 2 500).
//! 2. Курсорное чтение истории из 48-байтного составного B+Tree индекса на диске (`fetch_channel_history_from_disk`).

use cryptox_proto::{
    ChannelId, EncryptedEnvelope, MessageId, NONCE_LEN, PROTOCOL_VERSION_V1, TenantId, UserId,
};
use cryptox_storage::EncryptedStorageEngine;
use std::time::Instant;
use tempfile::tempdir;

#[allow(clippy::expect_used)]
fn main() {
    println!("==================================================================");
    println!("🚀 CRYPTOX-RUST: НАГРУЗОЧНЫЙ СТЕНД ЭТАПА 6 (ENCRYPTED DISK)");
    println!("==================================================================");

    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("bench_storage.redb");
    let storage_root_key = [0x55_u8; 32];

    let engine = EncryptedStorageEngine::open_or_create(&db_path, &storage_root_key, 100_000)
        .expect("open storage");

    let tenant = TenantId::new_v7();
    let (alice, bob) = (UserId::new_v7(), UserId::new_v7());
    let channel_id = ChannelId::deterministic_direct(tenant, alice, bob);
    // Содержимое диску безразлично: берется конверт обычного размера
    let template_env = EncryptedEnvelope {
        protocol_version: PROTOCOL_VERSION_V1,
        tenant_id: tenant.to_vec(),
        channel_id: channel_id.to_vec(),
        message_id: MessageId::new_v7().to_vec(),
        sender_user_id: alice.to_vec(),
        key_epoch: 1,
        nonce: vec![1; NONCE_LEN],
        ciphertext: vec![2; 144],
        ed25519_signature: vec![3; 64],
        ..EncryptedEnvelope::default()
    };

    // ------------------------------------------------------------------
    // ТЕСТ 1: Group Commit запись 50 000 зашифрованных сообщений на физический диск
    // (каждая запись дополнительно шифруется XChaCha20-Poly1305 с 48-байтным ключом в AAD!)
    // ------------------------------------------------------------------
    let total_msgs: usize = 50_000;
    let batch_size: usize = 2_500;
    let mut all_ids: Vec<MessageId> = Vec::with_capacity(total_msgs);
    for _ in 0..total_msgs {
        all_ids.push(MessageId::new_v7());
    }

    let start_write = Instant::now();
    for chunk_ids in all_ids.chunks(batch_size) {
        let mut batch = Vec::with_capacity(chunk_ids.len());
        for mid in chunk_ids {
            let mut env = template_env.clone();
            env.message_id = mid.to_vec();
            batch.push(env);
        }
        engine
            .commit_messages_batch(&batch)
            .expect("commit disk batch");
    }
    let elapsed_write = start_write.elapsed();
    let write_rps = (total_msgs as f64) / elapsed_write.as_secs_f64();
    let file_size_mb =
        (std::fs::metadata(&db_path).expect("meta").len() as f64) / (1024.0 * 1024.0);

    println!(
        "\n[1] Дисковый ACID Group Commit (50 000 сообщений + XChaCha20-Poly1305 At-Rest + redb B+Tree fsync):"
    );
    println!("    • Записано на SSD:         {total_msgs} сообщений (пачками по {batch_size})");
    println!("    • Размер файла БД на SSD:  {:.2} МБ", file_size_mb);
    println!(
        "    • Скорость записи на диск: {:.0} зашифрованных записей/сек",
        write_rps
    );

    // ------------------------------------------------------------------
    // ТЕСТ 2: Курсорное чтение и дешифрование истории напрямую с диска (48-байтный B+Tree Range)
    // ------------------------------------------------------------------
    let page_reads: usize = 10_000;
    let mid_cursor = all_ids[total_msgs / 2];
    let start_disk_read = Instant::now();
    for _ in 0..page_reads {
        let page = engine
            .fetch_channel_history_from_disk(tenant, channel_id, Some(mid_cursor), 20)
            .expect("disk range read");
        std::hint::black_box(page);
    }
    let elapsed_disk_read = start_disk_read.elapsed();
    let pages_sec = (page_reads as f64) / elapsed_disk_read.as_secs_f64();
    let msgs_read_sec = ((page_reads * 20) as f64) / elapsed_disk_read.as_secs_f64();
    let page_us = (elapsed_disk_read.as_micros() as f64) / (page_reads as f64);

    println!(
        "\n[2] Курсорное чтение истории с диска по 48-байтному ключу [Tenant||Channel||UUIDv7] (20 сообщ/стр):"
    );
    println!(
        "    • Прочитано с диска:       {page_reads} страниц ({} расшифрованных с диска конвертов)",
        page_reads * 20
    );
    println!(
        "    • Скорость чтения с диска: {:.0} страниц/сек ({:.0} конвертов/сек!)",
        pages_sec, msgs_read_sec
    );
    println!(
        "    • Задержка на страницу:    {:.2} мкс (0 OFFSET, O(log N) B+Tree seek)",
        page_us
    );

    println!("==================================================================");
}
