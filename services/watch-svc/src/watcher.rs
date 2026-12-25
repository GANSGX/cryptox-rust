//! Проверяет мессенджер, ведет историю и сообщает о сбоях.

use crate::{
    DAY_MS, MINUTE_MS,
    config::Config,
    history::History,
    http::Http,
    incidents::IncidentTracker,
    journal::{self, Filter, Level},
    machine::{Load, Machine},
    problems::{self, Facts, Problem},
    samples::Metrics,
    services::{Judge, Probe, Service, State},
    telegram::{Alerts, Telegram},
};
use serde::Serialize;
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock},
    time::Duration,
};

pub const CHECK_EVERY: Duration = Duration::from_secs(15);
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const STORE_TIMEOUT: Duration = Duration::from_secs(15);

/// Главные числа на дашборде. `None`: пока нечего показать.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Numbers {
    pub online: Option<f64>,
    pub accounts: Option<f64>,
    pub messages_per_minute: Option<f64>,
    pub latency_ms: Option<f64>,
    pub failed_percent: Option<f64>,
    pub uptime_ms: Option<u64>,
    pub last_backup_ms: Option<u64>,
}

/// Итог последней проверки.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Snapshot {
    /// Ноль: проверок еще не было.
    pub checked_ms: u64,
    pub services: Vec<(Service, State)>,
    pub problems: Vec<Problem>,
    pub numbers: Numbers,
    pub load: Load,
}

struct Memory {
    judge: Judge,
    tracker: IncidentTracker,
    machine: Machine,
}

pub struct Watcher {
    pub config: Config,
    /// Для хранилищ: там запрос может идти дольше, чем проверка.
    pub stores: Http,
    probes: Http,
    telegram: Option<Telegram>,
    memory: Mutex<Memory>,
    alerts: Mutex<Alerts>,
    pub history: Mutex<History>,
    latest: RwLock<Snapshot>,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Watcher {
    pub fn new(config: Config) -> Result<Arc<Self>, String> {
        let history = History::open(&config.db)?;
        let stores = Http::new(STORE_TIMEOUT);
        let telegram = config
            .telegram
            .as_ref()
            .map(|t| Telegram::new(stores.clone(), &t.api, &t.token, &t.chat));
        Ok(Arc::new(Self {
            probes: Http::new(PROBE_TIMEOUT),
            stores,
            telegram,
            memory: Mutex::new(Memory {
                judge: Judge::default(),
                tracker: IncidentTracker::resume(history.unfinished()),
                machine: Machine::new(&config.db),
            }),
            alerts: Mutex::default(),
            history: Mutex::new(history),
            latest: RwLock::default(),
            config,
        }))
    }

    #[must_use]
    pub fn latest(&self) -> Snapshot {
        let latest = self.latest.read().unwrap_or_else(PoisonError::into_inner);
        latest.clone()
    }

    fn probe(&self) -> Probe {
        let page = self.probes.text(&format!("{}/", self.config.messenger));
        let metrics = self
            .probes
            .text(&format!("{}/metrics", self.config.messenger_admin));
        Probe {
            is_page_open: page.is_ok(),
            metrics: metrics.ok().map(|text| Metrics::parse(&text)),
        }
    }

    /// Одна проверка целиком. Сеть ждет до пяти секунд, поэтому не вызывать из потоков `tokio`.
    pub fn check(&self, now_ms: u64) {
        let probe = self.probe();
        let mut memory = lock(&self.memory);
        memory.judge.add(&probe);
        let load = memory.machine.measure();
        let services = Service::ALL.map(|service| (service, memory.judge.state(service)));
        let problems = problems::find(&Facts {
            now_ms,
            judge: &memory.judge,
            metrics: probe.metrics.as_ref(),
            load,
        });
        let numbers = numbers(now_ms, &memory.judge, probe.metrics.as_ref());
        let change = memory.tracker.absorb(now_ms, &services);
        drop(memory);

        let mut history = lock(&self.history);
        let saved = history.note(now_ms, &services).and_then(|()| {
            change.map_or(Ok(()), |change| history.save_incident(change.incident()))
        });
        drop(history);
        if let Err(e) = saved {
            tracing::error!(error = %e, "история не сохранена");
        }
        let snapshot = Snapshot {
            checked_ms: now_ms,
            services: services.to_vec(),
            problems,
            numbers,
            load,
        };
        *self.latest.write().unwrap_or_else(PoisonError::into_inner) = snapshot;
    }

    /// Пишет в Telegram о том, что изменилось. Без настроек не делает ничего.
    pub fn alert(&self, now_ms: u64) {
        let Some(telegram) = &self.telegram else {
            return;
        };
        let send = |text: &str| telegram.send(text);
        let mut alerts = lock(&self.alerts);
        let mut told = alerts.update(now_ms, &self.latest().problems, send);
        if let Some(loki) = &self.config.loki {
            let filter = Filter {
                from_ms: now_ms.saturating_sub(DAY_MS),
                to_ms: now_ms,
                level: Level::Errors,
                ..Filter::default()
            };
            // Молчание журнала видно на дашборде, повторять это в Telegram незачем
            if let Ok(lines) = journal::read(&self.stores, loki, &filter) {
                told = told.and(alerts.update_errors(&journal::repeated(now_ms, &lines), send));
            }
        }
        if let Err(e) = told {
            tracing::warn!(error = %e, "Telegram не принял сообщение, повторю");
        }
    }

    /// Проверяет, пока программа работает.
    pub async fn run(self: Arc<Self>) {
        let mut tick = tokio::time::interval(CHECK_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut alerted_ms = 0;
        loop {
            tick.tick().await;
            let now_ms = crate::now_ms();
            let is_time_to_alert = now_ms.saturating_sub(alerted_ms) >= MINUTE_MS / 2;
            let watcher = Arc::clone(&self);
            let done = tokio::task::spawn_blocking(move || {
                watcher.check(now_ms);
                if is_time_to_alert {
                    watcher.alert(now_ms);
                }
            });
            if done.await.is_err() {
                tracing::error!("проверка прервана");
            }
            if is_time_to_alert {
                alerted_ms = now_ms;
            }
        }
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn numbers(now_ms: u64, judge: &Judge, metrics: Option<&Metrics>) -> Numbers {
    let Some(metrics) = metrics else {
        return Numbers::default();
    };
    let all = judge.recent(|_| true);
    let sent = judge.recent(|op| op == "message_send");
    let minutes = judge.steps() as f64 * CHECK_EVERY.as_secs_f64() / 60.0;
    let moment = |name: &str| {
        let ms = metrics.value(name)? as u64 * 1_000;
        (ms > 0).then_some(ms)
    };
    Numbers {
        online: metrics.value("cryptox_open_sockets"),
        accounts: metrics.value("cryptox_accounts"),
        messages_per_minute: (minutes > 0.0).then_some(sent.done as f64 / minutes),
        latency_ms: judge.latency_ms(),
        failed_percent: (all.attempts() > 0)
            .then(|| 100.0 * all.failed as f64 / all.attempts() as f64),
        uptime_ms: moment("cryptox_start_time_seconds").map(|start| now_ms.saturating_sub(start)),
        last_backup_ms: moment("cryptox_last_backup_timestamp_seconds"),
    }
}
