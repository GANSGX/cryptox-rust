//! Кража диска, перезапуск сервера и гонки записи.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::{AccountKeys, ChatKey, NewMessage, create_chat_key, open_message, seal_message};
use cryptox_proto::{
    ChannelId, ChatKeyProto, EncryptedEnvelope, EncryptedVaultBlob, MessageId,
    PersistedUserAccountProto, ReadReceiptWatermarkProto, TenantId, UserId,
};
use cryptox_storage::{
    EncryptedStorageEngine, HistoryRange, ServiceKey, StorageError, add_root_key,
    retire_other_root_keys,
};
use std::path::Path;
use tempfile::tempdir;

const NOW: u64 = 1_790_000_000_000;
const ROOT_KEY: [u8; 32] = [0x42; 32];
const SECRET: [u8; 16] = *b"opaque-setup-v1 ";

struct Chat {
    tenant: TenantId,
    channel: ChannelId,
    alice: AccountKeys,
    bob: AccountKeys,
    record: ChatKeyProto,
    key: ChatKey,
}

fn chat() -> Chat {
    let tenant = TenantId::new_v7();
    let alice = AccountKeys::generate(tenant, "alice_top_secret", NOW);
    let bob = AccountKeys::generate(tenant, "bob", NOW);
    let (record, key) = create_chat_key(&alice, bob.public(), 1, NOW).unwrap();
    Chat {
        tenant,
        channel: ChannelId::from_slice(&record.channel_id).unwrap(),
        alice,
        bob,
        record,
        key,
    }
}

impl Chat {
    fn message(&self, text: &str, at_ms: u64) -> EncryptedEnvelope {
        self.edit(text, None, at_ms)
    }

    fn edit(&self, text: &str, old: Option<&EncryptedEnvelope>, at_ms: u64) -> EncryptedEnvelope {
        let message = NewMessage {
            payload: text.as_bytes(),
            media_ids: Vec::new(),
        };
        seal_message(&self.alice, &self.key, message, old, at_ms).unwrap()
    }

    fn read(&self, envelope: &EncryptedEnvelope) -> String {
        let raw = open_message(&self.alice, self.bob.public(), &self.key, envelope).unwrap();
        String::from_utf8(raw).unwrap()
    }
}

fn open(path: &Path, key: [u8; 32]) -> EncryptedStorageEngine {
    EncryptedStorageEngine::open_or_create(path, &key, 1024).unwrap()
}

#[test]
fn stolen_disk_shows_no_names_and_no_text() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("disk.redb");
    let c = chat();
    let text = "LAUNCH_CODE_2026_DO_NOT_LEAK";
    let account = PersistedUserAccountProto {
        tenant_id: c.tenant.to_vec(),
        username: "alice_top_secret".to_string(),
        display_name: "Alice SuperConfidential".to_string(),
        ..PersistedUserAccountProto::default()
    };
    let service = ServiceKey::new([0x33; 32]);
    {
        let engine = open(&path, ROOT_KEY);
        engine.put_user_account(&account).unwrap();
        engine
            .put_server_secret(c.tenant, SECRET, &service, b"SERVER_LOGIN_SECRET")
            .unwrap();
        engine
            .commit_messages_batch(&[c.message(text, NOW)])
            .unwrap();
    }
    let disk = std::fs::read(&path).unwrap();
    for secret in [
        "alice_top_secret",
        "Alice SuperConfidential",
        "SERVER_LOGIN_SECRET",
        text,
    ] {
        let is_visible = disk.windows(secret.len()).any(|w| w == secret.as_bytes());
        assert!(!is_visible, "{secret}");
    }

    // Чужой ключ базу не открывает
    let thief = EncryptedStorageEngine::open_or_create(&path, &[0x99; 32], 1024);
    assert!(matches!(thief, Err(StorageError::WrongRootKey)));

    // Базы вместе с ее ключом мало, чтобы получить секрет входа
    let engine = open(&path, ROOT_KEY);
    let read = |key: &ServiceKey| engine.get_server_secret(c.tenant, SECRET, key);
    let wrong = ServiceKey::new(ROOT_KEY);
    assert!(matches!(read(&wrong), Err(StorageError::WrongServiceKey)));
    assert_eq!(**read(&service).unwrap().unwrap(), *b"SERVER_LOGIN_SECRET");
}

#[test]
fn root_key_is_replaced_without_losing_data() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("rotate.redb");
    let c = chat();
    let next = [0x77; 32];
    let texts = |key| {
        let page = open(&path, key).fetch_channel_history_from_disk(c.tenant, c.channel, None, 10);
        page.unwrap().envelopes.len()
    };
    open(&path, ROOT_KEY)
        .commit_messages_batch(&[c.message("до замены", NOW)])
        .unwrap();

    assert!(matches!(
        add_root_key(&path, &[1; 32], &next),
        Err(StorageError::WrongRootKey)
    ));
    add_root_key(&path, &ROOT_KEY, &next).unwrap();
    assert_eq!((texts(ROOT_KEY), texts(next)), (1, 1));
    retire_other_root_keys(&path, &next).unwrap();
    assert_eq!(texts(next), 1);
    let old = EncryptedStorageEngine::open_or_create(&path, &ROOT_KEY, 1024);
    assert!(matches!(old, Err(StorageError::WrongRootKey)));
}

#[test]
fn history_survives_restart_and_pages_backwards() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("history.redb");
    let c = chat();
    let reader = UserId::from_slice(&c.bob.public().user_id).unwrap();
    {
        let engine = open(&path, ROOT_KEY);
        let batch: Vec<_> = (1..=15)
            .map(|n| c.message(&format!("#{n}"), NOW + n * 1000))
            .collect();
        assert_eq!(engine.commit_messages_batch(&batch).unwrap(), 15);
        engine
            .flush_watermarks_batch(&[ReadReceiptWatermarkProto {
                tenant_id: c.tenant.to_vec(),
                channel_id: c.channel.to_vec(),
                user_id: reader.to_vec(),
                last_read_message_id: batch[14].message_id.clone(),
                updated_at_ms: 77,
            }])
            .unwrap();
    }
    let engine = open(&path, ROOT_KEY);
    let mut cursor = None;
    let mut seen = Vec::new();
    loop {
        let page = engine
            .fetch_channel_history_from_disk(c.tenant, c.channel, cursor, 6)
            .unwrap();
        let texts: Vec<_> = page.envelopes.iter().map(|env| c.read(env)).collect();
        seen.splice(0..0, texts);
        if !page.has_more {
            break;
        }
        cursor = Some(MessageId::from_slice(&page.next_before_cursor).unwrap());
    }
    let expected: Vec<_> = (1..=15).map(|n| format!("#{n}")).collect();
    assert_eq!(seen, expected);

    let day = HistoryRange {
        from_ms: NOW + 3000,
        to_ms: NOW + 5000,
        before: None,
    };
    let page = engine
        .fetch_channel_range_from_disk(c.tenant, c.channel, day, 100)
        .unwrap();
    let texts: Vec<_> = page.envelopes.iter().map(|env| c.read(env)).collect();
    assert_eq!(texts, ["#3", "#4", "#5"]);

    let mark = engine
        .get_read_watermark(c.tenant, c.channel, reader)
        .unwrap()
        .unwrap();
    assert_eq!(mark.updated_at_ms, 77);
}

#[test]
fn messages_change_only_through_the_next_revision() {
    let dir = tempdir().unwrap();
    let engine = open(&dir.path().join("edit.redb"), ROOT_KEY);
    let c = chat();
    let first = c.message("первый", NOW);
    engine
        .commit_messages_batch(std::slice::from_ref(&first))
        .unwrap();

    // Повторная отправка с тем же номером не подменяет текст
    let mut same_id = c.edit("подмена", Some(&first), NOW);
    assert_eq!(
        engine
            .commit_messages_batch(std::slice::from_ref(&same_id))
            .unwrap(),
        0
    );
    let id = MessageId::from_slice(&first.message_id).unwrap();
    let saved = || engine.get_message(c.tenant, c.channel, id).unwrap();
    assert_eq!(saved().as_ref(), Some(&first));

    same_id.revision = 2;
    assert!(!engine.replace_message(&same_id).unwrap());
    let edited = c.edit("исправлено", Some(&first), NOW);
    assert!(engine.replace_message(&edited).unwrap());
    assert!(!engine.replace_message(&edited).unwrap());
    assert_eq!(saved(), Some(edited.clone()));

    // Удаленное сообщение правкой не вернуть
    assert!(
        engine
            .delete_message_from_disk(c.tenant, c.channel, id)
            .unwrap()
    );
    let late = c.edit("поздно", Some(&edited), NOW);
    assert!(!engine.replace_message(&late).unwrap());
    assert_eq!(saved(), None);
}

#[test]
fn only_one_chat_key_wins_and_numbers_have_no_gaps() {
    let dir = tempdir().unwrap();
    let engine = open(&dir.path().join("keys.redb"), ROOT_KEY);
    let c = chat();
    let (rival, _) = create_chat_key(&c.bob, c.alice.public(), 1, NOW).unwrap();
    assert_eq!(engine.append_chat_key(&c.record).unwrap(), c.record);
    assert_eq!(engine.append_chat_key(&rival).unwrap(), c.record);

    let (third, _) = create_chat_key(&c.bob, c.alice.public(), 3, NOW).unwrap();
    assert!(engine.append_chat_key(&third).is_err());
    let (second, _) = create_chat_key(&c.bob, c.alice.public(), 2, NOW).unwrap();
    engine.append_chat_key(&second).unwrap();

    let all = engine.fetch_chat_keys(c.tenant, c.channel, 0, 10).unwrap();
    assert_eq!(all, (vec![c.record.clone(), second.clone()], false));
    let (page, has_more) = engine.fetch_chat_keys(c.tenant, c.channel, 0, 1).unwrap();
    assert_eq!((page.len(), has_more), (1, true));
    assert_eq!(
        engine.get_chat_key(c.tenant, c.channel, 2).unwrap(),
        Some(second)
    );
    assert_eq!(engine.get_chat_key(c.tenant, c.channel, 9).unwrap(), None);
}

#[test]
fn private_data_is_not_lost_when_two_devices_write() {
    let dir = tempdir().unwrap();
    let engine = open(&dir.path().join("private.redb"), ROOT_KEY);
    let (tenant, user) = (TenantId::new_v7(), UserId::new_v7());
    let blob = |version, payload: u8| EncryptedVaultBlob {
        tenant_id: tenant.to_vec(),
        user_id: user.to_vec(),
        vault_version: version,
        nonce: vec![0; 24],
        encrypted_payload: vec![payload; 32],
    };
    assert_eq!(engine.get_private_data(tenant, user).unwrap(), None);
    assert!(engine.store_private_data(&blob(2, 0)).is_err());
    engine.store_private_data(&blob(1, 1)).unwrap();
    assert_eq!(engine.store_private_data(&blob(1, 2)).unwrap(), blob(1, 1));
    engine.store_private_data(&blob(2, 3)).unwrap();
    assert_eq!(
        engine.get_private_data(tenant, user).unwrap(),
        Some(blob(2, 3))
    );
}

#[test]
fn media_chunk_cache_keeps_accepting_chunks_after_it_is_full() {
    let dir = tempdir().unwrap();
    let engine = open(&dir.path().join("media.redb"), [7; 32]);
    let tenant = TenantId::new_v7();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for idx in 0..2_060u32 {
            engine
                .put_voice_chunk(tenant, [9; 16], idx, &idx.to_le_bytes())
                .unwrap();
            let _ = tx.send(None);
        }
        let _ = tx.send(
            engine
                .fetch_voice_chunks_range(tenant, [9; 16], 2_050, 32)
                .ok(),
        );
    });
    // Зависание проявляется тишиной в канале, поэтому ждем каждый фрагмент отдельно
    let (chunks, has_more) = loop {
        let step = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        if let Some(found) = step {
            break found;
        }
    };
    assert_eq!(chunks.len(), 10);
    assert!(!has_more);
}
