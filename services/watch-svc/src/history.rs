//! Память на 90 дней: сколько минут каждый сервис работал и какие были сбои.

use crate::{
    DAY_MS, MINUTE_MS,
    incidents::Incident,
    services::{Service, State},
};
use redb::{Database, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

pub const DAYS_KEPT: u64 = 90;

/// День и сервис в один JSON на строку: таблица мала, а читать ее глазами удобно.
const DAYS: TableDefinition<'_, (u64, &str), &str> = TableDefinition::new("days");
const INCIDENTS: TableDefinition<'_, u64, &str> = TableDefinition::new("incidents");

/// Минуты одного дня.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Day {
    pub works: u32,
    pub degraded: u32,
    pub down: u32,
}

impl Day {
    #[must_use]
    pub const fn measured(&self) -> u32 {
        self.works + self.degraded + self.down
    }
}

/// Доля рабочего времени в процентах, как ее считает Statuspage: перебои весят 30% простоя.
/// Дни без наблюдения не считаются ни рабочими, ни сломанными.
#[must_use]
pub fn uptime(days: impl IntoIterator<Item = Day>) -> Option<f64> {
    let (mut measured, mut lost) = (0.0, 0.0);
    for day in days {
        measured += f64::from(day.measured());
        lost += f64::from(day.down) + 0.3 * f64::from(day.degraded);
    }
    (measured > 0.0).then_some(100.0 * (1.0 - lost / measured))
}

pub struct History {
    db: Database,
    days: BTreeMap<(u64, Service), Day>,
    incidents: BTreeMap<u64, Incident>,
    /// Минута, которая еще идет, и худшее, что в ней было.
    minute: Option<(u64, BTreeMap<Service, State>)>,
}

fn failed(e: impl std::fmt::Display) -> String {
    format!("история наблюдений: {e}")
}

fn key_of(service: Service) -> &'static str {
    match service {
        Service::App => "app",
        Service::Messages => "messages",
        Service::SignIn => "sign_in",
        Service::Files => "files",
    }
}

impl History {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(failed)?;
        }
        let db = Database::create(path).map_err(failed)?;
        let txn = db.begin_write().map_err(failed)?;
        let (mut days, mut incidents) = (BTreeMap::new(), BTreeMap::new());
        {
            let table = txn.open_table(DAYS).map_err(failed)?;
            for row in table.iter().map_err(failed)? {
                let (key, value) = row.map_err(failed)?;
                let (day, name) = key.value();
                let Some(service) = Service::ALL.into_iter().find(|s| key_of(*s) == name) else {
                    continue;
                };
                let minutes = serde_json::from_str(value.value()).map_err(failed)?;
                days.insert((day, service), minutes);
            }
            let table = txn.open_table(INCIDENTS).map_err(failed)?;
            for row in table.iter().map_err(failed)? {
                let (key, value) = row.map_err(failed)?;
                let incident = serde_json::from_str(value.value()).map_err(failed)?;
                incidents.insert(key.value(), incident);
            }
        }
        txn.commit().map_err(failed)?;
        Ok(Self {
            db,
            days,
            incidents,
            minute: None,
        })
    }

    /// Сбой, который шел, когда наблюдение остановили.
    #[must_use]
    pub fn unfinished(&self) -> Option<Incident> {
        let last = self.incidents.values().next_back()?;
        last.ended_ms.is_none().then(|| last.clone())
    }

    /// Запоминает состояние. На диск уходит раз в минуту, когда она закончилась.
    pub fn note(&mut self, now_ms: u64, states: &[(Service, State)]) -> Result<(), String> {
        let minute = now_ms / MINUTE_MS;
        let is_over = self.minute.as_ref().is_some_and(|(at, _)| *at != minute);
        let finished = if is_over { self.minute.take() } else { None };
        let (_, worst) = self.minute.get_or_insert_with(|| (minute, BTreeMap::new()));
        for (service, state) in states {
            let seen = worst.entry(*service).or_default();
            *seen = (*seen).max(*state);
        }
        finished.map_or(Ok(()), |(at, worst)| self.save_minute(at, &worst))
    }

    fn save_minute(&mut self, minute: u64, worst: &BTreeMap<Service, State>) -> Result<(), String> {
        let day = minute * MINUTE_MS / DAY_MS;
        for (service, state) in worst {
            let minutes = self.days.entry((day, *service)).or_default();
            match state {
                State::Works => minutes.works += 1,
                State::Degraded => minutes.degraded += 1,
                State::Down => minutes.down += 1,
            }
        }
        let oldest = (day + 1).saturating_sub(DAYS_KEPT);
        self.days.retain(|(at, _), _| *at >= oldest);
        self.incidents
            .retain(|_, incident| incident.ended_ms.is_none_or(|end| end / DAY_MS >= oldest));

        let txn = self.db.begin_write().map_err(failed)?;
        {
            let mut table = txn.open_table(DAYS).map_err(failed)?;
            for service in worst.keys() {
                let text = serde_json::to_string(&self.days[&(day, *service)]).map_err(failed)?;
                table
                    .insert((day, key_of(*service)), text.as_str())
                    .map_err(failed)?;
            }
            table.retain(|(at, _), _| at >= oldest).map_err(failed)?;
            let mut table = txn.open_table(INCIDENTS).map_err(failed)?;
            table
                .retain(|started, _| self.incidents.contains_key(&started))
                .map_err(failed)?;
        }
        txn.commit().map_err(failed)
    }

    pub fn save_incident(&mut self, incident: &Incident) -> Result<(), String> {
        let text = serde_json::to_string(incident).map_err(failed)?;
        self.incidents.insert(incident.started_ms, incident.clone());
        let txn = self.db.begin_write().map_err(failed)?;
        {
            let mut table = txn.open_table(INCIDENTS).map_err(failed)?;
            table
                .insert(incident.started_ms, text.as_str())
                .map_err(failed)?;
        }
        txn.commit().map_err(failed)
    }

    /// Последние 90 дней от старых к новым. День без наблюдения пустой.
    #[must_use]
    pub fn days(&self, now_ms: u64, service: Service) -> Vec<(u64, Day)> {
        let today = now_ms / DAY_MS;
        ((today + 1).saturating_sub(DAYS_KEPT)..=today)
            .map(|day| {
                let minutes = self.days.get(&(day, service)).copied();
                (day * DAY_MS, minutes.unwrap_or_default())
            })
            .collect()
    }

    /// От новых к старым.
    pub fn incidents(&self) -> impl Iterator<Item = &Incident> {
        self.incidents.values().rev()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const DAY: u64 = 20_000;
    const NOON: u64 = DAY * DAY_MS + DAY_MS / 2;

    fn incident(started_ms: u64, ended_ms: Option<u64>) -> Incident {
        Incident {
            started_ms,
            ended_ms,
            worst: State::Down,
            services: vec![Service::Files],
            updates: Vec::new(),
        }
    }

    #[test]
    fn a_minute_counts_by_its_worst_moment_and_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("watch/history.redb");
        let mut history = History::open(&path).unwrap();
        let files = |state| [(Service::Files, state)];
        history.note(NOON, &files(State::Works)).unwrap();
        history.note(NOON + 1, &files(State::Down)).unwrap();
        history.note(NOON + 2, &files(State::Works)).unwrap();
        history
            .note(NOON + MINUTE_MS, &files(State::Degraded))
            .unwrap();
        history
            .note(NOON + 2 * MINUTE_MS, &files(State::Works))
            .unwrap();
        history
            .note(NOON + 3 * MINUTE_MS, &files(State::Works))
            .unwrap();
        drop(history);

        let history = History::open(&path).unwrap();
        let days = history.days(NOON, Service::Files);
        assert_eq!(days.len(), 90);
        let expected = Day {
            works: 1,
            degraded: 1,
            down: 1,
        };
        assert_eq!(days[89], (DAY * DAY_MS, expected));
        assert_eq!(days[88].1.measured(), 0);
        assert_eq!(history.days(NOON, Service::App)[89].1, Day::default());
    }

    #[test]
    fn old_days_and_finished_incidents_leave_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.redb");
        let mut history = History::open(&path).unwrap();
        let works = [(Service::App, State::Works)];
        let minutes = |history: &mut History, at: u64| {
            history.note(at, &works).unwrap();
            history.note(at + MINUTE_MS, &works).unwrap();
        };
        minutes(&mut history, NOON);
        history
            .save_incident(&incident(NOON, Some(NOON + 5)))
            .unwrap();
        minutes(&mut history, NOON + 89 * DAY_MS);
        assert_eq!(history.incidents().count(), 1, "еще виден");
        minutes(&mut history, NOON + 90 * DAY_MS);
        assert_eq!(history.incidents().count(), 0);
        history.save_incident(&incident(NOON + 9, None)).unwrap();
        minutes(&mut history, NOON + 300 * DAY_MS);
        drop(history);

        let history = History::open(&path).unwrap();
        assert_eq!(history.unfinished(), Some(incident(NOON + 9, None)));
        assert_eq!(history.incidents().count(), 1);
        assert!(history.days.keys().all(|(day, _)| *day == DAY + 300));
    }

    #[test]
    fn uptime_ignores_time_nobody_watched() {
        assert_eq!(uptime([Day::default()]), None);
        let day = Day {
            works: 80,
            degraded: 10,
            down: 10,
        };
        let percent = uptime([day, Day::default()]).unwrap();
        assert!((percent - 87.0).abs() < 1e-9, "{percent}");
    }
}
