//! Чтение и запись сообщений: память `messaging-svc` вместе с зашифрованным диском.

use super::{ClientDeviceEnclave, GatewayState};
use crate::hex::{parse_id_prefix, to_hex};
use cryptox_proto::{ChannelHistoryPageProto, ChannelId, EncryptedEnvelope, MessageId};
use std::collections::BTreeMap;

pub const MAX_HISTORY_PAGE: usize = 100;

fn save_failed(e: &dyn std::fmt::Display) -> String {
    tracing::error!(error = %e, "ошибка записи сообщений на диск");
    "Не удалось сохранить изменения, попробуйте еще раз".to_string()
}

impl GatewayState {
    /// Страница истории строго до курсора, от старых к новым. Объединяет память и диск без дублей.
    pub fn fetch_history(
        &self,
        caller: &ClientDeviceEnclave,
        channel_id: ChannelId,
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<ChannelHistoryPageProto, String> {
        let limit = limit.clamp(1, MAX_HISTORY_PAGE);
        let token = caller.active_token();
        let ram = self
            .gateway
            .handle_fetch_history(&token, channel_id, before, limit, Self::now_ms())
            .map_err(|e| e.to_string())?;
        let Some(storage) = &self.disk_storage else {
            return Ok(ram);
        };
        let disk = storage
            .fetch_channel_history_from_disk(self.tenant_id, channel_id, before, limit)
            .map_err(|e| {
                tracing::error!(error = %e, "ошибка чтения истории");
                "Ошибка чтения истории чата".to_string()
            })?;

        let has_more_sources = disk.has_more || ram.has_more;
        let mut by_id: BTreeMap<Vec<u8>, EncryptedEnvelope> = BTreeMap::new();
        for env in disk.envelopes.into_iter().chain(ram.envelopes) {
            by_id.insert(env.message_id.clone(), env);
        }
        let skip = by_id.len().saturating_sub(limit);
        let envelopes: Vec<_> = by_id.into_values().skip(skip).collect();
        let has_more = has_more_sources || skip > 0;
        Ok(ChannelHistoryPageProto {
            channel_id: channel_id.to_vec(),
            next_before_cursor: envelopes
                .first()
                .filter(|_| has_more)
                .map(|e| e.message_id.clone())
                .unwrap_or_default(),
            envelopes,
            has_more,
        })
    }

    /// Сообщения за период `(с, по)`, от новых к старым. Ноль означает открытую границу.
    pub fn fetch_date_range(
        &self,
        caller: &ClientDeviceEnclave,
        channel_id: ChannelId,
        (from_ms, to_ms): (u64, u64),
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<(Vec<EncryptedEnvelope>, bool), String> {
        if let Some(storage) = &self.disk_storage {
            return storage
                .fetch_channel_range_desc_from_disk(
                    self.tenant_id,
                    channel_id,
                    (from_ms > 0).then_some(from_ms),
                    (to_ms > 0).then_some(to_ms),
                    before,
                    limit,
                )
                .map_err(|e| {
                    tracing::error!(error = %e, "ошибка чтения истории за период");
                    "Ошибка чтения истории чата".to_string()
                });
        }

        let mut found = Vec::new();
        let mut cursor = before;
        loop {
            let page = self.fetch_history(caller, channel_id, cursor, MAX_HISTORY_PAGE)?;
            for env in page.envelopes.iter().rev() {
                let id = MessageId::from_slice(&env.message_id).map_err(|e| e.to_string())?;
                let sent_ms = id.timestamp_ms();
                if sent_ms < from_ms {
                    return Ok((found, false));
                }
                if to_ms == 0 || sent_ms <= to_ms {
                    if found.len() == limit {
                        return Ok((found, true));
                    }
                    found.push(env.clone());
                }
                cursor = Some(id);
            }
            if !page.has_more {
                return Ok((found, false));
            }
        }
    }

    /// Находит сообщение по идентификатору на любой глубине истории.
    pub fn find_message(
        &self,
        caller: &ClientDeviceEnclave,
        channel_id: ChannelId,
        id_hex: &str,
    ) -> Result<EncryptedEnvelope, String> {
        let not_found = || "Сообщение не найдено".to_string();
        let (_, upper) = parse_id_prefix(id_hex).ok_or_else(not_found)?;
        let after = u128::from_be_bytes(upper).saturating_add(1);
        let cursor = MessageId::from_slice(&after.to_be_bytes()).map_err(|e| e.to_string())?;
        self.fetch_history(caller, channel_id, Some(cursor), 1)?
            .envelopes
            .pop()
            .filter(|env| to_hex(&env.message_id).starts_with(&id_hex.to_ascii_lowercase()))
            .ok_or_else(not_found)
    }

    /// Принимает новое сообщение. Успех означает, что оно уже на диске.
    pub fn deliver_message(
        &self,
        sender: &ClientDeviceEnclave,
        envelope: &EncryptedEnvelope,
    ) -> Result<u32, String> {
        let token = sender.active_token();
        let wire = envelope.to_wire_bytes();
        let now_ms = Self::now_ms();
        self.gateway
            .handle_send_message_wire(&token.to_wire_bytes(), &wire, now_ms)
            .map_err(|e| e.to_string())?;
        if let Some(storage) = &self.disk_storage
            && let Err(e) = storage.commit_messages_batch(std::slice::from_ref(envelope))
        {
            if let (Ok(channel), Ok(message)) = (
                ChannelId::from_slice(&envelope.channel_id),
                MessageId::from_slice(&envelope.message_id),
            ) {
                let _ = self
                    .gateway
                    .messaging_service()
                    .delete_envelope(&token, channel, message, now_ms);
            }
            return Err(save_failed(&e));
        }
        Ok(u32::try_from(wire.len()).unwrap_or(u32::MAX))
    }

    /// Заменяет сообщение его исправленной версией.
    pub fn replace_message(
        &self,
        author: &ClientDeviceEnclave,
        envelope: EncryptedEnvelope,
    ) -> Result<(), String> {
        if let Some(storage) = &self.disk_storage {
            storage
                .commit_messages_batch(std::slice::from_ref(&envelope))
                .map_err(|e| save_failed(&e))?;
        }
        self.gateway
            .messaging_service()
            .update_envelope_in_place(&author.active_token(), envelope, Self::now_ms())
            .map_err(|e| e.to_string())
    }

    /// Удаляет сообщение у всех участников.
    pub fn erase_message(
        &self,
        caller: &ClientDeviceEnclave,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> Result<(), String> {
        if let Some(storage) = &self.disk_storage {
            storage
                .delete_message_from_disk(self.tenant_id, channel_id, message_id)
                .map_err(|e| save_failed(&e))?;
        }
        self.gateway
            .messaging_service()
            .delete_envelope(
                &caller.active_token(),
                channel_id,
                message_id,
                Self::now_ms(),
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// До какого сообщения пользователь прочитал чат.
    pub fn read_watermark(
        &self,
        caller: &ClientDeviceEnclave,
        channel_id: ChannelId,
        reader: cryptox_proto::UserId,
    ) -> Option<Vec<u8>> {
        self.gateway
            .presence_service()
            .get_read_watermark(&caller.active_token(), channel_id, reader, Self::now_ms())
            .ok()
            .flatten()
            .or_else(|| {
                let storage = self.disk_storage.as_ref()?;
                storage
                    .get_read_watermark(self.tenant_id, channel_id, reader)
                    .ok()
                    .flatten()
            })
            .map(|wm| wm.last_read_message_id)
    }
}
