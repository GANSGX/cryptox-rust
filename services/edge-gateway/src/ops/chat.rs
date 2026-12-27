//! Личный чат: участники и то, как его видит вызывающий.

use super::caller;
use crate::state::{Account, GatewayState, read_failed};
use cryptox_proto::{
    ChannelId, ChatKeyProto, ClientWireRequestProto, EncryptedEnvelope, MessageId,
    StoredMessageProto,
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
        let peer = state
            .peer(&req.peer_username)
            .ok_or("Собеседник не найден")?;
        Self::between(state, caller(state, req)?, peer)
    }

    pub fn between(
        state: &GatewayState,
        caller: Arc<Account>,
        peer: Arc<Account>,
    ) -> Result<Self, String> {
        let channel_id =
            ChannelId::deterministic_direct(state.tenant_id, caller.user_id, peer.user_id);
        Ok(Self {
            caller,
            peer,
            channel_id,
        })
    }

    /// «Избранное»: человек пишет самому себе.
    pub fn is_saved_messages(&self) -> bool {
        self.caller.user_id == self.peer.user_id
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

    /// Человеку, который ни разу не ответил, нельзя слать без конца, а новым людям нельзя
    /// писать всем подряд.
    pub fn check_stranger(&self, state: &GatewayState) -> Result<(), String> {
        let (sender, recipient) = (&self.caller.username, &self.peer.username);
        let now_ms = GatewayState::now_ms();
        let allow = || state.limits.allow_new_chat(sender, now_ms);
        if !self.caller.may_write_to(recipient, allow) {
            return Err("Слишком много новых чатов за час. Попробуйте позже".to_string());
        }
        if !self.peer.has_written_to(sender)
            && !state.limits.allow_unanswered(sender, recipient, now_ms)
        {
            return Err("Слишком много сообщений подряд. Дождитесь ответа собеседника".to_string());
        }
        Ok(())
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

    /// `page`: сообщения, которые нужно показать, от старых к новым.
    pub fn view(
        &self,
        state: &GatewayState,
        page: &[EncryptedEnvelope],
    ) -> Result<ChatView<'_>, String> {
        let bounds = page
            .first()
            .zip(page.last())
            .map(|(first, last)| {
                let id = |env: &EncryptedEnvelope| MessageId::from_slice(&env.message_id);
                Ok::<_, cryptox_proto::ProtoError>((id(first)?, id(last)?))
            })
            .transpose()
            .map_err(|e| e.to_string())?;
        let hidden = match bounds {
            Some(bounds) => state
                .storage
                .hidden_messages(
                    state.tenant_id,
                    self.channel_id,
                    bounds,
                    self.caller.user_id,
                )
                .map_err(|e| read_failed(&e))?,
            None => HashSet::new(),
        };
        Ok(ChatView {
            chat: self,
            hidden,
            peer_read_up_to: state.read_watermark(&self.caller, self.channel_id, self.peer.user_id),
        })
    }
}

/// Чат глазами вызывающего: без скрытых им сообщений и с отметками прочтения.
pub struct ChatView<'a> {
    chat: &'a Chat,
    hidden: HashSet<Vec<u8>>,
    peer_read_up_to: Option<Vec<u8>>,
}

impl ChatView<'_> {
    pub fn is_hidden(&self, env: &EncryptedEnvelope) -> bool {
        self.hidden.contains(&env.message_id)
    }

    pub fn item(&self, envelope: EncryptedEnvelope) -> StoredMessageProto {
        let is_read = |read: &Vec<u8>| *read >= envelope.message_id;
        let is_read_by_peer = self.chat.is_saved_messages()
            || self.chat.is_mine(&envelope) && self.peer_read_up_to.as_ref().is_some_and(is_read);
        StoredMessageProto {
            envelope: Some(envelope),
            is_read_by_peer,
        }
    }
}
