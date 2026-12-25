//! Ожидание того, что сервер делает в фоне.

use std::time::{Duration, Instant};

/// Срок с запасом: машины GitHub бывают в десятки раз медленнее. Удачный тест он не замедляет.
const LIMIT: Duration = Duration::from_secs(60);

/// Ждет, пока `check` не вернет значение.
pub async fn wait_for<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(started.elapsed() < LIMIT, "не дождались: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
