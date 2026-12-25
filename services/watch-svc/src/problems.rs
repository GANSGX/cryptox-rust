//! Что не так прямо сейчас, простыми словами: что это, почему случилось и что делать.

use crate::{
    HOUR_MS,
    advice::{Advice, advice},
    machine::Load,
    samples::Metrics,
    services::{Judge, Service, State},
};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Warning,
    Critical,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// Не меняется, пока проблема та же: по нему не повторяются оповещения.
    pub id: String,
    pub severity: Severity,
    pub title: String,
    pub service: Option<Service>,
    #[serde(flatten)]
    pub advice: Advice,
}

const GIB: u64 = 1024 * 1024 * 1024;
/// Процент сам по себе обманывает: 10% большого диска это еще сотни гигабайт.
const DISK_WARNING: (f64, u64) = (85.0, 20 * GIB);
const DISK_CRITICAL: (f64, u64) = (95.0, 5 * GIB);
const LOAD_WARNING: f64 = 92.0;
/// Копии снимаются раз в сутки по умолчанию, поэтому двое суток значит, что одна пропущена.
const BACKUP_IS_OLD_MS: u64 = 48 * HOUR_MS;

/// Все, что известно к этой минуте.
pub struct Facts<'a> {
    pub now_ms: u64,
    pub judge: &'a Judge,
    pub metrics: Option<&'a Metrics>,
    pub load: Load,
}

/// Сначала самое важное.
#[must_use]
pub fn find(facts: &Facts<'_>) -> Vec<Problem> {
    let mut found = Vec::new();
    let mut add = |id: &str, severity, title: String, service, advice| {
        found.push(Problem {
            id: id.to_string(),
            severity,
            title,
            service,
            advice,
        });
    };
    if facts.judge.is_unreachable() {
        add(
            "unreachable",
            Severity::Critical,
            "Мессенджер не отвечает".to_string(),
            Some(Service::App),
            advice(
                "Никто не может открыть приложение. Сохранённая переписка на месте.",
                "Процесс сервера остановился, завис или закрыт сетью.",
                "Запустите сервер и посмотрите последние строки журнала перед остановкой.",
            ),
        );
    } else {
        for service in Service::ALL {
            let severity = match facts.judge.state(service) {
                State::Works => continue,
                State::Degraded => Severity::Warning,
                State::Down => Severity::Critical,
            };
            let counts = facts.judge.recent(|op| Service::of(op) == service);
            let title = if counts.failed > 0 {
                let (failed, all) = (counts.failed, counts.attempts());
                format!("{}: сбоев {failed} из {all} за 5 минут", service.title())
            } else {
                format!("{}: ответы дольше секунды", service.title())
            };
            add(
                &format!("service:{service:?}"),
                severity,
                title,
                Some(service),
                advice(
                    "Часть людей видит ошибку или долго ждёт.",
                    "Чаще всего виноват диск: место, скорость или права.",
                    "Откройте ошибки ниже: у каждой указана причина и место в коде.",
                ),
            );
        }
    }
    match facts.metrics {
        None if !facts.judge.is_unreachable() => add(
            "no-metrics",
            Severity::Warning,
            "Нет внутренних измерений".to_string(),
            None,
            advice(
                "Приложение открывается, но сбои внутри него сейчас не видны.",
                "Не задан внутренний адрес сервера или до него нет доступа.",
                "Проверьте CRYPTOX_ADMIN_BIND у сервера и CRYPTOX_WATCH_ADMIN_URL у наблюдения.",
            ),
        ),
        None => {}
        Some(metrics) => {
            for name in metrics.open_circuits() {
                add(
                    &format!("circuit:{name}"),
                    Severity::Warning,
                    format!("Предохранитель отключил {name}"),
                    None,
                    advice(
                        "Сервер временно не обращается к сломанной части, чтобы не упасть целиком.",
                        "Эта часть несколько раз подряд ответила ошибкой.",
                        "Через полминуты сервер попробует снова сам. Если не помогло, смотрите журнал.",
                    ),
                );
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let backup_ms = metrics
                .value("cryptox_last_backup_timestamp_seconds")
                .map_or(0, |seconds| seconds as u64 * 1_000);
            if facts.now_ms.saturating_sub(backup_ms) > BACKUP_IS_OLD_MS {
                let title = if backup_ms == 0 {
                    "Резервных копий нет"
                } else {
                    "Резервная копия старше двух суток"
                };
                add(
                    "backup",
                    Severity::Warning,
                    title.to_string(),
                    None,
                    advice(
                        "Людям не мешает. Но если диск сломается, свежая переписка пропадёт.",
                        "Папка для копий не задана или в неё не получается писать.",
                        "Задайте CRYPTOX_BACKUP_DIR на другом диске и проверьте журнал.",
                    ),
                );
            }
        }
    }
    let load = facts.load;
    let is_tight =
        |(percent, free): (f64, u64)| load.disk_percent >= percent && load.disk_free_bytes < free;
    if is_tight(DISK_WARNING) {
        let severity = if is_tight(DISK_CRITICAL) {
            Severity::Critical
        } else {
            Severity::Warning
        };
        add(
            "disk",
            severity,
            format!(
                "Диск занят на {:.0}%, свободно {} ГБ",
                load.disk_percent,
                load.disk_free_bytes / GIB
            ),
            None,
            advice(
                "Когда место кончится, сервер перестанет принимать сообщения и файлы.",
                "Выросли база, файлы или копии.",
                "Освободите место или перенесите базу на диск побольше.",
            ),
        );
    }
    for (id, name, value) in [
        ("cpu", "Процессор", load.steady.cpu_percent),
        ("memory", "Память", load.steady.memory_percent),
    ] {
        if value >= LOAD_WARNING {
            add(
                id,
                Severity::Warning,
                format!("{name}: больше {value:.0}% уже пять минут"),
                None,
                advice(
                    "Ответы могут замедлиться.",
                    "Много людей одновременно или на компьютере работает что-то ещё.",
                    "Если держится дольше получаса, закройте лишнее или возьмите сервер мощнее.",
                ),
            );
        }
    }
    found.sort_by_key(|problem| std::cmp::Reverse(problem.severity));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{machine::Steady, services::Probe};

    const NOW: u64 = 1_000 * HOUR_MS;

    fn ids(judge: &Judge, metrics: Option<&Metrics>, load: Load) -> Vec<String> {
        let facts = Facts {
            now_ms: NOW,
            judge,
            metrics,
            load,
        };
        find(&facts).into_iter().map(|p| p.id).collect()
    }

    fn backed_up(hours_ago: u64) -> Metrics {
        let seconds = (NOW - hours_ago * HOUR_MS) / 1_000;
        Metrics::parse(&format!(
            "cryptox_last_backup_timestamp_seconds {seconds}\n"
        ))
    }

    #[test]
    fn a_healthy_server_has_no_problems() {
        let judge = Judge::default();
        assert!(ids(&judge, Some(&backed_up(47)), Load::default()).is_empty());
        assert_eq!(
            ids(&judge, Some(&backed_up(49)), Load::default()),
            ["backup"]
        );
        assert_eq!(
            ids(&judge, Some(&Metrics::default()), Load::default()),
            ["backup"]
        );
        assert_eq!(ids(&judge, None, Load::default()), ["no-metrics"]);
    }

    #[test]
    fn a_dead_messenger_is_one_problem_and_comes_first() {
        let mut judge = Judge::default();
        for _ in 0..3 {
            judge.add(&Probe::default());
        }
        let load = Load {
            disk_percent: 90.0,
            disk_free_bytes: GIB,
            steady: Steady {
                cpu_percent: 99.0,
                memory_percent: 99.0,
            },
            ..Load::default()
        };
        assert_eq!(
            ids(&judge, None, load),
            ["unreachable", "disk", "cpu", "memory"]
        );
    }

    #[test]
    fn a_big_disk_is_not_full_while_there_is_room() {
        let judge = Judge::default();
        let metrics = backed_up(1);
        let severity = |disk_percent, free_gib| {
            let facts = Facts {
                now_ms: NOW,
                judge: &judge,
                metrics: Some(&metrics),
                load: Load {
                    disk_percent,
                    disk_free_bytes: free_gib * GIB,
                    ..Load::default()
                },
            };
            find(&facts).first().map(|p| p.severity)
        };
        assert_eq!(severity(96.0, 60), None);
        assert_eq!(severity(90.0, 19), Some(Severity::Warning));
        assert_eq!(severity(96.0, 5), Some(Severity::Warning));
        assert_eq!(severity(96.0, 4), Some(Severity::Critical));
        assert_eq!(severity(50.0, 1), None, "маленький, но свободный");
    }

    #[test]
    fn failures_name_the_service_and_their_number() {
        let text = |failed| {
            format!(
                "cryptox_operations_total{{op=\"media_upload\",outcome=\"failed\"}} {failed}\n\
                 cryptox_operation_duration_seconds_bucket{{op=\"media_upload\",le=\"1\"}} {failed}\n\
                 cryptox_circuit_breaker_state{{service=\"messaging_svc\"}} 2\n"
            )
        };
        let mut judge = Judge::default();
        for failed in [0, 4] {
            judge.add(&Probe {
                is_page_open: true,
                metrics: Some(Metrics::parse(&text(failed))),
            });
        }
        let mut metrics = Metrics::parse(&text(4));
        let facts = Facts {
            now_ms: 0,
            judge: &judge,
            metrics: Some(&metrics),
            load: Load::default(),
        };
        let found = find(&facts);
        assert_eq!(
            found[0].title,
            "Фото, видео и файлы: сбоев 4 из 4 за 5 минут"
        );
        assert_eq!(found[0].severity, Severity::Critical);
        assert_eq!(found[1].id, "circuit:messaging_svc");
        metrics = Metrics::default();
        assert_eq!(metrics.open_circuits().len(), 0);
    }
}
