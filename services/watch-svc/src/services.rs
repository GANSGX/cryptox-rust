//! То, чем пользуется человек, и как понять, что это работает.

use crate::samples::{Counts, Metrics};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Service {
    App,
    Messages,
    SignIn,
    Files,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Works,
    /// Работает, но медленно или через раз.
    Degraded,
    Down,
}

impl Service {
    pub const ALL: [Self; 4] = [Self::App, Self::Messages, Self::SignIn, Self::Files];

    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::App => "Приложение",
            Self::Messages => "Сообщения",
            Self::SignIn => "Вход и регистрация",
            Self::Files => "Фото, видео и файлы",
        }
    }

    /// К какой части относится операция сервера.
    #[must_use]
    pub fn of(op: &str) -> Self {
        let is_one_of = |starts: &[&str]| starts.iter().any(|start| op.starts_with(start));
        if is_one_of(&["login_", "register_", "reset_", "check_username"]) {
            Self::SignIn
        } else if op.starts_with("media_") {
            Self::Files
        } else {
            Self::Messages
        }
    }
}

/// Что показала одна проверка.
#[derive(Clone, Debug, Default)]
pub struct Probe {
    pub is_page_open: bool,
    /// `None`, если внутренний адрес не ответил: тогда судим только по странице.
    pub metrics: Option<Metrics>,
}

/// Одна неудачная проверка может быть случайностью, три подряд уже нет.
const MISSES_BEFORE_DOWN: usize = 3;
/// Меньше сбоев ничего не говорят о сервисе в целом.
const MIN_FAILURES: u64 = 3;
const MIN_SLOW: u64 = 20;

/// Судит по последним минутам.
#[derive(Default)]
pub struct Judge {
    misses: usize,
    recent: VecDeque<Metrics>,
}

impl Judge {
    /// Сколько проверок помнит: пять минут при проверке каждые 15 секунд.
    pub const WINDOW: usize = 20;

    pub fn add(&mut self, probe: &Probe) {
        self.misses = if probe.is_page_open {
            0
        } else {
            self.misses + 1
        };
        if let Some(metrics) = &probe.metrics {
            self.recent.push_back(metrics.clone());
            if self.recent.len() > Self::WINDOW + 1 {
                self.recent.pop_front();
            }
        }
    }

    #[must_use]
    pub const fn is_unreachable(&self) -> bool {
        self.misses >= MISSES_BEFORE_DOWN
    }

    /// Прирост операций за окно. Складывается по шагам, чтобы перезапуск не потерял счет.
    #[must_use]
    pub fn recent(&self, wanted: impl Fn(&str) -> bool) -> Counts {
        let mut total = Counts::default();
        for (before, now) in self.recent.iter().zip(self.recent.iter().skip(1)) {
            for (op, counts) in &now.operations {
                if wanted(op) {
                    let was = before.operations.get(op).copied().unwrap_or_default();
                    total = total.plus(&counts.since(&was));
                }
            }
        }
        total
    }

    /// Сколько проверок с измерениями в памяти, не считая первой: она лишь точка отсчета.
    #[must_use]
    pub fn steps(&self) -> usize {
        self.recent.len().saturating_sub(1)
    }

    #[must_use]
    pub fn latency_ms(&self) -> Option<f64> {
        self.recent.back()?.latency_ms(self.recent.front()?)
    }

    #[must_use]
    pub fn state(&self, service: Service) -> State {
        if self.is_unreachable() {
            return State::Down;
        }
        if service == Service::App {
            return State::Works;
        }
        let counts = self.recent(|op| Service::of(op) == service);
        let (failed, all) = (counts.failed, counts.attempts());
        let is_often = failed >= MIN_FAILURES && failed * 20 >= all;
        let is_mostly = failed >= MIN_FAILURES && failed * 2 >= all;
        let is_slow = counts.slow() >= MIN_SLOW && counts.slow() * 5 >= all;
        match (is_mostly, is_often || is_slow) {
            (true, _) => State::Down,
            (false, true) => State::Degraded,
            (false, false) => State::Works,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(op: &str, done: u64, failed: u64, quick: u64) -> Probe {
        let counts = Counts {
            done,
            failed,
            quick,
            ..Counts::default()
        };
        let mut metrics = Metrics::default();
        metrics.operations.insert(op.to_string(), counts);
        Probe {
            is_page_open: true,
            metrics: Some(metrics),
        }
    }

    fn judged(op: &str, done: u64, failed: u64, quick: u64) -> Judge {
        let mut judge = Judge::default();
        judge.add(&probe(op, 0, 0, 0));
        judge.add(&probe(op, done, failed, quick));
        judge
    }

    #[test]
    fn failures_touch_only_their_own_service() {
        let judge = judged("media_upload", 1, 3, 4);
        assert_eq!(judge.state(Service::Files), State::Down);
        assert_eq!(judge.state(Service::Messages), State::Works);
        assert_eq!(judge.state(Service::App), State::Works);
        assert_eq!(Service::of("reset_start"), Service::SignIn);
        assert_eq!(Service::of("history_fetch"), Service::Messages);
    }

    #[test]
    fn rare_failures_and_a_few_slow_answers_are_not_an_outage() {
        let state = |done, failed, quick| {
            judged("message_send", done, failed, quick).state(Service::Messages)
        };
        assert_eq!(state(0, 2, 2), State::Works, "двух сбоев мало");
        assert_eq!(state(97, 3, 100), State::Works, "три из ста");
        assert_eq!(state(57, 3, 60), State::Degraded, "каждый двадцатый");
        assert_eq!(state(3, 3, 6), State::Down, "каждый второй");
        assert_eq!(state(100, 0, 81), State::Works);
        assert_eq!(state(100, 0, 80), State::Degraded, "каждый пятый медленный");
    }

    #[test]
    fn one_missed_check_is_not_an_outage_but_three_are() {
        let mut judge = Judge::default();
        let missed = Probe::default();
        judge.add(&missed);
        judge.add(&missed);
        assert_eq!(judge.state(Service::App), State::Works);
        judge.add(&missed);
        for service in Service::ALL {
            assert_eq!(judge.state(service), State::Down);
        }
        judge.add(&probe("message_send", 1, 0, 1));
        assert_eq!(judge.state(Service::App), State::Works);
    }

    #[test]
    fn old_failures_are_forgotten() {
        let mut judge = judged("message_send", 0, 10, 10);
        assert_eq!(judge.state(Service::Messages), State::Down);
        for _ in 0..Judge::WINDOW {
            judge.add(&probe("message_send", 0, 10, 10));
        }
        assert_eq!(judge.state(Service::Messages), State::Works);
    }
}
