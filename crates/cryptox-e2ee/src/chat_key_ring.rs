//! Все ключи одного чата.

use crate::{AccountKeys, ChatKey, E2eeError, KeyChain, open_chat_key};
use cryptox_proto::ChatKeyProto;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct ChatKeyRing {
    keys: BTreeMap<u32, ChatKey>,
    /// Последний номер на сервере, даже если сам ключ открыть не удалось.
    latest_epoch: u32,
}

impl ChatKeyRing {
    /// Проверяет и открывает ключ, полученный с сервера.
    pub fn add(
        &mut self,
        me: &AccountKeys,
        peer: &KeyChain,
        record: &ChatKeyProto,
    ) -> Result<(), E2eeError> {
        self.latest_epoch = self.latest_epoch.max(record.epoch);
        if self.keys.contains_key(&record.epoch) {
            return Ok(());
        }
        let key = open_chat_key(me, peer, record)?;
        if !self.keeps_order(&key) {
            return Err(E2eeError::UntrustedKeys);
        }
        self.keys.insert(record.epoch, key);
        Ok(())
    }

    /// После смены ключей аккаунта прежние больше не действуют: иначе укравший их вместе
    /// с сервером мог бы и дальше писать в чат.
    fn keeps_order(&self, key: &ChatKey) -> bool {
        let is_older = |a: &ChatKey, b: &ChatKey| {
            a.mine.key_version <= b.mine.key_version && a.peer.key_version <= b.peer.key_version
        };
        let before = self.keys.range(..key.epoch()).next_back();
        let after = self.keys.range(key.epoch()..).next();
        before.is_none_or(|(_, older)| is_older(older, key))
            && after.is_none_or(|(_, newer)| is_older(key, newer))
    }

    #[must_use]
    pub fn get(&self, epoch: u32) -> Option<&ChatKey> {
        self.keys.get(&epoch)
    }

    #[must_use]
    pub const fn latest_epoch(&self) -> u32 {
        self.latest_epoch
    }

    /// Ключ для новых сообщений. `None`, если пора создать следующий.
    #[must_use]
    pub fn active(&self, me: &AccountKeys, peer: &KeyChain) -> Option<&ChatKey> {
        self.keys
            .get(&self.latest_epoch)
            .filter(|key| key.is_current(me, peer))
    }
}
