//! Журнал сообщений: составной индекс `TenantId || ChannelId || UUIDv7`.

use crate::tables::MESSAGES_TIMELINE_TABLE;
use crate::{
    EncryptedStorageEngine, MediaId, StorageError, StoredMedia,
    group_commit::SealedMessage,
    redb_err,
    usage_table::{freed_bytes, row_bytes},
};
use cryptox_proto::{ChannelHistoryPageProto, ChannelId, EncryptedEnvelope, MessageId, TenantId};
use redb::ReadableTable;
use std::{ops::Bound, sync::atomic::Ordering};

const TABLE_TAG: &[u8] = b"table:messages_timeline_v2:";
const MAX_PAGE: usize = 200;

/// Период и курсор выборки. Ноль в границе означает «без ограничения».
#[derive(Clone, Copy, Debug, Default)]
pub struct HistoryRange {
    pub from_ms: u64,
    pub to_ms: u64,
    /// Строго раньше этого сообщения.
    pub before: Option<MessageId>,
}

/// Граница `UUIDv7` для момента времени: первые 48 бит занимает время.
fn time_bound(ms: u64, tail: u8) -> [u8; 16] {
    let mut id = [tail; 16];
    id[..6].copy_from_slice(&(ms & 0xFFFF_FFFF_FFFF).to_be_bytes()[2..]);
    id
}

fn timeline_key(tenant_id: TenantId, channel_id: ChannelId, message_id: [u8; 16]) -> [u8; 48] {
    let mut key = [0u8; 48];
    key[..16].copy_from_slice(tenant_id.as_bytes());
    key[16..32].copy_from_slice(channel_id.as_bytes());
    key[32..48].copy_from_slice(&message_id);
    key
}

fn media_ids(env: &EncryptedEnvelope) -> Result<Vec<MediaId>, StorageError> {
    env.media_ids
        .iter()
        .map(|id| id.as_slice().try_into())
        .collect::<Result<_, _>>()
        .map_err(|_| StorageError::InvalidKey("номер файла"))
}

impl EncryptedStorageEngine {
    /// 48-байтный ключ сообщения: сообщения чата лежат рядом и по порядку времени.
    #[must_use]
    pub fn compute_composite_timeline_key(
        tenant_id: TenantId,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> [u8; 48] {
        timeline_key(tenant_id, channel_id, *message_id.as_bytes())
    }

    fn seal_message(
        &self,
        env: &EncryptedEnvelope,
    ) -> Result<(TenantId, [u8; 48], Vec<u8>), StorageError> {
        let tenant_id = TenantId::from_slice(&env.tenant_id)?;
        let key = Self::compute_composite_timeline_key(
            tenant_id,
            ChannelId::from_slice(&env.channel_id)?,
            MessageId::from_slice(&env.message_id)?,
        );
        let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, &key, &env.to_wire_bytes())?;
        Ok((tenant_id, key, sealed))
    }

    fn open_message(
        &self,
        tenant_id: TenantId,
        key: &[u8; 48],
        sealed: &[u8],
    ) -> Result<EncryptedEnvelope, StorageError> {
        let raw = self.open_disk_record(tenant_id, TABLE_TAG, key, sealed)?;
        Ok(EncryptedEnvelope::from_wire_bytes(&raw)?)
    }

    /// Записывает новые сообщения одной транзакцией вместе с теми, что пришли параллельно.
    /// Возвращает управление, когда записи уже на диске. Существующее сообщение
    /// не перезаписывается, в результат входит только число добавленных. Файлы закрепляются
    /// за сообщением, сообщение с чужим или занятым файлом не добавляется.
    pub fn commit_messages_batch(
        &self,
        envelopes: &[EncryptedEnvelope],
    ) -> Result<usize, StorageError> {
        if envelopes.is_empty() {
            return Ok(0);
        }
        let prepared = envelopes
            .iter()
            .map(|env| {
                let (_, key, sealed) = self.seal_message(env)?;
                Ok(SealedMessage {
                    key,
                    sealed,
                    sender: env.sender_user_id.clone(),
                    media_ids: media_ids(env)?,
                })
            })
            .collect::<Result<Vec<_>, StorageError>>()?;
        let report = self
            .message_commits
            .commit(&self.db, prepared, &|txn, message| {
                let tenant_id = TenantId::from_slice(&message.key[..16])?;
                let is_attached =
                    self.attach_media(txn, tenant_id, &message.sender, &message.media_ids)?;
                if is_attached {
                    let added = row_bytes(&message.key, &message.sealed);
                    self.count_message_bytes(txn, tenant_id, &message.sender, 0, added)?;
                }
                Ok(is_attached)
            })?;
        if report.ran_transaction {
            self.group_commits.fetch_add(1, Ordering::Relaxed);
        }
        self.records_written
            .fetch_add(report.inserted as u64, Ordering::Relaxed);
        Ok(report.inserted)
    }

    pub fn get_message(
        &self,
        tenant_id: TenantId,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> Result<Option<EncryptedEnvelope>, StorageError> {
        let key = Self::compute_composite_timeline_key(tenant_id, channel_id, message_id);
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(MESSAGES_TIMELINE_TABLE).map_err(redb_err)?;
        table
            .get(key)
            .map_err(redb_err)?
            .map(|sealed| self.open_message(tenant_id, &key, sealed.value()))
            .transpose()
    }

    /// Заменяет сообщение следующей правкой того же автора. `false`: сообщения уже нет
    /// или его успела изменить другая правка.
    pub fn replace_message(&self, edited: &EncryptedEnvelope) -> Result<bool, StorageError> {
        let (tenant_id, key, sealed) = self.seal_message(edited)?;
        let txn = self.db.begin_write().map_err(redb_err)?;
        let old_bytes = {
            let mut table = txn.open_table(MESSAGES_TIMELINE_TABLE).map_err(redb_err)?;
            let current = table
                .get(key)
                .map_err(redb_err)?
                .map(|record| {
                    let old = self.open_message(tenant_id, &key, record.value())?;
                    Ok::<_, StorageError>((old, row_bytes(&key, record.value())))
                })
                .transpose()?;
            let old_bytes = current.as_ref().map_or(0, |(_, bytes)| *bytes);
            let is_next = current.is_some_and(|(old, _)| {
                old.sender_user_id == edited.sender_user_id
                    && old.media_ids == edited.media_ids
                    && old.revision.checked_add(1) == Some(edited.revision)
            });
            if !is_next {
                return Ok(false);
            }
            table.insert(key, sealed.as_slice()).map_err(redb_err)?;
            let new_bytes = row_bytes(&key, &sealed);
            self.count_message_bytes(
                &txn,
                tenant_id,
                &edited.sender_user_id,
                old_bytes,
                new_bytes,
            )?;
            old_bytes
        };
        txn.commit().map_err(redb_err)?;
        self.note_freed(freed_bytes(old_bytes));
        self.group_commits.fetch_add(1, Ordering::Relaxed);
        self.records_written.fetch_add(1, Ordering::Relaxed);
        Ok(true)
    }

    /// Удаляет сообщение вместе с его файлами и отметками. Возвращает карточки удаленных файлов
    /// или `None`, если сообщения уже нет.
    pub fn delete_message(
        &self,
        tenant_id: TenantId,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> Result<Option<Vec<StoredMedia>>, StorageError> {
        let key = Self::compute_composite_timeline_key(tenant_id, channel_id, message_id);
        let txn = self.db.begin_write().map_err(redb_err)?;
        let removed = txn
            .open_table(MESSAGES_TIMELINE_TABLE)
            .map_err(redb_err)?
            .remove(key)
            .map_err(redb_err)?
            .map(|sealed| {
                let message = self.open_message(tenant_id, &key, sealed.value())?;
                Ok::<_, StorageError>((message, row_bytes(&key, sealed.value())))
            })
            .transpose()?;
        let Some((message, bytes)) = removed else {
            return Ok(None);
        };
        self.count_message_bytes(&txn, tenant_id, &message.sender_user_id, bytes, 0)?;
        let ids = media_ids(&message)?;
        let mut files = Vec::new();
        for id in &ids {
            files.extend(self.remove_media(&txn, tenant_id, *id)?);
        }
        self.forget_hidden(&txn, tenant_id, channel_id, message_id)?;
        txn.commit().map_err(redb_err)?;
        self.note_removed(files.iter());
        self.note_freed(freed_bytes(bytes));
        for id in ids {
            self.forget_cached_media(tenant_id, id);
        }
        self.group_commits.fetch_add(1, Ordering::Relaxed);
        Ok(Some(files))
    }

    /// Страница истории чата до курсора, от старых к новым.
    pub fn fetch_channel_history_from_disk(
        &self,
        tenant_id: TenantId,
        channel_id: ChannelId,
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<ChannelHistoryPageProto, StorageError> {
        let range = HistoryRange {
            before,
            ..HistoryRange::default()
        };
        self.fetch_channel_range_from_disk(tenant_id, channel_id, range, limit)
    }

    /// Самые новые сообщения периода, от старых к новым: один проход по индексу за
    /// O(log N + limit), без `OFFSET` и `COUNT(*)`.
    pub fn fetch_channel_range_from_disk(
        &self,
        tenant_id: TenantId,
        channel_id: ChannelId,
        range: HistoryRange,
        limit: usize,
    ) -> Result<ChannelHistoryPageProto, StorageError> {
        let limit = limit.clamp(1, MAX_PAGE);
        self.l2_reads.fetch_add(1, Ordering::Relaxed);

        let last_ms = if range.to_ms == 0 {
            u64::MAX
        } else {
            range.to_ms
        };
        let lower = timeline_key(tenant_id, channel_id, time_bound(range.from_ms, 0x00));
        let newest = timeline_key(tenant_id, channel_id, time_bound(last_ms, 0xFF));
        let upper = range
            .before
            .map(|id| Self::compute_composite_timeline_key(tenant_id, channel_id, id))
            .filter(|cursor| *cursor <= newest)
            .map_or(Bound::Included(newest), Bound::Excluded);
        let (Bound::Included(end) | Bound::Excluded(end)) = upper else {
            return Err(StorageError::InvalidKey("граница истории"));
        };

        let mut envelopes = Vec::new();
        let mut has_more = false;
        if lower < end {
            let txn = self.db.begin_read().map_err(redb_err)?;
            let table = txn.open_table(MESSAGES_TIMELINE_TABLE).map_err(redb_err)?;
            let found = table
                .range::<[u8; 48]>((Bound::Included(lower), upper))
                .map_err(redb_err)?;
            for item in found.rev() {
                if envelopes.len() == limit {
                    has_more = true;
                    break;
                }
                let (key, sealed) = item.map_err(redb_err)?;
                envelopes.push(self.open_message(tenant_id, &key.value(), sealed.value())?);
            }
        }
        envelopes.reverse();
        Ok(ChannelHistoryPageProto {
            channel_id: channel_id.to_vec(),
            next_before_cursor: envelopes
                .first()
                .filter(|_| has_more)
                .map(|env| env.message_id.clone())
                .unwrap_or_default(),
            envelopes,
            has_more,
        })
    }
}
