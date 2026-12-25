//! Сервер сам снимает копию, а после потери базы люди входят и видят свою переписку.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{STORAGE_KEY, TestServer, device::PASSWORD, start_at, start_with};
use cryptox_storage::restore_backup;
use edge_gateway::backups::{self, BackupOptions};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

async fn wait_for_copies(dir: &Path, count: usize) -> PathBuf {
    for _ in 0..300 {
        let mut all = backups::list(dir).unwrap_or_default();
        if all.len() >= count {
            return all.remove(all.len() - 1);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("копия не появилась");
}

fn backup_metric(metrics: &str) -> u64 {
    let line = metrics
        .lines()
        .find_map(|l| l.strip_prefix("cryptox_last_backup_timestamp_seconds "))
        .unwrap();
    line.parse().unwrap()
}

async fn texts(srv: &TestServer, user: &str, peer: &str) -> Vec<String> {
    let history = srv.history(user, peer).await;
    history.into_iter().map(|m| m.text).collect()
}

#[tokio::test]
async fn people_return_to_their_chats_after_the_database_is_lost() {
    let dir = tempfile::tempdir().unwrap();
    let copies = dir.path().join("copies");
    let backups = BackupOptions {
        dir: copies.clone(),
        every_ms: 24 * 3_600_000,
        keep: 5,
    };
    let srv = start_with(|options| options.backups = Some(backups)).await;
    // Первая копия снимается при запуске, следующая по просьбе владельца
    wait_for_copies(&copies, 1).await;
    srv.register("anna").await;
    srv.register("boris").await;
    srv.send("anna", "boris", "до копии").await;
    let cookie = format!("Cookie: {}\r\n", srv.cookie_of("anna"));
    // Имя копии содержит секунду
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    assert_eq!(srv.admin("POST", "/backup", "").await.status(), 202);
    let outside = srv.raw("POST", "/backup", "", "text/plain", b"").await;
    assert_eq!(outside.status(), 404);
    let copy = wait_for_copies(&copies, 2).await;
    let metrics = srv.admin("GET", "/metrics", "").await.text();
    assert!(backup_metric(&metrics) > 1_700_000_000);
    srv.send("anna", "boris", "после копии").await;
    srv.stop().await;

    let db = dir.path().join("restored.redb");
    let tenant = edge_gateway::state::tenant_id().unwrap();
    restore_backup(&copy, &STORAGE_KEY, &db, |engine| {
        key_log_svc::record_restore(engine, tenant, None, common::device::clock()).unwrap();
        Ok(())
    })
    .unwrap();
    let srv = start_at(&db).await;
    let request = common::request(cryptox_proto::ClientWireOp::GetState, "anna");
    let old_session = srv.proto_with(&cookie, &request).await;
    assert_eq!(old_session.status(), 401, "сессии не восстанавливаются");
    for user in ["anna", "boris"] {
        srv.login(user, PASSWORD).await.unwrap();
    }
    assert_eq!(texts(&srv, "boris", "anna").await, ["до копии"]);
    srv.send("boris", "anna", "мы вернулись").await;
    assert_eq!(
        texts(&srv, "anna", "boris").await,
        ["до копии", "мы вернулись"]
    );
}

#[tokio::test]
async fn backups_can_be_left_off() {
    let srv = start_with(|_| {}).await;
    assert_eq!(srv.admin("POST", "/backup", "").await.status(), 404);
    let metrics = srv.admin("GET", "/metrics", "").await.text();
    assert_eq!(backup_metric(&metrics), 0);
}

#[tokio::test]
async fn a_failed_copy_is_not_reported_as_made_and_does_not_block_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let copies = dir.path().join("copies");
    let backups = BackupOptions {
        dir: copies.clone(),
        every_ms: 24 * 3_600_000,
        keep: 5,
    };
    let srv = start_with(|options| options.backups = Some(backups)).await;
    wait_for_copies(&copies, 1).await;
    let made_at = async || backup_metric(&srv.admin("GET", "/metrics", "").await.text());
    let first = made_at().await;
    // Диск с копиями отключили: на его месте нет папки
    std::fs::remove_dir_all(&copies).unwrap();
    std::fs::write(&copies, b"").unwrap();
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    assert_eq!(srv.admin("POST", "/backup", "").await.status(), 202);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(made_at().await, first, "неудача выдана за копию");

    std::fs::remove_file(&copies).unwrap();
    std::fs::create_dir(&copies).unwrap();
    // Чужая страница в браузере владельца не может запускать копирование
    let foreign = "Origin: https://evil.example\r\n";
    let refused = srv.admin_with(foreign, "POST", "/backup").await;
    assert_eq!(refused.status(), 403);
    assert_eq!(srv.admin("POST", "/backup", "").await.status(), 202);
    wait_for_copies(&copies, 1).await;
}
