//! Сообщения о сбоях в Telegram: одно, когда началось, и одно, когда закончилось.

use crate::{
    HOUR_MS,
    http::Http,
    journal::Repeated,
    problems::{Problem, Severity},
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// Если не чинят, напомнить.
const REMIND_AFTER_MS: u64 = 6 * HOUR_MS;

pub struct Telegram {
    http: Http,
    url: String,
    chat: String,
}

impl Telegram {
    #[must_use]
    pub fn new(http: Http, api: &str, token: &str, chat: &str) -> Self {
        Self {
            http,
            url: format!("{api}/bot{token}/sendMessage"),
            chat: chat.to_string(),
        }
    }

    pub fn send(&self, text: &str) -> Result<(), String> {
        self.http
            .post(&self.url, &json!({ "chat_id": self.chat, "text": text }))
    }
}

struct Told {
    title: String,
    severity: Severity,
    at_ms: u64,
}

/// Решает, о чем пора написать. О том же самом дважды не пишет.
#[derive(Default)]
pub struct Alerts {
    told: BTreeMap<String, Told>,
    /// Ошибки журнала, о которых уже написано.
    errors: BTreeSet<(String, String)>,
}

impl Alerts {
    /// Новые сообщения. Отправленным считается только то, что подтвердил `send`:
    /// иначе потерялся бы сбой, случившийся вместе с обрывом сети.
    pub fn update(
        &mut self,
        now_ms: u64,
        problems: &[Problem],
        send: impl Fn(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        let is_gone = |id: &String| !problems.iter().any(|problem| problem.id == *id);
        let gone: Vec<_> = self.told.keys().filter(|id| is_gone(id)).cloned().collect();
        for id in gone {
            if let Some(told) = self.told.get(&id) {
                send(&format!("✅ Прошло: {}", told.title))?;
                self.told.remove(&id);
            }
        }
        for problem in problems {
            let is_news = self.told.get(&problem.id).is_none_or(|told| {
                problem.severity > told.severity
                    || (problem.severity == Severity::Critical
                        && now_ms.saturating_sub(told.at_ms) >= REMIND_AFTER_MS)
            });
            if !is_news {
                continue;
            }
            let mark = match problem.severity {
                Severity::Critical => "🔴",
                Severity::Warning => "🟡",
            };
            let advice = &problem.advice;
            send(&format!(
                "{mark} {}\n\n{}\n\nПочему: {}\nЧто делать: {}",
                problem.title, advice.what, advice.why, advice.action
            ))?;
            let told = Told {
                title: problem.title.clone(),
                severity: problem.severity,
                at_ms: now_ms,
            };
            self.told.insert(problem.id.clone(), told);
        }
        Ok(())
    }

    /// Пишет об ошибках, которых раньше не было. Предупреждения видны на дашборде.
    pub fn update_errors(
        &mut self,
        errors: &[Repeated],
        send: impl Fn(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        for error in errors.iter().filter(|e| e.is_new && e.level == "error") {
            let key = (error.place.clone(), error.text.clone());
            if self.errors.contains(&key) {
                continue;
            }
            let advice = &error.advice;
            send(&format!(
                "🟡 Новая ошибка: {}\n{}\n\n{}\n\nПочему: {}\nЧто делать: {}",
                error.text, error.place, advice.what, advice.why, advice.action
            ))?;
            self.errors.insert(key);
        }
        // Ушедшая из журнала за сутки ошибка снова станет новой
        self.errors
            .retain(|(place, text)| errors.iter().any(|e| e.place == *place && e.text == *text));
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::advice::Advice;
    use std::cell::RefCell;

    fn problem(severity: Severity) -> Problem {
        Problem {
            id: "disk".to_string(),
            severity,
            title: "Диск занят".to_string(),
            service: None,
            advice: Advice::for_journal(""),
        }
    }

    #[test]
    fn each_problem_is_told_once_until_it_grows_or_ends() {
        let sent = RefCell::new(Vec::new());
        let send = |text: &str| {
            sent.borrow_mut().push(text.to_string());
            Ok(())
        };
        let mut alerts = Alerts::default();
        let mut tell = |now, problems: &[Problem]| {
            alerts.update(now, problems, send).unwrap();
            sent.borrow_mut().drain(..).collect::<Vec<_>>()
        };
        let (warning, critical) = (problem(Severity::Warning), problem(Severity::Critical));
        assert!(tell(0, std::slice::from_ref(&warning))[0].starts_with("🟡 Диск занят"));
        assert!(tell(REMIND_AFTER_MS * 2, std::slice::from_ref(&warning)).is_empty());
        let start = REMIND_AFTER_MS * 2;
        assert!(tell(start, std::slice::from_ref(&critical))[0].contains("Что делать"));
        assert!(tell(start + 1, std::slice::from_ref(&critical)).is_empty());
        let reminder = tell(start + REMIND_AFTER_MS, std::slice::from_ref(&critical));
        assert_eq!(reminder.len(), 1, "напоминание");
        assert_eq!(tell(start * 2, &[]), ["✅ Прошло: Диск занят"]);
        assert!(tell(start * 2, &[]).is_empty());
    }

    #[test]
    fn a_new_error_is_told_once() {
        let error = |level: &str, is_new| Repeated {
            text: "ошибка записи на диск".to_string(),
            place: "src/a.rs:1".to_string(),
            details: String::new(),
            level: level.to_string(),
            count: 1,
            first_ms: 0,
            last_ms: 0,
            trace_id: String::new(),
            is_new,
            advice: Advice::for_journal("ошибка записи на диск"),
        };
        let sent = RefCell::new(Vec::new());
        let send = |text: &str| {
            sent.borrow_mut().push(text.to_string());
            Ok(())
        };
        let mut alerts = Alerts::default();
        for errors in [
            vec![error("warn", true), error("error", false)],
            vec![error("error", true)],
            vec![error("error", true)],
            Vec::new(),
            vec![error("error", true)],
        ] {
            alerts.update_errors(&errors, send).unwrap();
        }
        let sent = sent.into_inner();
        assert_eq!(sent.len(), 2);
        assert!(sent[0].contains("src/a.rs:1") && sent[0].contains("свободное место"));
    }

    #[test]
    fn an_unsent_message_is_tried_again() {
        let mut alerts = Alerts::default();
        let problems = [problem(Severity::Critical)];
        let lost = alerts.update(0, &problems, |_| Err("нет связи".to_string()));
        assert!(lost.is_err());
        let count = RefCell::new(0);
        let send = |_: &str| {
            *count.borrow_mut() += 1;
            Ok(())
        };
        alerts.update(1, &problems, send).unwrap();
        assert_eq!(*count.borrow(), 1);
        assert!(alerts.update(2, &[], |_| Err(String::new())).is_err());
        alerts.update(3, &[], send).unwrap();
        assert_eq!(*count.borrow(), 2, "о конце тоже повторяет");
    }
}
