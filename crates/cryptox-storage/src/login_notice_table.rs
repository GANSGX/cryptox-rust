//! Уведомления о входах в аккаунт. Лежат отдельно от сессий: вор, который вошел и сразу вышел,
//! след о себе не сотрет.

use crate::{EncryptedStorageEngine, StorageError, commit, redb_err, tables::LOGIN_NOTICES_TABLE};
use cryptox_proto::{TenantId, UserId};
use prost::Message;
use redb::ReadableTable;

const TABLE_TAG: &[u8] = b"table:login_notices_v1:";
const MAX_NOTICES: usize = 50;
/// Дольше сессия не живет, поэтому более старое уведомление можно забыть.
const FRESH_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// Что хозяин ответил на уведомление.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
#[repr(i32)]
pub enum LoginAnswer {
    None = 0,
    /// «Это я».
    Confirmed = 1,
    /// Хозяин завершил этот вход.
    Ended = 2,
}

/// Адреса здесь нет: место узнают при входе, а сам адрес живет не дольше сессии.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct LoginNotice {
    #[prost(bytes = "vec", tag = "1")]
    pub device_id: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub created_ms: u64,
    #[prost(string, tag = "3")]
    pub device_name: String,
    #[prost(string, tag = "4")]
    pub country: String,
    #[prost(string, tag = "5")]
    pub city: String,
    #[prost(bool, tag = "6")]
    pub is_local: bool,
    #[prost(bool, tag = "7")]
    pub is_vpn: bool,
    #[prost(enumeration = "LoginAnswer", tag = "8")]
    pub answer: i32,
}

/// Уведомления одного человека, от старых к новым.
#[derive(Clone, PartialEq, Eq, Message)]
struct LoginNotices {
    #[prost(message, repeated, tag = "1")]
    list: Vec<LoginNotice>,
}

impl LoginNotices {
    /// Место уступают отвеченные и давние. Если таких нет, уходит самое новое из прежних: иначе
    /// вор вытеснил бы первое уведомление о себе, просто входя много раз подряд.
    fn add(&mut self, notice: LoginNotice) {
        if self.list.len() >= MAX_NOTICES {
            let is_done = |old: &LoginNotice| {
                old.answer() != LoginAnswer::None
                    || notice.created_ms.saturating_sub(old.created_ms) >= FRESH_MS
            };
            let extra = self.list.iter().position(is_done);
            self.list.remove(extra.unwrap_or(self.list.len() - 1));
        }
        self.list.push(notice);
    }

    /// Завершить можно и подтвержденный вход, а подтвердить завершенный нельзя.
    fn answer(&mut self, device_id: &[u8], answer: LoginAnswer) {
        let found = self.list.iter_mut().find(|n| n.device_id == device_id);
        if let Some(notice) = found
            && notice.answer() != LoginAnswer::Ended
        {
            notice.set_answer(answer);
        }
    }
}

fn owner_key(tenant_id: TenantId, user_id: UserId) -> [u8; 32] {
    let mut key = [0u8; 32];
    key[..16].copy_from_slice(tenant_id.as_bytes());
    key[16..].copy_from_slice(user_id.as_bytes());
    key
}

impl EncryptedStorageEngine {
    fn read_login_notices(
        &self,
        table: &impl ReadableTable<[u8; 32], &'static [u8]>,
        tenant_id: TenantId,
        key: &[u8; 32],
    ) -> Result<LoginNotices, StorageError> {
        let Some(sealed) = table.get(key).map_err(redb_err)? else {
            return Ok(LoginNotices::default());
        };
        let raw = self.open_disk_record(tenant_id, TABLE_TAG, key, sealed.value())?;
        LoginNotices::decode(raw.as_slice()).map_err(|_| StorageError::DiskTamperDetected)
    }

    fn change_login_notices(
        &self,
        tenant_id: TenantId,
        user_id: UserId,
        change: impl FnOnce(&mut LoginNotices),
    ) -> Result<(), StorageError> {
        let key = owner_key(tenant_id, user_id);
        let txn = self.db.begin_write().map_err(redb_err)?;
        {
            let mut table = txn.open_table(LOGIN_NOTICES_TABLE).map_err(redb_err)?;
            let mut notices = self.read_login_notices(&table, tenant_id, &key)?;
            change(&mut notices);
            let raw = notices.encode_to_vec();
            let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, &key, &raw)?;
            table.insert(key, sealed.as_slice()).map_err(redb_err)?;
        }
        commit(txn)
    }

    pub fn add_login_notice(
        &self,
        tenant_id: TenantId,
        user_id: UserId,
        notice: LoginNotice,
    ) -> Result<(), StorageError> {
        self.change_login_notices(tenant_id, user_id, |notices| notices.add(notice))
    }

    /// Запоминает ответ хозяина. Для неизвестного входа ничего не меняет.
    pub fn answer_login_notice(
        &self,
        tenant_id: TenantId,
        user_id: UserId,
        device_id: &[u8],
        answer: LoginAnswer,
    ) -> Result<(), StorageError> {
        self.change_login_notices(tenant_id, user_id, |notices| {
            notices.answer(device_id, answer);
        })
    }

    /// Уведомления человека, от старых к новым.
    pub fn login_notices(
        &self,
        tenant_id: TenantId,
        user_id: UserId,
    ) -> Result<Vec<LoginNotice>, StorageError> {
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(LOGIN_NOTICES_TABLE).map_err(redb_err)?;
        let key = owner_key(tenant_id, user_id);
        Ok(self.read_login_notices(&table, tenant_id, &key)?.list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login(id: u8, created_ms: u64) -> LoginNotice {
        LoginNotice {
            device_id: vec![id],
            created_ms,
            ..LoginNotice::default()
        }
    }

    fn full() -> LoginNotices {
        let mut notices = LoginNotices::default();
        for id in 0..50 {
            notices.add(login(id, u64::from(id)));
        }
        notices
    }

    fn has(notices: &LoginNotices, id: u8) -> bool {
        notices.list.iter().any(|n| n.device_id == [id])
    }

    #[test]
    fn many_logins_do_not_push_out_the_first_one() {
        let mut notices = full();
        for id in 100..200 {
            notices.add(login(id, 1_000));
        }
        assert_eq!(notices.list.len(), MAX_NOTICES);
        assert!(has(&notices, 0) && has(&notices, 48));
        assert!(has(&notices, 199) && !has(&notices, 198));
    }

    #[test]
    fn answered_and_old_notices_leave_first() {
        let mut notices = full();
        notices.answer(&[7], LoginAnswer::Confirmed);
        notices.add(login(100, 1_000));
        assert!(!has(&notices, 7) && has(&notices, 0) && has(&notices, 49));
        notices.add(login(101, FRESH_MS));
        assert!(!has(&notices, 0) && has(&notices, 1) && has(&notices, 100));
    }

    #[test]
    fn an_ended_login_cannot_be_confirmed() {
        let mut notices = full();
        notices.answer(&[1], LoginAnswer::Confirmed);
        notices.answer(&[1], LoginAnswer::Ended);
        notices.answer(&[1], LoginAnswer::Confirmed);
        notices.answer(&[99], LoginAnswer::Confirmed);
        assert_eq!(notices.list[1].answer(), LoginAnswer::Ended);
        let answered = |n: &&LoginNotice| n.answer() != LoginAnswer::None;
        assert_eq!(notices.list.iter().filter(answered).count(), 1);
    }
}
