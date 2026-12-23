//! Открытый личный чат: участники, ключи и представление сообщений для клиента.

use super::payload::payload_into_message_item;
use crate::{
    hex::to_hex,
    state::{ClientDeviceEnclave, GatewayState},
};
use cryptox_core::{ChatSession, XChaCha20Poly1305Provider};
use cryptox_proto::{
    ChannelId, ClientDecryptedMessageItemProto, ClientWireRequestProto,
    E2eeRichMessagePayloadProto, EncryptedEnvelope, EncryptionPolicy, MessageId,
};
use std::{collections::HashSet, sync::Arc};

pub struct Chat {
    pub caller: Arc<ClientDeviceEnclave>,
    pub peer: Arc<ClientDeviceEnclave>,
    pub channel_id: ChannelId,
}

impl Chat {
    /// Открывает чат из запроса и при необходимости вычисляет общий ключ.
    pub fn open(state: &GatewayState, req: &ClientWireRequestProto) -> Result<Self, String> {
        let peer = state.resolve_identifier(&req.peer_username);
        Self::between(state, &req.caller_username, &peer)
    }

    pub fn between(state: &GatewayState, caller: &str, peer: &str) -> Result<Self, String> {
        let caller = state.enclave(caller).ok_or("Аккаунт не найден")?;
        let peer = state.enclave(peer).ok_or("Собеседник не найден")?;
        if !caller.sessions.contains_key(&peer.username) {
            let failed = |_| "Не удалось установить защищенную сессию".to_string();
            let bundle = peer.identity.export_public_bundle().map_err(failed)?;
            let session = ChatSession::establish_direct(
                &caller.identity,
                &bundle,
                EncryptionPolicy::StrictZeroKnowledge,
                None,
            )
            .map_err(failed)?;
            // Параллельный запрос мог уже создать сессию и сдвинуть ее счетчик
            caller
                .sessions
                .entry(peer.username.clone())
                .or_insert(session);
        }
        let channel_id = ChannelId::deterministic_direct(
            state.tenant_id,
            caller.identity.user_id(),
            peer.identity.user_id(),
        );
        Ok(Self {
            caller,
            peer,
            channel_id,
        })
    }

    /// Работа с ключами чата. Внутри нельзя обращаться к `caller.sessions`: запись заблокирована.
    pub fn with_session<T>(&self, f: impl FnOnce(&ChatSession) -> T) -> Result<T, String> {
        self.caller
            .sessions
            .get(&self.peer.username)
            .map(|session| f(&session))
            .ok_or_else(|| "Сессия чата не найдена".to_string())
    }

    pub fn with_session_mut<T>(&self, f: impl FnOnce(&mut ChatSession) -> T) -> Result<T, String> {
        self.caller
            .sessions
            .get_mut(&self.peer.username)
            .map(|mut session| f(&mut session))
            .ok_or_else(|| "Сессия чата не найдена".to_string())
    }

    pub fn decrypt(&self, env: &EncryptedEnvelope) -> Result<E2eeRichMessagePayloadProto, String> {
        self.with_session(|session| {
            session.decrypt_historical_message(
                &self.caller.identity,
                &XChaCha20Poly1305Provider,
                env,
            )
        })?
        .map(|bytes| E2eeRichMessagePayloadProto::decode_or_plain_utf8(&bytes))
        .map_err(|e| e.to_string())
    }

    pub fn is_mine(&self, env: &EncryptedEnvelope) -> bool {
        env.sender_user_id == self.caller.identity.user_id().to_vec()
    }

    pub fn view<'a>(&'a self, state: &GatewayState) -> ChatView<'a> {
        let hidden = state
            .persisted_accounts
            .get(&self.caller.username)
            .map(|acc| acc.deleted_for_me_message_ids.iter().cloned().collect())
            .unwrap_or_default();
        let peer_read_up_to =
            state.read_watermark(&self.caller, self.channel_id, self.peer.identity.user_id());
        ChatView {
            chat: self,
            hidden,
            peer_read_up_to,
        }
    }
}

/// Чат глазами вызывающего: без скрытых им сообщений и с отметками прочтения.
pub struct ChatView<'a> {
    chat: &'a Chat,
    hidden: HashSet<String>,
    peer_read_up_to: Option<Vec<u8>>,
}

/// Столько символов идентификатора хранили прежние версии.
const LEGACY_ID_CHARS: usize = 12;

impl ChatView<'_> {
    pub fn is_hidden(&self, env: &EncryptedEnvelope) -> bool {
        let id = to_hex(&env.message_id);
        self.hidden.contains(&id)
            || id
                .get(..LEGACY_ID_CHARS)
                .is_some_and(|short| self.hidden.contains(short))
    }

    pub fn item(
        &self,
        env: &EncryptedEnvelope,
        payload: E2eeRichMessagePayloadProto,
    ) -> ClientDecryptedMessageItemProto {
        let is_mine = self.chat.is_mine(env);
        let author = if is_mine {
            &self.chat.caller
        } else {
            &self.chat.peer
        };
        ClientDecryptedMessageItemProto {
            sender_username: author.username.clone(),
            ratchet_step: env.ratchet_step,
            message_id_short: to_hex(&env.message_id),
            timestamp_ms: MessageId::from_slice(&env.message_id)
                .map(|id| id.timestamp_ms())
                .unwrap_or_default(),
            is_read_by_peer: is_mine
                && self
                    .peer_read_up_to
                    .as_ref()
                    .is_some_and(|read| *read >= env.message_id),
            wire_bytes_len: u32::try_from(env.to_wire_bytes().len()).unwrap_or(u32::MAX),
            ..payload_into_message_item(payload)
        }
    }

    /// Сообщение для показа в ленте. Поврежденное показывается заглушкой, а не пропадает.
    pub fn feed_item(&self, env: &EncryptedEnvelope) -> ClientDecryptedMessageItemProto {
        let payload = self.chat.decrypt(env).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "сообщение не расшифровано");
            E2eeRichMessagePayloadProto {
                text: "Не удалось расшифровать сообщение".to_string(),
                ..E2eeRichMessagePayloadProto::default()
            }
        });
        self.item(env, payload)
    }
}
