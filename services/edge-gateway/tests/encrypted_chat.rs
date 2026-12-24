//! Переписка: сервер хранит ее, но не читает и не может подделать.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{
    TestServer,
    device::{PASSWORD, clock, to_peer},
    request, start, start_at,
};
use cryptox_e2ee::{create_chat_key, open_private_data, seal_private_data};
use cryptox_proto::{ChatKeyProto, ClientWireOp, ClientWireRequestProto, EncryptedEnvelope};

async fn pair() -> TestServer {
    let srv = start().await;
    for user in ["anna", "boris", "mallory"] {
        srv.register(user).await;
    }
    srv
}

fn texts(shown: &[common::device::Shown]) -> Vec<&str> {
    shown.iter().map(|m| m.text.as_str()).collect()
}

#[tokio::test]
async fn both_sides_and_a_new_device_read_everything_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("chat.redb");
    let srv = start_at(&db).await;
    srv.register("anna").await;
    srv.register("boris").await;
    srv.send("anna", "boris", "Секретный план").await;
    srv.send("boris", "anna", "Принято").await;
    let sent = srv.sent.lock().unwrap().clone();
    for text in ["Секретный план", "Принято"] {
        let bytes = text.as_bytes();
        assert!(!sent.windows(bytes.len()).any(|part| part == bytes));
    }
    srv.stop().await;

    // После перезапуска устройства пустые: ключи приходят из сейфа на сервере
    let srv = start_at(&db).await;
    srv.login("anna", PASSWORD).await.unwrap();
    srv.login("boris@mail.ru", PASSWORD).await.unwrap();
    srv.send("anna", "boris", "Снова здесь").await;
    let expected = ["Секретный план", "Принято", "Снова здесь"];
    assert_eq!(texts(&srv.history("anna", "boris").await), expected);
    assert_eq!(texts(&srv.history("boris", "anna").await), expected);
}

#[tokio::test]
async fn edit_and_delete_belong_to_the_author() {
    let srv = pair().await;
    for text in ["один", "два", "три"] {
        srv.send("anna", "boris", text).await;
    }
    let all = srv.history("boris", "anna").await;
    let first = &all[0].envelope;

    // Чужую правку не принимает ни подпись, ни сервер
    let chat = srv.chat("boris", "anna").await;
    let mut forged = chat.seal("подделка", Vec::new(), None, clock());
    forged.message_id.clone_from(&first.message_id);
    forged.revision = 1;
    let edit = |user: &str, peer: &str, envelope: EncryptedEnvelope| {
        srv.proto(ClientWireRequestProto {
            envelope: Some(envelope),
            ..to_peer(ClientWireOp::EditChatMessage, user, peer)
        })
    };
    assert!(!edit("boris", "anna", forged).await.ok);

    assert!(srv.edit("anna", "boris", first, "ОДИН").await);
    // Вторая правка поверх устаревшей версии отклоняется
    assert!(!srv.edit("anna", "boris", first, "устарело").await);
    // Повтор старой версии не откатывает правку
    assert!(!edit("anna", "boris", first.clone()).await.ok);
    let _ = srv.send_envelope("anna", "boris", first.clone()).await;
    let now = srv.history("boris", "anna").await;
    assert_eq!(texts(&now), ["ОДИН", "два", "три"]);
    assert_eq!(now[0].envelope.revision, 1);

    // У себя и у всех
    assert!(srv.delete("boris", "anna", &all[1].id, false).await);
    assert_eq!(texts(&srv.history("boris", "anna").await), ["ОДИН", "три"]);
    assert_eq!(srv.history("anna", "boris").await.len(), 3);
    assert!(srv.delete("anna", "boris", &all[2].id, true).await);
    assert_eq!(texts(&srv.history("boris", "anna").await), ["ОДИН"]);
    assert!(!srv.delete("mallory", "boris", &all[0].id, true).await);
}

#[tokio::test]
async fn forged_misplaced_and_late_messages_are_rejected() {
    let srv = pair().await;
    let chat = srv.ready_chat("anna", "boris").await;
    let other = srv.ready_chat("anna", "mallory").await;
    let good = chat.seal("настоящее", Vec::new(), None, clock());
    assert!(srv.send_envelope("anna", "boris", good.clone()).await.ok);
    // Повтор после обрыва связи не создает второе сообщение
    assert!(srv.send_envelope("anna", "boris", good.clone()).await.ok);

    let minute = 60_000;
    let tampered: [fn(&mut EncryptedEnvelope); 4] = [
        |e| e.ciphertext[0] ^= 1,
        |e| e.ed25519_signature[0] ^= 1,
        |e| e.key_epoch = 7,
        |e| e.media_ids.push(vec![1; 16]),
    ];
    let mut bad: Vec<_> = tampered
        .iter()
        .map(|change| {
            let mut envelope = chat.seal("подделка", Vec::new(), None, clock());
            change(&mut envelope);
            envelope
        })
        .collect();
    bad.push(chat.seal("из прошлого", Vec::new(), None, clock() - 10 * minute));
    bad.push(chat.seal("из будущего", Vec::new(), None, clock() + 10 * minute));
    bad.push(chat.seal("чужой файл", vec![vec![9; 16]], None, clock()));
    bad.push(other.seal("другой чат", Vec::new(), None, clock()));
    for (n, envelope) in bad.into_iter().enumerate() {
        let resp = srv.send_envelope("anna", "boris", envelope).await;
        assert!(!resp.ok, "случай {n}");
    }
    // Боб не может отправить конверт Анны от своего имени
    assert!(!srv.send_envelope("boris", "anna", good).await.ok);
    assert_eq!(texts(&srv.history("boris", "anna").await), ["настоящее"]);
}

#[tokio::test]
async fn chat_keys_are_accepted_only_from_members_and_in_order() {
    let srv = pair().await;
    let chat = srv.chat("anna", "boris").await;
    let publish = |user: &str, peer: &str, record: ChatKeyProto| {
        srv.proto(ClientWireRequestProto {
            chat_key: Some(record),
            ..to_peer(ClientWireOp::PublishChatKey, user, peer)
        })
    };
    let new_key = |epoch, now| {
        create_chat_key(&chat.me, chat.peer.current(), epoch, now)
            .unwrap()
            .0
    };

    assert!(
        !publish("anna", "boris", new_key(2, clock())).await.ok,
        "пропуск"
    );
    let old = new_key(1, clock() - 3_600_000);
    assert!(!publish("anna", "boris", old).await.ok, "чужое время");
    let mut broken = new_key(1, clock());
    broken.signature[0] ^= 1;
    assert!(!publish("anna", "boris", broken).await.ok);

    let first = new_key(1, clock());
    // Посторонний не может вставить ключ в чат и выдать себя за участника
    assert!(!publish("mallory", "boris", first.clone()).await.ok);
    assert!(!publish("boris", "anna", first.clone()).await.ok);
    assert!(publish("anna", "boris", first.clone()).await.ok);

    // Собеседник опоздал с тем же номером и получает действующий ключ
    let theirs = srv.chat("boris", "anna").await;
    let late = create_chat_key(&theirs.me, theirs.peer.current(), 1, clock())
        .unwrap()
        .0;
    let resp = publish("boris", "anna", late).await;
    assert_eq!(resp.chat_keys, [first]);

    // Менять ключ раз за разом нельзя ни одному, ни вдвоем по очереди
    assert!(!publish("anna", "boris", new_key(2, clock())).await.ok);
    let second = create_chat_key(&theirs.me, theirs.peer.current(), 2, clock())
        .unwrap()
        .0;
    assert!(!publish("boris", "anna", second).await.ok);
    assert_eq!(srv.chat("anna", "boris").await.keys.latest_epoch(), 1);
}

#[tokio::test]
async fn private_data_is_opaque_and_devices_do_not_overwrite_each_other() {
    let srv = pair().await;
    let anna = srv.keys_of("anna");
    let store = |user: &str, version, data: &[u8]| {
        srv.proto(ClientWireRequestProto {
            private_data: Some(seal_private_data(&anna, version, data).unwrap()),
            ..request(ClientWireOp::StorePrivateData, user)
        })
    };
    // Первая версия появилась вместе с аккаунтом
    assert!(store("anna", 2, b"phone").await.ok);
    // Ноутбук не знал о версии 2 и получает ее в ответ
    let conflict = store("anna", 2, b"laptop").await;
    let current = open_private_data(&anna, &conflict.private_data.unwrap()).unwrap();
    assert_eq!(current.as_slice(), b"phone");
    assert!(store("anna", 3, b"merged").await.ok);
    assert!(!store("boris", 4, b"evil").await.ok);

    let fetch = request(ClientWireOp::FetchPrivateData, "anna");
    let blob = srv.proto(fetch).await.private_data.unwrap();
    assert_eq!(
        open_private_data(&anna, &blob).unwrap().as_slice(),
        b"merged"
    );
    let boris = request(ClientWireOp::FetchPrivateData, "boris");
    let theirs = srv.proto(boris).await.private_data.unwrap();
    assert_ne!(theirs.user_id, blob.user_id);
}
