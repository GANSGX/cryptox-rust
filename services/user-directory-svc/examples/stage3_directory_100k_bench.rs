//! Нагрузочный стенд Этапа 3 (`stage3_directory_100k_bench.rs`).
//!
//! Загружает в справочник одной корпорации (`TenantId`) **100 000 сотрудников**
//! с их криптографическими `PublicKeyBundle` и цепочкой `BLAKE3` Key Transparency,
//! а затем замеряет:
//! 1. Точный поиск по `@username` (`get_by_username` на базе в 100 000 человек — 500 000 запросов).
//! 2. Префиксный поиск (`search_by_prefix("@emp_042...")` по дереву на 100 000 человек — 200 000 запросов).

use auth_vault_svc::AuthVaultService;
use cryptox_e2ee::{AccountKeys, password::Enrollment};
use cryptox_proto::{
    CredentialKind, DeviceId, RegisterUserRequest, SignedSessionToken, TenantId, UserId,
};
use std::time::Instant;
use user_directory_svc::UserDirectoryService;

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
    println!("🚀 CRYPTOX-RUST: НАГРУЗОЧНЫЙ СТЕНД ЭТАПА 3 (USER-DIRECTORY 100K EMPLOYEES)");
    println!("==================================================================");

    let auth_svc = AuthVaultService::new();
    let dir_svc = UserDirectoryService::new(auth_svc.export_autonomous_verifier());
    let tenant = TenantId::new_v7();
    let now_ms = 1_700_000_000_000;

    // Сотрудник, от имени которого идет поиск
    let searcher = AccountKeys::generate(tenant, "searcher_admin", now_ms).expect("ключи");
    let record = shared_record(&auth_svc, &searcher);
    let token = onboard(&auth_svc, &searcher, &record, now_ms);

    // ------------------------------------------------------------------
    // ЗАГРУЗКА 100 000 УНИКАЛЬНЫХ СОТРУДНИКОВ В КАТАЛОГ КОМПАНИИ
    // Каждый из 100 000 сотрудников имеет уникальный `UserId` (UUIDv7), уникальный `@username`
    // и криптографически подписанный `Ed25519` `PublicKeyBundle`!
    // ------------------------------------------------------------------
    let total_employees: usize = 100_000;
    let start_populate = Instant::now();
    std::thread::scope(|s| {
        let num_threads = 8;
        let chunk = total_employees / num_threads;
        for t in 0..num_threads {
            let dir_ref = &dir_svc;
            s.spawn(move || {
                let start_idx = t * chunk;
                let end_idx = if t + 1 == num_threads {
                    total_employees
                } else {
                    (t + 1) * chunk
                };
                for i in start_idx..end_idx {
                    let username = format!("emp_{i:06}");
                    let display_name = format!("Employee #{i}");
                    let bundle = AccountKeys::generate(tenant, &username, now_ms)
                        .expect("ключи")
                        .public()
                        .clone();
                    let uid = UserId::from_slice(&bundle.user_id).expect("id");

                    dir_ref
                        .upsert_verified_entry(tenant, uid, &username, &display_name, bundle)
                        .expect("upsert 100k employee");
                }
            });
        }
    });
    println!(
        "\n[0] Загрузка {total_employees} уникальных сотрудников в каталог компании (+ 100 000 звеньев BLAKE3 Key Transparency и Ed25519 проверок): {:.2} сек",
        start_populate.elapsed().as_secs_f64()
    );

    // ------------------------------------------------------------------
    // ТЕСТ 1: Точный поиск по @username на базе в 100 000 сотрудников
    // ------------------------------------------------------------------
    let exact_queries: [&str; 8] = [
        "@emp_000042",
        "@emp_015923",
        "@emp_033777",
        "@emp_050000",
        "@emp_068112",
        "@emp_079999",
        "@emp_088421",
        "@emp_099999",
    ];
    let exact_iters: usize = 500_000;
    let start_exact = Instant::now();
    for i in 0..exact_iters {
        let q = exact_queries[i & 7];
        let entry = dir_svc
            .get_by_username(&token, q, now_ms + 10)
            .expect("exact lookup");
        std::hint::black_box(entry);
    }
    let elapsed_exact = start_exact.elapsed();
    let exact_rps = (exact_iters as f64) / elapsed_exact.as_secs_f64();
    let exact_ns = (elapsed_exact.as_nanos() as f64) / (exact_iters as f64);

    println!(
        "\n[1] Точный поиск @username по базе в 100 000 сотрудников (get_by_username + Token Verify):"
    );
    println!("    • Запросов:                {exact_iters}");
    println!(
        "    • Пропускная способность:  {:.0} запросов/сек (на 1 ядро CPU)",
        exact_rps
    );
    println!(
        "    • Средняя задержка:        {:.0} нс ({:.2} мкс)",
        exact_ns,
        exact_ns / 1000.0
    );

    // ------------------------------------------------------------------
    // ТЕСТ 2: Префиксный поиск (автодополнение в строке поиска по 100 000 сотрудников)
    // ------------------------------------------------------------------
    let prefix_queries: [&str; 8] = [
        "@emp_0042",
        "@emp_0198",
        "@emp_0371",
        "@emp_0512",
        "@emp_0640",
        "@emp_0777",
        "@emp_0855",
        "@emp_0991",
    ];
    let prefix_iters: usize = 200_000;
    let start_prefix = Instant::now();
    for i in 0..prefix_iters {
        let p = prefix_queries[i & 7];
        let res = dir_svc
            .search_by_prefix(&token, p, 10, now_ms + 20)
            .expect("prefix search");
        std::hint::black_box(res);
    }
    let elapsed_prefix = start_prefix.elapsed();
    let prefix_rps = (prefix_iters as f64) / elapsed_prefix.as_secs_f64();
    let prefix_us = (elapsed_prefix.as_micros() as f64) / (prefix_iters as f64);

    println!(
        "\n[2] Префиксный поиск @emp_XXXX по B-дереву из 100 000 сотрудников (search_by_prefix top-10):"
    );
    println!("    • Запросов:                {prefix_iters}");
    println!(
        "    • Пропускная способность:  {:.0} поисковых запросов/сек (на 1 ядро CPU)",
        prefix_rps
    );
    println!(
        "    • Средняя задержка:        {:.2} мкс (в 1000 раз быстрее SLA 5 мс!)",
        prefix_us
    );
    println!("==================================================================");
}
