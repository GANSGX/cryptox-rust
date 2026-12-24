//! Доставка событий реального времени: у каждого пользователя свой канал,
//! поэтому чужое событие не может попасть в сокет в принципе.

use crate::state::GatewayState;
use bytes::Bytes;
use cryptox_proto::ClientWireWsEventProto;
use dashmap::DashMap;
use prost::Message;
use tokio::sync::broadcast;

const EVENTS_PER_USER: usize = 256;
/// Если столько событий человек еще не прочитал, «печатает» пропускается: переполненная очередь
/// заставляет приложение перечитывать чаты, а ради такого события это лишнее.
const BUSY_QUEUE: usize = 64;

/// Событий было слишком много, часть пропущена: приложению пора перечитать чаты.
pub fn resync_event(username: &str) -> Bytes {
    encode("resync", username, username, 0)
}

fn encode(event_type: &str, sender: &str, recipient: &str, wire_bytes_len: u32) -> Bytes {
    let event = ClientWireWsEventProto {
        event_type: event_type.to_string(),
        sender: sender.to_string(),
        recipient: recipient.to_string(),
        wire_bytes_len,
        timestamp_ms: GatewayState::now_ms(),
    };
    Bytes::from(event.encode_to_vec())
}

#[derive(Default)]
pub struct EventHub {
    channels: DashMap<String, broadcast::Sender<Bytes>>,
}

impl EventHub {
    pub fn subscribe(&self, username: &str) -> broadcast::Receiver<Bytes> {
        self.channels
            .entry(username.to_string())
            .or_insert_with(|| broadcast::channel(EVENTS_PER_USER).0)
            .subscribe()
    }

    /// Освобождает канал, когда у пользователя не осталось открытых сокетов.
    pub fn release(&self, username: &str) {
        self.channels
            .remove_if(username, |_, tx| tx.receiver_count() == 0);
    }

    /// Событие, которое не жалко потерять.
    pub fn publish_signal(&self, event_type: &str, sender: &str, recipient: &str, value: u32) {
        let is_busy = self
            .channels
            .get(recipient)
            .is_none_or(|tx| tx.len() >= BUSY_QUEUE);
        if !is_busy {
            self.publish_to(&[recipient], event_type, sender, recipient, value);
        }
    }

    pub fn publish_to(
        &self,
        receivers: &[&str],
        event_type: &str,
        sender: &str,
        recipient: &str,
        wire_bytes_len: u32,
    ) {
        let raw = encode(event_type, sender, recipient, wire_bytes_len);
        for (idx, user) in receivers.iter().enumerate() {
            if receivers[..idx].contains(user) {
                continue;
            }
            if let Some(tx) = self.channels.get(*user) {
                // Ошибка означает лишь, что все сокеты только что закрылись
                let _ = tx.send(raw.clone());
            }
        }
    }

    /// Событие чата: его получают оба участника.
    pub fn publish_chat(&self, event_type: &str, sender: &str, recipient: &str, wire_len: u32) {
        self.publish_to(
            &[sender, recipient],
            event_type,
            sender,
            recipient,
            wire_len,
        );
    }
}
