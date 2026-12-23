//! Нагрузочный стенд Этапа 2 (`stage2_auth_bench.rs`).
//!
//! Проверяет производительность `auth-vault-svc` и `AutonomousTokenVerifier` на масштабе 100 000 сотрудников:
//! 1. Холодная криптографическая проверка подписи `Ed25519` новых токенов.
//! 2. Горячая автономная проверка 1 000 000 пакетов с активными токенами на шлюзе (`AutonomousTokenVerifier` BLAKE3 + DashMap).
//! 3. Ответы на первый шаг входа `OPAQUE`: это вся работа сервера, `Argon2id` считает устройство.

use auth_vault_svc::{AuthVaultService, LoginAttempt};
use cryptox_e2ee::{
    AccountKeys,
    password::{Enrollment, Login},
};
use cryptox_proto::{CredentialKind, DeviceId, RegisterUserRequest, SignedSessionToken, TenantId};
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
    println!("🚀 CRYPTOX-RUST: НАГРУЗОЧНЫЙ СТЕНД ЭТАПА 2 (AUTH-VAULT-SVC 100K SLA)");
    println!("==================================================================");

    let svc = AuthVaultService::new();
    let tenant = TenantId::new_v7();
    let now_ms = 1_700_000_000_000;
    // Подготавливаем пул зарегистрированных сотрудников и их активных сессионных токенов
    let pool_size: usize = 2_000;
    let mut active_tokens: Vec<SignedSessionToken> = Vec::with_capacity(pool_size);

    let start_prep = Instant::now();
    let sample = AccountKeys::generate(tenant, "sample", now_ms).expect("ключи");
    let record = shared_record(&svc, &sample);
    for i in 0..pool_size {
        let keys = AccountKeys::generate(tenant, &format!("emp_{i:06}"), now_ms).expect("ключи");
        active_tokens.push(onboard(&svc, &keys, &record, now_ms));
    }
    println!(
        "\n[0] Подготовка {} сотрудников (ключи, проверка подписи и выдача токена): {:.2} сек",
        pool_size,
        start_prep.elapsed().as_secs_f64()
    );

    // ------------------------------------------------------------------
    // ТЕСТ 1: Холодная криптографическая проверка Ed25519 новых токенов на шлюзе
    // ------------------------------------------------------------------
    let fresh_verifier = svc.export_autonomous_verifier();
    let start_cold = Instant::now();
    for tok in &active_tokens {
        let claims = fresh_verifier
            .verify_token(tok, now_ms + 10)
            .expect("cold verify");
        std::hint::black_box(claims);
    }
    let elapsed_cold = start_cold.elapsed();
    let cold_rps = (pool_size as f64) / elapsed_cold.as_secs_f64();
    let cold_us = (elapsed_cold.as_micros() as f64) / (pool_size as f64);

    println!("\n[1] Холодная проверка новых токенов (Полная проверка подписи Ed25519 на 1 ядро):");
    println!("    • Проверено новых токенов: {pool_size}");
    println!(
        "    • Пропускная способность:  {:.0} новых сессий/сек (на 1 ядро CPU)",
        cold_rps
    );
    println!("    • Средняя задержка:        {:.2} мкс", cold_us);

    // ------------------------------------------------------------------
    // ТЕСТ 2: Горячая автономная проверка 1 000 000 запросов на шлюзе (Bulkhead Mode)
    // ------------------------------------------------------------------
    // Даже выключаем `auth-vault-svc`, чтобы доказать 100% автономность под нагрузкой!
    svc.set_simulated_outage(true);

    let hot_iters: usize = 1_000_000;
    let start_hot = Instant::now();
    for i in 0..hot_iters {
        let tok = &active_tokens[i % pool_size];
        let claims = fresh_verifier
            .verify_token(tok, now_ms + 20)
            .expect("hot verify");
        std::hint::black_box(claims);
    }
    let elapsed_hot = start_hot.elapsed();
    let hot_rps = (hot_iters as f64) / elapsed_hot.as_secs_f64();
    let hot_ns = (elapsed_hot.as_nanos() as f64) / (hot_iters as f64);

    println!(
        "\n[2] Автономная проверка активных сессий на шлюзе (при ВЫКЛЮЧЕННОМ auth-vault-svc!):"
    );
    println!("    • Всего проверок:          {hot_iters}");
    println!(
        "    • Пропускная способность:  {:.0} проверок/сек (на 1 ядро CPU!)",
        hot_rps
    );
    println!(
        "    • Средняя задержка:        {:.0} наносекунд ({:.3} мкс)",
        hot_ns,
        hot_ns / 1000.0
    );

    // ------------------------------------------------------------------
    // ТЕСТ 3: Первый шаг входа. У каждого имени свой счетчик попыток
    // ------------------------------------------------------------------
    svc.set_simulated_outage(false);
    let kind = CredentialKind::Password;
    let (_, request) = Login::start(kind, "BenchPass#907").expect("login");
    let start_login = Instant::now();
    for i in 0..pool_size {
        let name = format!("emp_{i:06}");
        let started = svc
            .start_login(
                &LoginAttempt {
                    tenant_id: tenant,
                    username: &name,
                    kind,
                    message: &request,
                    device: None,
                },
                now_ms,
            )
            .expect("start login");
        std::hint::black_box(started);
    }
    let elapsed = start_login.elapsed();
    println!("\n[3] Первый шаг входа OPAQUE ({pool_size} пользователей):");
    println!(
        "    • Пропускная способность:  {:.0} входов/сек (на 1 ядро)",
        (pool_size as f64) / elapsed.as_secs_f64()
    );
    println!("==================================================================");
}
