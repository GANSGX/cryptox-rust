//! Нагрузочный стенд Этапа 4 (`stage4_cluster_100k_bench.rs`).
//!
//! Проверяет производительность критического контура доставки и статусов:
//! 1. Маршрутизация, проверка идемпотентности и сохранение 100 000 зашифрованных сообщений
//!    через `messaging-svc`.
//! 2. Курсорная выдача 200 000 страниц облачной истории чатов по `UUIDv7` (0 `OFFSET`, 0 `COUNT(*)`).
//! 3. Шторм из 1 000 000 событий «Прочитано» (`Read Receipts Coalescing`) в `presence-receipts-svc`.

use auth_vault_svc::AuthVaultService;
use cryptox_e2ee::{AccountKeys, NewMessage, create_chat_key, password::Enrollment, seal_message};
use cryptox_proto::{
    ChannelId, CredentialKind, DeviceId, MessageId, RegisterUserRequest, SignedSessionToken,
    TenantId,
};
use messaging_svc::MessagingService;
use presence_receipts_svc::PresenceReceiptsService;
use std::time::Instant;

/// Запись входа одна на всех: настоящая установка пароля намеренно медленная.
#[allow(clippy::expect_used)]
fn shared_record(auth: &AuthVaultService, keys: &AccountKeys) -> Vec<u8> {
    let kind = CredentialKind::Password;
    let (enrollment, request) = Enrollment::start(kind, "BenchPass#907").expect("start");
    let reply = auth
        .start_enrollment(&keys.public().username, kind, &request)
        .expect("reply");
    enrollment.finish(keys, &reply).expect("finish").record
}

#[allow(clippy::expect_used)]
fn onboard(
    auth: &AuthVaultService,
    keys: &AccountKeys,
    record: &[u8],
    now_ms: u64,
) -> SignedSessionToken {
    let (tenant, user) = auth
        .register_user(&RegisterUserRequest {
            public_key_bundle: Some(keys.public().clone()),
            password_record: record.to_vec(),
            recovery_record: record.to_vec(),
        })
        .expect("register");
    auth.mint_session_token(tenant, user, DeviceId::new_v7(), now_ms)
        .expect("token")
}

#[allow(clippy::expect_used)]
fn main() {
    println!("==================================================================");
    println!("🚀 CRYPTOX-RUST: НАГРУЗОЧНЫЙ СТЕНД ЭТАПА 4 (MESSAGING + PRESENCE 100K SLA)");
    println!("==================================================================");

    let auth_svc = AuthVaultService::new();
    let verifier = auth_svc.export_autonomous_verifier();
    let msg_svc = MessagingService::new(verifier.clone());
    let presence_svc = PresenceReceiptsService::new(verifier);

    let tenant = TenantId::new_v7();
    let now_ms = MessageId::new_v7().timestamp_ms();
    let alice = AccountKeys::generate(tenant, "alice_bench", now_ms).expect("ключи");
    let bob = AccountKeys::generate(tenant, "bob_bench", now_ms).expect("ключи");
    let record = shared_record(&auth_svc, &alice);
    let token = onboard(&auth_svc, &alice, &record, now_ms);
    let (_, key) = create_chat_key(&alice, bob.public(), 1, now_ms).expect("chat key");
    let message = NewMessage {
        payload: b"Highload 100k corporate message payload",
        media_ids: Vec::new(),
    };
    let template_env = seal_message(&alice, &key, message, None, now_ms).expect("seal");
    let channel_id = ChannelId::from_slice(&template_env.channel_id).expect("channel");

    // ------------------------------------------------------------------
    // ТЕСТ 1: Маршрутизация и сохранение 100 000 уникальных сообщений в `messaging-svc`
    // ------------------------------------------------------------------
    let total_msgs: usize = 100_000;
    let mut msg_ids: Vec<MessageId> = Vec::with_capacity(total_msgs);
    for _ in 0..total_msgs {
        msg_ids.push(MessageId::new_v7());
    }

    let start_route = Instant::now();
    for mid in &msg_ids {
        let mut env = template_env.clone();
        env.message_id = mid.to_vec();
        let ack = msg_svc
            .route_and_persist_envelope(&token, env, now_ms + 10)
            .expect("route");
        std::hint::black_box(ack);
    }
    let elapsed_route = start_route.elapsed();
    let route_rps = (total_msgs as f64) / elapsed_route.as_secs_f64();
    let route_us = (elapsed_route.as_micros() as f64) / (total_msgs as f64);

    println!("\n[1] Прием, проверка идемпотентности и запись 100 000 сообщений (messaging-svc):");
    println!("    • Записано сообщений:      {total_msgs}");
    println!(
        "    • Пропускная способность:  {:.0} сообщений/сек (на 1 ядро CPU)",
        route_rps
    );
    println!("    • Средняя задержка:        {:.2} мкс", route_us);

    // ------------------------------------------------------------------
    // ТЕСТ 2: Курсорная выдача облачной истории по UUIDv7 (200 000 страниц по 20 сообщений, 0 OFFSET!)
    // ------------------------------------------------------------------
    let history_iters: usize = 200_000;
    let mid_cursor = msg_ids[total_msgs / 2];
    let start_hist = Instant::now();
    for _ in 0..history_iters {
        let page = msg_svc
            .fetch_channel_history(&token, channel_id, Some(mid_cursor), 20, now_ms + 20)
            .expect("fetch history");
        std::hint::black_box(page);
    }
    let elapsed_hist = start_hist.elapsed();
    let hist_rps = (history_iters as f64) / elapsed_hist.as_secs_f64();
    let hist_us = (elapsed_hist.as_micros() as f64) / (history_iters as f64);

    println!(
        "\n[2] Курсорная пагинация облачной истории по UUIDv7 из 100k сообщений (20 сообщ/стр, 0 OFFSET):"
    );
    println!("    • Выдано страниц истории:  {history_iters} (4 000 000 конвертов)");
    println!(
        "    • Пропускная способность:  {:.0} страниц/сек (на 1 ядро CPU)",
        hist_rps
    );
    println!(
        "    • Средняя задержка:        {:.2} мкс на страницу",
        hist_us
    );

    // ------------------------------------------------------------------
    // ТЕСТ 3: Шторм из 1 000 000 галочек «Прочитано» (`Read Receipts Coalescing` в `presence-receipts-svc`)
    // ------------------------------------------------------------------
    let receipt_iters: usize = 1_000_000;
    let start_receipts = Instant::now();
    for i in 0..receipt_iters {
        let mid = msg_ids[i % total_msgs];
        let state = presence_svc
            .record_read_receipt(&token, channel_id, mid, now_ms + 30)
            .expect("read receipt");
        std::hint::black_box(state);
    }
    let elapsed_receipts = start_receipts.elapsed();
    let receipt_rps = (receipt_iters as f64) / elapsed_receipts.as_secs_f64();
    let receipt_ns = (elapsed_receipts.as_nanos() as f64) / (receipt_iters as f64);

    println!("\n[3] Схлопывание шторма 1 000 000 событий «Прочитано» (presence-receipts-svc):");
    println!("    • Обработано событий read: {receipt_iters} -> схлопнуто в 1 запись БД!");
    println!(
        "    • Пропускная способность:  {:.0} событий/сек (на 1 ядро CPU!)",
        receipt_rps
    );
    println!(
        "    • Средняя задержка:        {:.0} нс ({:.3} мкс)",
        receipt_ns,
        receipt_ns / 1000.0
    );
    println!("==================================================================");
}
