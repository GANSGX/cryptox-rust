//! Чтение и запись сообщений.

use super::{Account, GatewayState};
use crate::{hex::from_hex, telemetry::note_failure};
use cryptox_proto::{ChannelHistoryPageProto, ChannelId, EncryptedEnvelope, MessageId, UserId};
use cryptox_storage::HistoryRange;

pub const MAX_HISTORY_PAGE: usize = 100;

pub fn save_failed(e: &dyn std::fmt::Display) -> String {
    note_failure();
    tracing::error!(error = %e, "ошибка записи на диск");
    "Не удалось сохранить изменения, попробуйте еще раз".to_string()
}

pub fn read_failed(e: &dyn std::fmt::Display) -> String {
    note_failure();
    tracing::error!(error = %e, "ошибка чтения с диска");
    "Не удалось прочитать данные, попробуйте еще раз".to_string()
}

impl GatewayState {
    /// Страница истории до курсора, от старых к новым.
    pub fn fetch_history(
        &self,
        channel_id: ChannelId,
        range: HistoryRange,
        limit: usize,
    ) -> Result<ChannelHistoryPageProto, String> {
        self.storage
            .fetch_channel_range_from_disk(
                self.tenant_id,
                channel_id,
                range,
                limit.min(MAX_HISTORY_PAGE),
            )
            .map_err(|e| read_failed(&e))
    }

    pub fn find_message(
        &self,
        channel_id: ChannelId,
        id_hex: &str,
    ) -> Result<EncryptedEnvelope, String> {
        let not_found = || "Сообщение не найдено".to_string();
        let raw = from_hex::<16>(id_hex).ok_or_else(not_found)?;
        let id = MessageId::from_slice(&raw).map_err(|e| e.to_string())?;
        self.storage
            .get_message(self.tenant_id, channel_id, id)
            .map_err(|e| read_failed(&e))?
            .ok_or_else(not_found)
    }

    /// Осталось ли у человека место под сообщения.
    pub fn check_message_space(&self, sender: UserId) -> Result<(), String> {
        let used = self
            .storage
            .message_bytes(self.tenant_id, sender)
            .map_err(|e| read_failed(&e))?;
        if used < self.user_messages_bytes {
            Ok(())
        } else {
            Err("Место для сообщений закончилось. Удалите ненужные сообщения у всех".to_string())
        }
    }

    /// Принимает новое сообщение. Успех означает, что оно уже на диске. Повторная отправка
    /// того же сообщения безопасна.
    pub fn deliver_message(
        &self,
        sender: &Account,
        channel_id: ChannelId,
        envelope: &EncryptedEnvelope,
    ) -> Result<u32, String> {
        let wire = envelope.to_wire_bytes();
        self.gateway
            .handle_send_message_wire(
                &sender.active_token().to_wire_bytes(),
                &wire,
                Self::now_ms(),
            )
            .map_err(|e| e.to_string())?;
        let added = self
            .storage
            .commit_messages_batch(std::slice::from_ref(envelope))
            .map_err(|e| save_failed(&e))?;
        if added == 0 {
            let id = MessageId::from_slice(&envelope.message_id).map_err(|e| e.to_string())?;
            let saved = self
                .storage
                .get_message(self.tenant_id, channel_id, id)
                .map_err(|e| read_failed(&e))?;
            if saved.as_ref() != Some(envelope) {
                return Err("Сообщение не сохранено, отправьте его еще раз".to_string());
            }
        }
        Ok(u32::try_from(wire.len()).unwrap_or(u32::MAX))
    }

    /// До какого сообщения пользователь прочитал чат.
    pub fn read_watermark(
        &self,
        caller: &Account,
        channel_id: ChannelId,
        reader: UserId,
    ) -> Option<Vec<u8>> {
        let live = self
            .gateway
            .presence_service()
            .get_read_watermark(&caller.active_token(), channel_id, reader, Self::now_ms())
            .ok()
            .flatten();
        let saved = self
            .storage
            .get_read_watermark(self.tenant_id, channel_id, reader)
            .ok()
            .flatten();
        live.into_iter()
            .chain(saved)
            .map(|mark| mark.last_read_message_id)
            .max()
    }
}
