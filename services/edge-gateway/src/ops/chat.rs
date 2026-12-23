//! Личный чат: участники и то, как его видит вызывающий.

use super::caller;
use crate::{
    hex::to_hex,
    state::{Account, GatewayState},
};
use cryptox_proto::{
    ChannelId, ChatKeyProto, ClientWireRequestProto, EncryptedEnvelope, StoredMessageProto,
};
use std::{collections::HashSet, sync::Arc};

pub struct Chat {
    pub caller: Arc<Account>,
    pub peer: Arc<Account>,
    pub channel_id: ChannelId,
}

impl Chat {
    /// Чат из запроса. Доступ к чужому невозможен: одним из участников всегда берется вызывающий.
    pub fn open(state: &GatewayState, req: &ClientWireRequestProto) -> Result<Self, String> {
        let peer = state.resolve_identifier(&req.peer_username);
        let peer = state.account(&peer).ok_or("Собеседник не найден")?;
        Self::between(state, caller(state, req)?, peer)
    }

    pub fn between(
        state: &GatewayState,
        caller: Arc<Account>,
        peer: Arc<Account>,
    ) -> Result<Self, String> {
        if caller.user_id == peer.user_id {
            return Err("Нельзя открыть чат с самим собой".to_string());
        }
        let channel_id =
            ChannelId::deterministic_direct(state.tenant_id, caller.user_id, peer.user_id);
        Ok(Self {
            caller,
            peer,
            channel_id,
        })
    }

    /// Выдан ли ключ чата на действующие ключи обоих участников.
    pub fn is_current_key(&self, record: &ChatKeyProto) -> bool {
        [&self.caller, &self.peer].into_iter().all(|account| {
            let fingerprint = account.keys().current().fingerprint();
            record
                .members
                .iter()
                .any(|member| member.fingerprint == fingerprint)
        })
    }

    pub fn is_mine(&self, env: &EncryptedEnvelope) -> bool {
        env.sender_user_id == self.caller.user_id.as_bytes()
    }

    /// Событие получают оба участника.
    pub fn notify(&self, state: &GatewayState, event: &str, wire_len: u32) {
        state
            .events
            .publish_chat(event, &self.caller.username, &self.peer.username, wire_len);
    }

    pub fn view(&self, state: &GatewayState) -> ChatView<'_> {
        ChatView {
            chat: self,
            hidden: self
                .caller
                .read(|record| record.deleted_for_me_message_ids.iter().cloned().collect()),
            peer_read_up_to: state.read_watermark(&self.caller, self.channel_id, self.peer.user_id),
        }
    }
}

/// Чат глазами вызывающего: без скрытых им сообщений и с отметками прочтения.
pub struct ChatView<'a> {
    chat: &'a Chat,
    hidden: HashSet<String>,
    peer_read_up_to: Option<Vec<u8>>,
}

impl ChatView<'_> {
    pub fn is_hidden(&self, env: &EncryptedEnvelope) -> bool {
        !self.hidden.is_empty() && self.hidden.contains(&to_hex(&env.message_id))
    }

    pub fn item(&self, envelope: EncryptedEnvelope) -> StoredMessageProto {
        let is_read_by_peer = self.chat.is_mine(&envelope)
            && self
                .peer_read_up_to
                .as_ref()
                .is_some_and(|read| *read >= envelope.message_id);
        StoredMessageProto {
            envelope: Some(envelope),
            is_read_by_peer,
        }
    }
}
