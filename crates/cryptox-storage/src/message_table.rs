//! Журнал сообщений: составной индекс `TenantId || ChannelId || UUIDv7`.

use crate::tables::MESSAGES_TIMELINE_TABLE;
use crate::{EncryptedStorageEngine, StorageError, redb_err};
use cryptox_proto::{ChannelHistoryPageProto, ChannelId, EncryptedEnvelope, MessageId, TenantId};
use std::sync::atomic::Ordering;

impl EncryptedStorageEngine {
    /// Формирует 48-байтный составной ключ сообщения для B+Tree индекса на диске:
    /// `[16B TenantId || 16B ChannelId || 16B MessageId (UUIDv7)]`.
    #[must_use]
    pub fn compute_composite_timeline_key(
        tenant_id: TenantId,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> [u8; 48] {
        let mut key = [0u8; 48];
        key[..16].copy_from_slice(tenant_id.as_bytes());
        key[16..32].copy_from_slice(channel_id.as_bytes());
        key[32..48].copy_from_slice(message_id.as_bytes());
        key
    }

    /// Записывает сообщения в составной индекс одной транзакцией вместе с теми, что пришли
    /// параллельно. Возвращает управление, когда записи уже на диске.
    pub fn commit_messages_batch(
        &self,
        envelopes: &[EncryptedEnvelope],
    ) -> Result<(), StorageError> {
        if envelopes.is_empty() {
            return Ok(());
        }

        // Предварительно шифруем записи в памяти до открытия дисковой транзакции
        let mut prepared: Vec<([u8; 48], Vec<u8>)> = Vec::with_capacity(envelopes.len());
        for env in envelopes {
            let tenant_id = TenantId::from_slice(&env.tenant_id)?;
            let channel_id = ChannelId::from_slice(&env.channel_id)?;
            let message_id = MessageId::from_slice(&env.message_id)?;

            let key_48 = Self::compute_composite_timeline_key(tenant_id, channel_id, message_id);
            let raw_bytes = env.to_wire_bytes();
            let sealed = self.seal_disk_record(
                tenant_id,
                b"table:messages_timeline_v1:",
                &key_48,
                &raw_bytes,
            )?;
            prepared.push((key_48, sealed));
        }

        let written = prepared.len() as u64;
        if self.message_commits.commit(&self.db, prepared)? {
            self.group_commits.fetch_add(1, Ordering::Relaxed);
        }
        self.records_written.fetch_add(written, Ordering::Relaxed);
        Ok(())
    }

    /// Физически удаляет сообщение из 48-байтного B+Tree индекса `messages_timeline_v1` на диске `redb`.
    pub fn delete_message_from_disk(
        &self,
        tenant_id: TenantId,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> Result<bool, StorageError> {
        let key_48 = Self::compute_composite_timeline_key(tenant_id, channel_id, message_id);
        let write_txn = self.db.begin_write().map_err(redb_err)?;
        let removed = {
            let mut table = write_txn
                .open_table(MESSAGES_TIMELINE_TABLE)
                .map_err(redb_err)?;
            let prev = table.remove(key_48).map_err(redb_err)?;
            prev.is_some()
        };
        write_txn.commit().map_err(redb_err)?;
        self.group_commits.fetch_add(1, Ordering::Relaxed);
        Ok(removed)
    }

    /// Курсорная выборка страницы истории чата напрямую из 48-байтного дискового B+Tree индекса
    /// (`[16B TenantId || 16B ChannelId || 16B MessageId (UUIDv7)]`) за O(log N + limit) **без `OFFSET` и `COUNT(*)`**.
    pub fn fetch_channel_history_from_disk(
        &self,
        tenant_id: TenantId,
        channel_id: ChannelId,
        before_cursor: Option<MessageId>,
        limit: usize,
    ) -> Result<ChannelHistoryPageProto, StorageError> {
        let capped_limit = limit.clamp(1, 100);
        self.l2_reads.fetch_add(1, Ordering::Relaxed);

        let mut lower_bound = [0u8; 48];
        lower_bound[..16].copy_from_slice(tenant_id.as_bytes());
        lower_bound[16..32].copy_from_slice(channel_id.as_bytes());
        // lower_bound[32..48] = 0x00..00 (начало истории этого канала)

        let mut upper_bound = [0u8; 48];
        upper_bound[..16].copy_from_slice(tenant_id.as_bytes());
        upper_bound[16..32].copy_from_slice(channel_id.as_bytes());

        let read_txn = self.db.begin_read().map_err(redb_err)?;
        let table = read_txn
            .open_table(MESSAGES_TIMELINE_TABLE)
            .map_err(redb_err)?;

        let mut envelopes_desc = Vec::with_capacity(capped_limit);
        let mut has_more = false;

        match before_cursor {
            Some(cursor) => {
                upper_bound[32..48].copy_from_slice(cursor.as_bytes());
                // Строго ДО курсора: `lower_bound .. upper_bound`
                let range_iter = table.range(lower_bound..upper_bound).map_err(redb_err)?;

                for (idx, item) in range_iter.rev().enumerate() {
                    if idx == capped_limit {
                        has_more = true;
                        break;
                    }
                    let (k_guard, v_guard) = item.map_err(redb_err)?;
                    let k_val = k_guard.value();
                    let raw = self.open_disk_record(
                        tenant_id,
                        b"table:messages_timeline_v1:",
                        &k_val,
                        v_guard.value(),
                    )?;
                    let env = EncryptedEnvelope::from_wire_bytes(&raw)?;
                    envelopes_desc.push(env);
                }
            }
            None => {
                upper_bound[32..48].fill(0xFF);
                // Включая самое последнее сообщение: `lower_bound ..= upper_bound`
                let range_iter = table.range(lower_bound..=upper_bound).map_err(redb_err)?;

                for (idx, item) in range_iter.rev().enumerate() {
                    if idx == capped_limit {
                        has_more = true;
                        break;
                    }
                    let (k_guard, v_guard) = item.map_err(redb_err)?;
                    let k_val = k_guard.value();
                    let raw = self.open_disk_record(
                        tenant_id,
                        b"table:messages_timeline_v1:",
                        &k_val,
                        v_guard.value(),
                    )?;
                    let env = EncryptedEnvelope::from_wire_bytes(&raw)?;
                    envelopes_desc.push(env);
                }
            }
        }

        envelopes_desc.reverse();
        let next_before_cursor = if has_more {
            envelopes_desc
                .first()
                .map(|first| first.message_id.clone())
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        Ok(ChannelHistoryPageProto {
            channel_id: channel_id.to_vec(),
            envelopes: envelopes_desc,
            next_before_cursor,
            has_more,
        })
    }

    /// Формирует 16-байтную границу `UUIDv7` для заданной метки времени `ts_ms` (в миллисекундах)
    /// для O(log N) диапазонной выборки по датам в B+Tree индексе `redb`.
    #[must_use]
    pub fn uuidv7_bound_for_timestamp(ts_ms: u64, fill_tail: u8) -> [u8; 16] {
        let mut bytes = [fill_tail; 16];
        let ts48 = ts_ms & 0x0000_FFFF_FFFF_FFFF;
        bytes[0] = ((ts48 >> 40) & 0xFF) as u8;
        bytes[1] = ((ts48 >> 32) & 0xFF) as u8;
        bytes[2] = ((ts48 >> 24) & 0xFF) as u8;
        bytes[3] = ((ts48 >> 16) & 0xFF) as u8;
        bytes[4] = ((ts48 >> 8) & 0xFF) as u8;
        bytes[5] = (ts48 & 0xFF) as u8;
        bytes
    }

    /// Курсорная обратная выборка (от новых к старым) конвертов канала из `redb`
    /// с O(log N) ограничением по диапазону дат `[date_from_ms ..= date_to_ms]` через префикс `UUIDv7`.
    pub fn fetch_channel_range_desc_from_disk(
        &self,
        tenant_id: TenantId,
        channel_id: ChannelId,
        date_from_ms: Option<u64>,
        date_to_ms: Option<u64>,
        before_cursor: Option<MessageId>,
        limit: usize,
    ) -> Result<(Vec<EncryptedEnvelope>, bool), StorageError> {
        let capped_limit = limit.clamp(1, 200);
        self.l2_reads.fetch_add(1, Ordering::Relaxed);

        let mut lower_bound = [0u8; 48];
        lower_bound[..16].copy_from_slice(tenant_id.as_bytes());
        lower_bound[16..32].copy_from_slice(channel_id.as_bytes());
        if let Some(from_ms) = date_from_ms.filter(|&v| v > 0) {
            lower_bound[32..48].copy_from_slice(&Self::uuidv7_bound_for_timestamp(from_ms, 0x00));
        }

        let mut upper_bound = [0u8; 48];
        upper_bound[..16].copy_from_slice(tenant_id.as_bytes());
        upper_bound[16..32].copy_from_slice(channel_id.as_bytes());
        match date_to_ms.filter(|&v| v > 0) {
            Some(to_ms) => {
                upper_bound[32..48].copy_from_slice(&Self::uuidv7_bound_for_timestamp(to_ms, 0xFF));
            }
            None => upper_bound[32..48].fill(0xFF),
        }

        if let Some(cursor) = before_cursor {
            let mut cursor_48 = [0u8; 48];
            cursor_48[..16].copy_from_slice(tenant_id.as_bytes());
            cursor_48[16..32].copy_from_slice(channel_id.as_bytes());
            cursor_48[32..48].copy_from_slice(cursor.as_bytes());
            if cursor_48 < upper_bound {
                upper_bound = cursor_48;
            }
        }

        if lower_bound > upper_bound {
            return Ok((Vec::new(), false));
        }

        let read_txn = self.db.begin_read().map_err(redb_err)?;
        let table = read_txn
            .open_table(MESSAGES_TIMELINE_TABLE)
            .map_err(redb_err)?;

        let mut out_desc = Vec::with_capacity(capped_limit);
        let mut has_more = false;

        let iter = if before_cursor.is_some_and(|c| upper_bound[32..48] == *c.as_bytes()) {
            table.range(lower_bound..upper_bound).map_err(redb_err)?
        } else {
            table.range(lower_bound..=upper_bound).map_err(redb_err)?
        };

        for (idx, item) in iter.rev().enumerate() {
            if idx == capped_limit {
                has_more = true;
                break;
            }
            let (k_guard, v_guard) = item.map_err(redb_err)?;
            let k_val = k_guard.value();
            let raw = self.open_disk_record(
                tenant_id,
                b"table:messages_timeline_v1:",
                &k_val,
                v_guard.value(),
            )?;
            out_desc.push(EncryptedEnvelope::from_wire_bytes(&raw)?);
        }

        Ok((out_desc, has_more))
    }
}
