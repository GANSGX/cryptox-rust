//! Запросы к мессенджеру и хранилищам наблюдений.

use serde::de::DeserializeOwned;
use std::time::Duration;
use ureq::Agent;

/// Ответ больше этого не нужен ни одному экрану, а память он бы занял.
const MAX_REPLY_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone)]
pub struct Http {
    agent: Agent,
}

impl Http {
    #[must_use]
    pub fn new(timeout: Duration) -> Self {
        let config = Agent::config_builder()
            .timeout_global(Some(timeout))
            .build();
        Self {
            agent: config.into(),
        }
    }

    pub fn text(&self, url: &str) -> Result<String, String> {
        let mut reply = self.agent.get(url).call().map_err(|e| reason(&e))?;
        let body = reply.body_mut().with_config().limit(MAX_REPLY_BYTES);
        body.read_to_string().map_err(|e| reason(&e))
    }

    pub fn json<T: DeserializeOwned>(
        &self,
        url: &str,
        query: &[(&str, String)],
    ) -> Result<T, String> {
        let pairs = query.iter().map(|(name, value)| (*name, value.as_str()));
        let mut reply = self
            .agent
            .get(url)
            .header("accept", "application/json")
            .query_pairs(pairs)
            .call()
            .map_err(|e| reason(&e))?;
        let body = reply.body_mut().with_config().limit(MAX_REPLY_BYTES);
        body.read_json().map_err(|e| reason(&e))
    }

    pub fn post(&self, url: &str, body: &serde_json::Value) -> Result<(), String> {
        let sent = self.agent.post(url).send_json(body);
        sent.map(|_| ()).map_err(|e| reason(&e))
    }
}

/// Причина без адреса: в адресе Telegram лежит ключ бота.
fn reason(error: &ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(code) => format!("ответ {code}"),
        ureq::Error::Timeout(_) => "не ответил вовремя".to_string(),
        ureq::Error::Json(_) => "ответ не разобрать".to_string(),
        ureq::Error::BodyExceedsLimit(_) => "ответ слишком большой".to_string(),
        _ => "нет связи".to_string(),
    }
}
