//! Файлы, скрытые сообщения и списки чатов.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::{AccountKeys, ChatKey, NewMessage, create_chat_key, seal_message};
use cryptox_proto::{ChannelId, EncryptedEnvelope, MessageId, TenantId, UserId};
use cryptox_storage::{ChunkOutcome, EncryptedStorageEngine, MediaId, NewChunk};
use std::path::Path;
use tempfile::tempdir;

const NOW: u64 = 1_790_000_000_000;
const LIMIT: u64 = 10_000;

fn open(path: &Path) -> EncryptedStorageEngine {
    EncryptedStorageEngine::open_or_create(path, &[7; 32], 64).unwrap()
}

struct Chat {
    tenant: TenantId,
    channel: ChannelId,
    alice: AccountKeys,
    bob: AccountKeys,
    key: ChatKey,
}

fn chat() -> Chat {
    let tenant = TenantId::new_v7();
    let alice = AccountKeys::generate(tenant, "alice", NOW).unwrap();
    let bob = AccountKeys::generate(tenant, "bob", NOW).unwrap();
    let (record, key) = create_chat_key(&alice, bob.public(), 1, NOW).unwrap();
    Chat {
        tenant,
        channel: ChannelId::from_slice(&record.channel_id).unwrap(),
        alice,
        bob,
        key,
    }
}

fn user(keys: &AccountKeys) -> UserId {
    UserId::from_slice(&keys.public().user_id).unwrap()
}

impl Chat {
    fn message(&self, from: &AccountKeys, files: &[MediaId]) -> EncryptedEnvelope {
        let message = NewMessage {
            payload: b"text",
            media_ids: files.iter().map(|id| id.to_vec()).collect(),
        };
        seal_message(from, &self.key, message, None, NOW).unwrap()
    }

    fn put(
        &self,
        engine: &EncryptedStorageEngine,
        owner: &AccountKeys,
        media_id: MediaId,
        index: u32,
        data: &[u8],
    ) -> ChunkOutcome {
        let chunk = NewChunk {
            media_id,
            index,
            data,
            owner: user(owner),
            now_ms: NOW,
            max_media_bytes: LIMIT,
        };
        engine.put_media_chunk(self.tenant, &chunk).unwrap()
    }
}

fn message_id(env: &EncryptedEnvelope) -> MessageId {
    MessageId::from_slice(&env.message_id).unwrap()
}

fn size_of(outcome: ChunkOutcome) -> (u64, u64) {
    match outcome {
        ChunkOutcome::Saved { before, after } => (before, after),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_file_belongs_to_its_owner_and_lives_as_long_as_its_message() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("files.redb");
    let engine = open(&path);
    let c = chat();
    let (file, other) = ([1; 16], [2; 16]);

    let (before, one) = size_of(c.put(&engine, &c.alice, file, 0, &[5; 100]));
    assert_eq!(before, 0);
    let (_, two) = size_of(c.put(&engine, &c.alice, file, 1, &[6; 100]));
    assert_eq!(two, one * 2);
    // Повтор фрагмента места не прибавляет
    assert_eq!(
        size_of(c.put(&engine, &c.alice, file, 1, &[7; 100])),
        (two, two)
    );
    assert_eq!(
        c.put(&engine, &c.alice, file, 2, &vec![0; 10_000]),
        ChunkOutcome::TooLarge
    );
    assert_eq!(
        c.put(&engine, &c.bob, file, 0, b"evil"),
        ChunkOutcome::Taken
    );
    assert_eq!(
        engine.discard_media(c.tenant, file, user(&c.bob)).unwrap(),
        None
    );

    // Чужой или отсутствующий файл: не записывается ни сообщение, ни отметка на своем файле
    size_of(c.put(&engine, &c.bob, other, 0, b"bob"));
    for files in [[file, other], [file, [9; 16]]] {
        let bad = c.message(&c.alice, &files);
        assert_eq!(engine.commit_messages_batch(&[bad]).unwrap(), 0);
        assert!(
            !engine
                .get_media(c.tenant, file)
                .unwrap()
                .unwrap()
                .is_attached
        );
    }

    let good = c.message(&c.alice, &[file]);
    let twice = c.message(&c.alice, &[file]);
    let added = engine.commit_messages_batch(&[good.clone(), twice]);
    assert_eq!(added.unwrap(), 1, "файл достается одному сообщению");
    assert_eq!(
        c.put(&engine, &c.alice, file, 0, b"late"),
        ChunkOutcome::Taken
    );
    assert_eq!(
        engine
            .discard_media(c.tenant, file, user(&c.alice))
            .unwrap(),
        None
    );
    drop(engine);

    let engine = open(&path);
    let saved = engine.load_all_media(c.tenant).unwrap();
    assert_eq!(saved.len(), 2);
    assert_eq!(
        (saved[0].0, saved[0].1.bytes, saved[0].1.is_attached),
        (file, two, true)
    );
    let read = |start| engine.fetch_media_chunks(c.tenant, file, start, 1).unwrap();
    assert_eq!(read(0), (vec![vec![5; 100]], true));
    assert_eq!(read(1), (vec![vec![7; 100]], false));

    let removed = engine.delete_message(c.tenant, c.channel, message_id(&good));
    assert_eq!(removed.unwrap().unwrap()[0].bytes, two);
    assert_eq!(read(0), (Vec::new(), false));
    assert_eq!(engine.get_media(c.tenant, file).unwrap(), None);
    let again = engine.delete_message(c.tenant, c.channel, message_id(&good));
    assert_eq!(again.unwrap(), None);

    assert!(
        engine
            .discard_media(c.tenant, other, user(&c.bob))
            .unwrap()
            .is_some()
    );
    assert!(engine.load_all_media(c.tenant).unwrap().is_empty());
}

#[test]
fn hidden_messages_and_chat_lists_are_personal_and_survive_a_restart() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("lists.redb");
    let engine = open(&path);
    let c = chat();
    let (alice, bob) = (user(&c.alice), user(&c.bob));
    let messages: Vec<_> = (0..3).map(|_| c.message(&c.alice, &[])).collect();
    engine.commit_messages_batch(&messages).unwrap();
    let mut ids: Vec<_> = messages.iter().map(message_id).collect();
    ids.sort_by_key(|id| *id.as_bytes());
    for id in &ids[..2] {
        engine.hide_message(c.tenant, c.channel, *id, bob).unwrap();
    }
    let carol = UserId::from_slice(&[0xCA; 16]).unwrap();
    engine.put_chat(c.tenant, alice, bob).unwrap();
    engine.put_chat(c.tenant, bob, alice).unwrap();
    engine.put_chat(c.tenant, alice, carol).unwrap();
    drop(engine);

    let engine = open(&path);
    let hidden = |range, who| {
        engine
            .hidden_messages(c.tenant, c.channel, range, who)
            .unwrap()
            .len()
    };
    assert_eq!(hidden((ids[0], ids[2]), bob), 2);
    assert_eq!(hidden((ids[1], ids[2]), bob), 1);
    assert_eq!(hidden((ids[0], ids[2]), alice), 0);
    engine.delete_message(c.tenant, c.channel, ids[0]).unwrap();
    assert_eq!(hidden((ids[0], ids[2]), bob), 1);

    let mut chats = engine.load_all_chats(c.tenant).unwrap();
    chats.retain(|chat| chat.has_written);
    chats.sort_by_key(|chat| (chat.owner == bob, chat.partner == carol));
    let pairs: Vec<_> = chats.iter().map(|c| (c.owner, c.partner)).collect();
    // Кэрол писали, но сама она не отвечала
    assert_eq!(pairs, [(alice, bob), (alice, carol), (bob, alice)]);
    assert_eq!(engine.load_all_chats(c.tenant).unwrap().len(), 4);
    assert!(
        engine
            .load_all_chats(TenantId::new_v7())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn chunk_cache_keeps_accepting_chunks_after_it_is_full() {
    let dir = tempdir().unwrap();
    let engine = open(&dir.path().join("media.redb"));
    let (tenant, owner) = (TenantId::new_v7(), UserId::new_v7());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for index in 0..2_060u32 {
            let chunk = NewChunk {
                media_id: [9; 16],
                index,
                data: &index.to_le_bytes(),
                owner,
                now_ms: NOW,
                max_media_bytes: u64::MAX,
            };
            engine.put_media_chunk(tenant, &chunk).unwrap();
            let _ = tx.send(None);
        }
        let _ = tx.send(engine.fetch_media_chunks(tenant, [9; 16], 2_050, 32).ok());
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
