//! Приложение на устройстве: шифрует, расшифровывает и говорит с сервером так же, как браузер.

use super::{TestServer, request};
use cryptox_e2ee::{
    AccountKeys, ChatKeyRing, KeyChain, NewMessage, create_chat_key, new_media_key, open_message,
    seal_media_chunk, seal_message,
};
use cryptox_proto::{
    ClientWireOp, ClientWireRequestProto, ClientWireResponseProto, EncryptedEnvelope,
};
use edge_gateway::{hex::to_hex, state::GatewayState};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

pub const PASSWORD: &str = "StrongPass#907";

/// Время растет с каждым вызовом, поэтому порядок сообщений однозначен.
pub fn clock() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = GatewayState::now_ms();
    let last = LAST
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |last| {
            Some(now.max(last + 1))
        })
        .unwrap();
    now.max(last + 1)
}

pub struct Chat {
    pub me: Arc<AccountKeys>,
    pub peer: KeyChain,
    pub keys: ChatKeyRing,
}

impl Chat {
    pub fn seal(
        &self,
        text: &str,
        media_ids: Vec<Vec<u8>>,
        replaces: Option<&EncryptedEnvelope>,
        now_ms: u64,
    ) -> EncryptedEnvelope {
        let message = NewMessage {
            payload: text.as_bytes(),
            media_ids,
        };
        let key = self.keys.get(self.keys.latest_epoch()).unwrap();
        seal_message(&self.me, key, message, replaces, now_ms).unwrap()
    }

    pub fn open(&self, envelope: &EncryptedEnvelope) -> String {
        let key = self.keys.get(envelope.key_epoch).unwrap();
        String::from_utf8(open_message(key, envelope).unwrap()).unwrap()
    }
}

/// Расшифрованное сообщение.
#[derive(Debug)]
pub struct Shown {
    pub id: String,
    pub text: String,
    pub is_read_by_peer: bool,
    pub envelope: EncryptedEnvelope,
}

pub fn to_peer(op: ClientWireOp, user: &str, peer: &str) -> ClientWireRequestProto {
    ClientWireRequestProto {
        peer_username: peer.to_string(),
        ..request(op, user)
    }
}

impl TestServer {
    /// Загружает и открывает ключи чата.
    pub async fn chat(&self, user: &str, peer: &str) -> Chat {
        let op = ClientWireOp::FetchChatKeys;
        let resp = self.proto(to_peer(op, user, peer)).await;
        assert!(resp.ok, "{}", resp.error_message);
        let me = self.keys_of(user);
        let peer = KeyChain::verify(&resp.public_keys.unwrap()).unwrap();
        let mut keys = ChatKeyRing::default();
        for record in &resp.chat_keys {
            keys.add(&me, &peer, record).unwrap();
        }
        Chat { me, peer, keys }
    }

    /// Чат, в котором есть действующий ключ.
    pub async fn ready_chat(&self, user: &str, peer: &str) -> Chat {
        let chat = self.chat(user, peer).await;
        if chat.keys.active(&chat.me, &chat.peer).is_some() {
            return chat;
        }
        let epoch = chat.keys.latest_epoch() + 1;
        let (record, _) = create_chat_key(&chat.me, chat.peer.current(), epoch, clock()).unwrap();
        let resp = self
            .proto(ClientWireRequestProto {
                chat_key: Some(record),
                ..to_peer(ClientWireOp::PublishChatKey, user, peer)
            })
            .await;
        assert!(resp.ok, "{}", resp.error_message);
        self.chat(user, peer).await
    }

    pub async fn send_envelope(
        &self,
        user: &str,
        peer: &str,
        envelope: EncryptedEnvelope,
    ) -> ClientWireResponseProto {
        self.proto(ClientWireRequestProto {
            envelope: Some(envelope),
            ..to_peer(ClientWireOp::SendChatMessage, user, peer)
        })
        .await
    }

    pub async fn send(&self, user: &str, peer: &str, text: &str) {
        let chat = self.ready_chat(user, peer).await;
        let envelope = chat.seal(text, Vec::new(), None, clock());
        let resp = self.send_envelope(user, peer, envelope).await;
        assert!(resp.ok, "{}", resp.error_message);
    }

    /// Страница истории до сообщения `before` (пусто: последняя).
    pub async fn page(
        &self,
        user: &str,
        peer: &str,
        before: &str,
        limit: u32,
    ) -> (Vec<Shown>, ClientWireResponseProto) {
        let resp = self
            .proto(ClientWireRequestProto {
                before_message_id: before.to_string(),
                limit,
                ..to_peer(ClientWireOp::FetchChatHistory, user, peer)
            })
            .await;
        assert!(resp.ok, "{}", resp.error_message);
        let chat = self.chat(user, peer).await;
        let shown = resp
            .messages
            .iter()
            .map(|item| {
                let envelope = item.envelope.clone().unwrap();
                Shown {
                    id: to_hex(&envelope.message_id),
                    text: chat.open(&envelope),
                    is_read_by_peer: item.is_read_by_peer,
                    envelope,
                }
            })
            .collect();
        (shown, resp)
    }

    pub async fn history(&self, user: &str, peer: &str) -> Vec<Shown> {
        self.page(user, peer, "", 0).await.0
    }

    pub async fn edit(&self, user: &str, peer: &str, old: &EncryptedEnvelope, text: &str) -> bool {
        let chat = self.chat(user, peer).await;
        let envelope = chat.seal(text, old.media_ids.clone(), Some(old), clock());
        self.proto(ClientWireRequestProto {
            envelope: Some(envelope),
            ..to_peer(ClientWireOp::EditChatMessage, user, peer)
        })
        .await
        .ok
    }

    pub async fn delete(&self, user: &str, peer: &str, id: &str, for_everyone: bool) -> bool {
        self.proto(ClientWireRequestProto {
            target_message_id: id.to_string(),
            delete_for_everyone: for_everyone,
            ..to_peer(ClientWireOp::DeleteChatMessage, user, peer)
        })
        .await
        .ok
    }

    /// Шифрует и загружает файл из одного фрагмента. Возвращает ключ файла.
    pub async fn upload(&self, user: &str, media_id: [u8; 16], data: &[u8]) -> Option<Vec<u8>> {
        let key = new_media_key().to_vec();
        let resp = self
            .proto(ClientWireRequestProto {
                media_id: to_hex(&media_id),
                chunk_data: seal_media_chunk(&key, &media_id, 0, data).unwrap(),
                ..request(ClientWireOp::UploadMediaChunk, user)
            })
            .await;
        resp.ok.then_some(key)
    }
}
