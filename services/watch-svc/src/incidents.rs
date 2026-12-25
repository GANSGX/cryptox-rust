//! Сбои: когда начался, что затронул и когда закончился. Составляются сами, без человека.

use crate::{
    MINUTE_MS,
    services::{Service, State},
};
use serde::{Deserialize, Serialize};

/// Сервис считается починенным, когда продержался столько без сбоев.
const CALM_BEFORE_END_MS: u64 = 5 * MINUTE_MS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Noticed,
    /// Затронуто больше или стало хуже.
    Spread,
    Recovered,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    pub at_ms: u64,
    pub step: Step,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Incident {
    pub started_ms: u64,
    pub ended_ms: Option<u64>,
    pub worst: State,
    pub services: Vec<Service>,
    pub updates: Vec<Update>,
}

/// Что изменилось после очередной проверки.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Opened(Incident),
    Spread(Incident),
    Closed(Incident),
}

impl Change {
    #[must_use]
    pub const fn incident(&self) -> &Incident {
        match self {
            Self::Opened(incident) | Self::Spread(incident) | Self::Closed(incident) => incident,
        }
    }
}

fn describe(services: &[Service], worst: State) -> String {
    if services.contains(&Service::App) {
        return "Приложение не открывается. Уже отправленные сообщения сохранены.".to_string();
    }
    let what = |service: &Service| match (service, worst) {
        (Service::Messages, State::Down) => "сообщения не отправляются",
        (Service::Messages, _) => "сообщения отправляются с задержкой или не с первого раза",
        (Service::SignIn, State::Down) => "не получается войти или зарегистрироваться",
        (Service::SignIn, _) => "вход и регистрация срабатывают не с первого раза",
        (Service::Files, State::Down) => "фото, видео и файлы не загружаются",
        (Service::Files, _) => "фото, видео и файлы загружаются медленно или не с первого раза",
        (Service::App, _) => "приложение не открывается",
    };
    let text = services.iter().map(what).collect::<Vec<_>>().join(", ");
    let mut letters = text.chars();
    let first = letters.next().map(char::to_uppercase);
    first
        .into_iter()
        .flatten()
        .chain(letters)
        .collect::<String>()
        + "."
}

/// Следит за одним текущим сбоем: сервисы, упавшие вместе, для людей одно событие.
#[derive(Default)]
pub struct IncidentTracker {
    current: Option<Incident>,
    calm_since_ms: Option<u64>,
}

impl IncidentTracker {
    /// Продолжает сбой, который шел до перезапуска наблюдения.
    #[must_use]
    pub const fn resume(current: Option<Incident>) -> Self {
        Self {
            current,
            calm_since_ms: None,
        }
    }

    pub fn absorb(&mut self, now_ms: u64, states: &[(Service, State)]) -> Option<Change> {
        let affected: Vec<_> = states
            .iter()
            .filter(|(_, state)| *state != State::Works)
            .collect();
        let Some(worst) = affected.iter().map(|(_, state)| *state).max() else {
            return self.stay_calm(now_ms);
        };
        self.calm_since_ms = None;
        let Some(current) = &mut self.current else {
            let services: Vec<_> = affected.iter().map(|(service, _)| *service).collect();
            let incident = Incident {
                started_ms: now_ms,
                ended_ms: None,
                worst,
                updates: vec![Update {
                    at_ms: now_ms,
                    step: Step::Noticed,
                    text: describe(&services, worst),
                }],
                services,
            };
            self.current = Some(incident.clone());
            return Some(Change::Opened(incident));
        };
        let known = current.services.len();
        for (service, _) in affected {
            if !current.services.contains(service) {
                current.services.push(*service);
            }
        }
        if current.services.len() == known && worst <= current.worst {
            return None;
        }
        current.services.sort_unstable();
        current.worst = current.worst.max(worst);
        current.updates.push(Update {
            at_ms: now_ms,
            step: Step::Spread,
            text: describe(&current.services, current.worst),
        });
        Some(Change::Spread(current.clone()))
    }

    fn stay_calm(&mut self, now_ms: u64) -> Option<Change> {
        self.current.as_ref()?;
        let since = *self.calm_since_ms.get_or_insert(now_ms);
        if now_ms.saturating_sub(since) < CALM_BEFORE_END_MS {
            return None;
        }
        self.calm_since_ms = None;
        let mut ended = self.current.take()?;
        // Кончился он тогда, когда стало спокойно, а не когда мы в этом убедились
        ended.ended_ms = Some(since);
        ended.updates.push(Update {
            at_ms: since,
            step: Step::Recovered,
            text: "Всё снова работает.".to_string(),
        });
        Some(Change::Closed(ended))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const START: u64 = 1_000_000;

    fn with(broken: &[(Service, State)]) -> Vec<(Service, State)> {
        Service::ALL
            .map(|service| {
                let found = broken.iter().find(|(name, _)| *name == service);
                (service, found.map_or(State::Works, |(_, state)| *state))
            })
            .to_vec()
    }

    #[test]
    fn one_outage_is_one_event_from_start_to_end() {
        let mut tracker = IncidentTracker::default();
        assert_eq!(tracker.absorb(START, &with(&[])), None);

        let slow = with(&[(Service::Messages, State::Degraded)]);
        let opened = tracker.absorb(START, &slow).unwrap();
        assert!(matches!(opened, Change::Opened(_)));
        assert_eq!(tracker.absorb(START + 1, &slow), None, "то же самое молча");

        let both = with(&[
            (Service::Messages, State::Degraded),
            (Service::Files, State::Down),
        ]);
        let Change::Spread(spread) = tracker.absorb(START + 2, &both).unwrap() else {
            panic!("сбой должен разрастись");
        };
        assert_eq!(spread.services, [Service::Messages, Service::Files]);
        assert_eq!((spread.started_ms, spread.worst), (START, State::Down));

        // Короткое затишье не конец
        assert_eq!(tracker.absorb(START + 10, &with(&[])), None);
        assert_eq!(tracker.absorb(START + 20, &slow), None);
        let calm = START + 30;
        assert_eq!(tracker.absorb(calm, &with(&[])), None);
        assert_eq!(
            tracker.absorb(calm + CALM_BEFORE_END_MS - 1, &with(&[])),
            None
        );
        let ended = tracker.absorb(calm + CALM_BEFORE_END_MS, &with(&[]));
        let Some(Change::Closed(ended)) = ended else {
            panic!("сбой должен закончиться");
        };
        assert_eq!(ended.ended_ms, Some(calm));
        assert_eq!(ended.updates.len(), 3);
        assert_eq!(tracker.absorb(calm * 2, &with(&[])), None);
    }

    #[test]
    fn a_restart_of_the_watcher_does_not_split_the_outage() {
        let down = with(&[(Service::SignIn, State::Down)]);
        let opened = IncidentTracker::default().absorb(START, &down).unwrap();
        let mut resumed = IncidentTracker::resume(Some(opened.incident().clone()));
        assert_eq!(resumed.absorb(START + 5, &down), None);
    }

    #[test]
    fn people_read_what_does_not_work_for_them() {
        let text = describe(&[Service::Messages, Service::Files], State::Down);
        assert_eq!(
            text,
            "Сообщения не отправляются, фото, видео и файлы не загружаются."
        );
        for service in Service::ALL {
            for state in [State::Degraded, State::Down] {
                let text = describe(&[service], state);
                assert!(text.ends_with('.') && !text.contains("svc"), "{text}");
            }
        }
        assert!(describe(&Service::ALL, State::Down).starts_with("Приложение не открывается"));
    }
}
