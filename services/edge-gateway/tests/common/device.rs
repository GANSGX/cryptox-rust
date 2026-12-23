//! Приложение на устройстве: шифрует, расшифровывает и говорит с сервером так же, как браузер.

use super::{HttpReply, TestServer, request};
use cryptox_e2ee::{
    AccountKeys, ChatKey, NewMessage, create_chat_key, new_media_key, open_chat_key, open_message,
    password::{Enrollment, Login, UnlockedLogin, new_recovery_key},
    seal_media_chunk, seal_message,
};
use cryptox_proto::{
    AuthRequestProto, AuthResponseProto, ClientWireOp, ClientWireRequestProto,
    ClientWireResponseProto, CredentialKind, EncryptedEnvelope, PublicKeyBundle, TenantId,
};
use edge_gateway::{hex::to_hex, state::GatewayState};
use prost::Message;
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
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
    pub peer: PublicKeyBundle,
    pub keys: BTreeMap<u32, ChatKey>,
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
        let key = self.keys.last_key_value().unwrap().1;
        seal_message(&self.me, key, message, replaces, now_ms).unwrap()
    }

    pub fn open(&self, envelope: &EncryptedEnvelope) -> String {
        let key = &self.keys[&envelope.key_epoch];
        String::from_utf8(open_message(&self.me, &self.peer, key, envelope).unwrap()).unwrap()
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

fn with_auth(op: ClientWireOp, user: &str, auth: AuthRequestProto) -> ClientWireRequestProto {
    ClientWireRequestProto {
        auth: Some(auth),
        ..request(op, user)
    }
}

pub fn to_peer(op: ClientWireOp, user: &str, peer: &str) -> ClientWireRequestProto {
    ClientWireRequestProto {
        peer_username: peer.to_string(),
        ..request(op, user)
    }
}

fn step(resp: ClientWireResponseProto) -> Result<AuthResponseProto, String> {
    if resp.ok {
        Ok(resp.auth.unwrap())
    } else {
        Err(resp.error_message)
    }
}

impl TestServer {
    pub fn keys_of(&self, user: &str) -> Arc<AccountKeys> {
        Arc::clone(&self.accounts.lock().unwrap()[user])
    }

    fn unlock(&self, keys: AccountKeys) {
        let name = keys.public().username.clone();
        self.accounts.lock().unwrap().insert(name, Arc::new(keys));
    }

    /// Регистрирует пользователя и возвращает его ключ восстановления.
    pub async fn register(&self, user: &str) -> String {
        let email = format!("{user}@mail.ru");
        self.try_register(user, &email).await.unwrap()
    }

    pub async fn try_register(&self, user: &str, email: &str) -> Result<String, String> {
        let recovery_key = new_recovery_key();
        let (password, first) = Enrollment::start(CredentialKind::Password, PASSWORD).unwrap();
        let (recovery, second) =
            Enrollment::start(CredentialKind::RecoveryKey, &recovery_key).unwrap();
        let started = AuthRequestProto {
            opaque_message: first,
            opaque_recovery_message: second,
            email: email.to_string(),
            ..AuthRequestProto::default()
        };
        let reply = self
            .proto(with_auth(ClientWireOp::StartRegister, user, started))
            .await;
        let reply = step(reply)?;

        let tenant = TenantId::from_slice(&reply.tenant_id).unwrap();
        let keys = AccountKeys::generate(tenant, user, clock());
        let password = password.finish(&keys, &reply.opaque_message).unwrap();
        let recovery = recovery
            .finish(&keys, &reply.opaque_recovery_message)
            .unwrap();
        let finished = AuthRequestProto {
            opaque_message: password.record,
            opaque_recovery_message: recovery.record,
            email: email.to_string(),
            display_name: user.to_uppercase(),
            public_keys: Some(keys.public().clone()),
            password_vault: Some(password.vault),
            recovery_vault: Some(recovery.vault),
            ..AuthRequestProto::default()
        };
        let done = self
            .proto(with_auth(ClientWireOp::FinishRegister, user, finished))
            .await;
        if !done.ok {
            return Err(done.error_message);
        }
        self.unlock(keys);
        Ok(recovery_key)
    }

    /// Первый шаг и доказательство для второго.
    pub async fn prove(
        &self,
        login: &str,
        kind: CredentialKind,
        secret: &str,
    ) -> Result<(UnlockedLogin, AuthRequestProto), String> {
        let (flow, message) = Login::start(kind, secret).unwrap();
        let started = AuthRequestProto {
            credential: kind as i32,
            opaque_message: message,
            ..AuthRequestProto::default()
        };
        let reply = self
            .proto(with_auth(ClientWireOp::StartLogin, login, started))
            .await;
        let reply = step(reply)?;
        let (unlocked, proof) = flow
            .finish(&reply.opaque_message)
            .map_err(|e| e.to_string())?;
        let finished = AuthRequestProto {
            credential: kind as i32,
            login_id: reply.login_id,
            opaque_message: proof,
            ..AuthRequestProto::default()
        };
        Ok((unlocked, finished))
    }

    /// Вход на новом устройстве: ключи берутся только из сейфа на сервере.
    pub async fn login(&self, login: &str, password: &str) -> Result<String, String> {
        let kind = CredentialKind::Password;
        let (unlocked, finish) = self.prove(login, kind, password).await?;
        let done = self
            .proto(with_auth(ClientWireOp::FinishLogin, login, finish))
            .await;
        if !done.ok {
            return Err(done.error_message);
        }
        self.unlock(open_vault(&unlocked, &done));
        Ok(done.username)
    }

    /// Последний шаг входа с произвольными заголовками.
    pub async fn login_reply(&self, user: &str, headers: &str) -> HttpReply {
        let kind = CredentialKind::Password;
        let (_, finish) = self.prove(user, kind, PASSWORD).await.unwrap();
        self.proto_with(headers, &with_auth(ClientWireOp::FinishLogin, user, finish))
            .await
    }

    /// Вход по ключу восстановления и новый пароль.
    pub async fn recover(&self, user: &str, key: &str, password: &str) -> Result<(), String> {
        let kind = CredentialKind::RecoveryKey;
        let (unlocked, finish) = self.prove(user, kind, key).await?;
        let done = self
            .proto(with_auth(ClientWireOp::FinishLogin, user, finish))
            .await;
        if !done.ok {
            return Err(done.error_message);
        }
        let keys = open_vault(&unlocked, &done);
        let ticket = done.auth.unwrap().login_id;

        let (enrollment, message) = Enrollment::start(CredentialKind::Password, password).unwrap();
        let started = AuthRequestProto {
            login_id: ticket.clone(),
            opaque_message: message,
            ..AuthRequestProto::default()
        };
        let op = ClientWireOp::StartPasswordReset;
        let reply = step(self.proto(with_auth(op, user, started)).await)?;
        let password = enrollment.finish(&keys, &reply.opaque_message).unwrap();
        let finished = AuthRequestProto {
            login_id: ticket,
            opaque_message: password.record,
            password_vault: Some(password.vault),
            ..AuthRequestProto::default()
        };
        let op = ClientWireOp::FinishPasswordReset;
        let done = self.proto(with_auth(op, user, finished)).await;
        if !done.ok {
            return Err(done.error_message);
        }
        self.unlock(keys);
        Ok(())
    }

    /// Загружает и открывает ключи чата.
    pub async fn chat(&self, user: &str, peer: &str) -> Chat {
        let op = ClientWireOp::FetchChatKeys;
        let resp = self.proto(to_peer(op, user, peer)).await;
        assert!(resp.ok, "{}", resp.error_message);
        let me = self.keys_of(user);
        let peer = resp.public_keys.unwrap();
        let keys = resp
            .chat_keys
            .iter()
            .map(|record| (record.epoch, open_chat_key(&me, &peer, record).unwrap()))
            .collect();
        Chat { me, peer, keys }
    }

    /// Чат, в котором уже есть ключ.
    pub async fn ready_chat(&self, user: &str, peer: &str) -> Chat {
        let chat = self.chat(user, peer).await;
        if !chat.keys.is_empty() {
            return chat;
        }
        let (record, _) = create_chat_key(&chat.me, &chat.peer, 1, clock()).unwrap();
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

fn open_vault(unlocked: &UnlockedLogin, done: &ClientWireResponseProto) -> AccountKeys {
    let public = done.public_keys.as_ref().unwrap();
    let vault = done.auth.as_ref().unwrap().vault.as_ref().unwrap();
    // Те же байты прошли бы через сеть и в браузере
    let public = PublicKeyBundle::decode(public.encode_to_vec().as_slice()).unwrap();
    unlocked.open_vault(&public, vault).unwrap()
}
