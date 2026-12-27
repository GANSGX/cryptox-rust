//! Открытый журнал ключей и смена ключей после взлома, через настоящий сервер.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{
    TestServer,
    accounts::{first_private_data, open_vault},
    device::{PASSWORD, clock, to_peer},
    request, start, start_at,
};
use cryptox_e2ee::{
    KeyChain, NewMessage, create_chat_key, first_private_version, open_private_data, seal_message,
    seal_private_data,
};
use cryptox_keylog::{KeyLogWatcher, Subject};
use cryptox_proto::{ClientWireOp, ClientWireRequestProto, CredentialKind, PublicKeyBundle};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const NEW_PASSWORD: &str = "OtherPass#806";

/// Спрашивает журнал о человеке и проверяет ответ так же, как приложение.
async fn check(srv: &TestServer, watcher: &mut KeyLogWatcher, me: &str, about: &str) -> KeyChain {
    let resp = srv
        .proto(ClientWireRequestProto {
            known_log: Some(watcher.known()),
            ..to_peer(ClientWireOp::FetchKeyLog, me, about)
        })
        .await;
    assert!(resp.ok, "{}", resp.error_message);
    let chain = KeyChain::verify(&resp.public_keys.unwrap()).unwrap();
    let versions: Vec<PublicKeyBundle> = chain.versions().cloned().collect();
    let subject = if me == about {
        Subject::Owner(&versions)
    } else {
        Subject::Peer(chain.current())
    };
    watcher
        .check(&subject, &resp.key_log.unwrap(), clock())
        .unwrap();
    chain
}

#[tokio::test]
async fn devices_verify_everyone_through_the_log_across_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.redb");
    let srv = start_at(&db).await;
    let recovery_key = srv.register("anna").await;
    srv.register("boris").await;
    let (mut anna, mut boris) = (KeyLogWatcher::default(), KeyLogWatcher::default());
    check(&srv, &mut anna, "anna", "boris").await;
    check(&srv, &mut boris, "boris", "anna").await;
    srv.stop().await;

    let srv = start_at(&db).await;
    srv.login("boris", PASSWORD).await.unwrap();
    srv.recover("anna", &recovery_key, NEW_PASSWORD)
        .await
        .unwrap();
    srv.register("vera").await;
    let own = check(&srv, &mut anna, "anna", "anna").await;
    assert_eq!(own.versions().count(), 2);
    assert_eq!(check(&srv, &mut boris, "boris", "anna").await, own);

    // Сверка журналов собеседников
    let theirs = boris.view();
    srv.register("gleb").await;
    let resp = srv
        .proto(ClientWireRequestProto {
            known_log: Some(anna.known()),
            peer_log_size: theirs.size,
            ..request(ClientWireOp::FetchKeyLog, "anna")
        })
        .await;
    anna.compare(&theirs, &resp.key_log.unwrap(), clock())
        .unwrap();

    let audit = |log_epoch| {
        srv.proto(ClientWireRequestProto {
            log_epoch,
            ..request(ClientWireOp::AuditKeyLog, "anna")
        })
    };
    for epoch in 0..anna.view().size - 1 {
        let step = audit(epoch).await.key_log_audit.unwrap();
        assert_eq!(anna.check_audit(epoch, &step), Ok(anna.view()));
    }
    assert!(!audit(1_000).await.ok);
    let nobody = to_peer(ClientWireOp::FetchKeyLog, "anna", "nobody");
    assert!(!srv.proto(nobody).await.ok);
}

#[tokio::test]
async fn after_recovery_the_thief_can_neither_read_nor_write() {
    let srv = start().await;
    let recovery_key = srv.register("anna").await;
    srv.register("boris").await;
    srv.send("anna", "boris", "до взлома").await;
    // Вор получил пароль, а с ним главный секрет и все ключи чатов
    srv.login("anna", PASSWORD).await.unwrap();
    let thief = srv.keys_of("anna");
    let stolen = srv.chat("anna", "boris").await;
    let boris_before = srv.chat("boris", "anna").await;

    srv.recover("anna", &recovery_key, NEW_PASSWORD)
        .await
        .unwrap();
    assert!(srv.login("anna", PASSWORD).await.is_err());

    // Борис еще не знает о смене ключей: сервер просит его обновить их
    let late = boris_before.seal("на старый ключ", Vec::new(), None, clock());
    let resp = srv.send_envelope("boris", "anna", late).await;
    assert!(!resp.ok && resp.keys_outdated);
    // Старый ключ чата не примет сервер, даже если вор как-то сохранил сессию
    let message = NewMessage {
        payload: b"evil",
        media_ids: Vec::new(),
    };
    let key = stolen.keys.get(1).unwrap();
    let forged = seal_message(&thief, key, message, None, clock()).unwrap();
    let resp = srv.send_envelope("anna", "boris", forged).await;
    assert!(!resp.ok && resp.keys_outdated);
    let (record, _) = create_chat_key(&thief, stolen.peer.current(), 2, clock()).unwrap();
    let resp = srv
        .proto(ClientWireRequestProto {
            chat_key: Some(record),
            ..to_peer(ClientWireOp::PublishChatKey, "anna", "boris")
        })
        .await;
    assert!(!resp.ok && resp.keys_outdated);

    // Настоящая переписка продолжается сразу, прежняя история на месте
    srv.send("boris", "anna", "после").await;
    srv.send("anna", "boris", "я вернулась").await;
    let texts: Vec<_> = srv.history("anna", "boris").await;
    let texts: Vec<_> = texts.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, ["до взлома", "после", "я вернулась"]);
    let fresh = srv.chat("boris", "anna").await;
    let current = fresh.keys.latest_epoch();
    assert_eq!(current, 2);
    let mut old_ring = cryptox_e2ee::ChatKeyRing::default();
    let records = srv
        .proto(to_peer(ClientWireOp::FetchChatKeys, "boris", "anna"))
        .await
        .chat_keys;
    assert!(old_ring.add(&thief, &stolen.peer, &records[1]).is_err());
}

#[tokio::test]
async fn keys_are_replaced_only_with_the_owners_signature() {
    let srv = start().await;
    let recovery_key = srv.register("anna").await;
    srv.register("boris").await;
    let kind = CredentialKind::RecoveryKey;
    let ticket = async || {
        let (unlocked, finish) = srv.prove("anna", kind, &recovery_key).await.unwrap();
        let done = srv
            .proto(ClientWireRequestProto {
                auth: Some(finish),
                ..request(ClientWireOp::FinishLogin, "anna")
            })
            .await;
        let keys = open_vault(&unlocked, &done);
        (keys, done.auth.unwrap().login_id)
    };
    let finish = |auth, private_data| {
        srv.proto(ClientWireRequestProto {
            auth: Some(auth),
            private_data,
            ..request(ClientWireOp::FinishPasswordReset, "anna")
        })
    };
    let boris = srv.keys_of("boris").rotate().unwrap();
    for case in 0..6 {
        let (keys, login_id) = ticket().await;
        let next = keys.rotate().unwrap();
        let mut auth = srv
            .prepare_reset("anna", &next, &recovery_key, NEW_PASSWORD, login_id)
            .await
            .unwrap();
        let mut private_data = Some(first_private_data(&next));
        match case {
            0 => auth.public_keys = Some(boris.public().clone()),
            1 => auth.public_keys.as_mut().unwrap().handover_signature[0] ^= 1,
            2 => auth.previous_master = None,
            3 => private_data = None,
            4 => private_data = Some(first_private_data(&keys)),
            _ => auth.public_keys = Some(next.rotate().unwrap().public().clone()),
        }
        assert!(!finish(auth, private_data).await.ok, "случай {case}");
    }
    // Неудачные попытки ничего не испортили
    srv.login("anna", PASSWORD).await.unwrap();
    assert_eq!(srv.keys_of("anna").public().key_version, 1);
    for version in 2..4 {
        srv.recover("anna", &recovery_key, NEW_PASSWORD)
            .await
            .unwrap();
        srv.login("anna", NEW_PASSWORD).await.unwrap();
        assert_eq!(srv.keys_of("anna").public().key_version, version);
    }
}

/// Вор с паролем испортил личные данные. После сброса пароля их больше нет, а запоздалая запись
/// со старого устройства новые не затрет.
#[tokio::test]
async fn recovery_replaces_private_data_the_thief_could_spoil() {
    let srv = start().await;
    let recovery_key = srv.register("anna").await;
    srv.login("anna", PASSWORD).await.unwrap();
    let thief = srv.keys_of("anna");
    let store = |blob| {
        srv.proto(ClientWireRequestProto {
            private_data: Some(blob),
            ..request(ClientWireOp::StorePrivateData, "anna")
        })
    };
    let poison = |version| seal_private_data(&thief, version, b"wrong pins").unwrap();
    assert!(store(poison(2)).await.ok);

    srv.recover("anna", &recovery_key, NEW_PASSWORD)
        .await
        .unwrap();
    for user_password in [None, Some(NEW_PASSWORD)] {
        if let Some(password) = user_password {
            srv.login("anna", password).await.unwrap();
        }
        let resp = srv
            .proto(request(ClientWireOp::FetchPrivateData, "anna"))
            .await;
        let blob = resp.private_data.unwrap();
        let data = open_private_data(&srv.keys_of("anna"), &blob).unwrap();
        assert!(data.is_empty());
    }
    let kept = store(poison(3)).await.private_data.unwrap();
    assert!(open_private_data(&srv.keys_of("anna"), &kept).is_ok());
}

/// Вор пишет в личные данные без остановки, пока хозяин сбрасывает пароль. Новые данные остаются
/// целыми, иначе хозяин их не откроет.
#[tokio::test(flavor = "multi_thread")]
async fn a_thief_cannot_spoil_private_data_during_the_reset() {
    let srv = Arc::new(start().await);
    let owners = (0..12).map(|n| {
        let srv = Arc::clone(&srv);
        tokio::spawn(async move {
            let user = format!("anna{n}");
            let recovery_key = srv.register(&user).await;
            srv.login(&user, PASSWORD).await.unwrap();
            let mut junk = first_private_data(&srv.keys_of(&user));
            junk.vault_version = first_private_version(2) + 1;
            let store = ClientWireRequestProto {
                private_data: Some(junk),
                ..request(ClientWireOp::StorePrivateData, &user)
            };
            let cookie = format!("Cookie: {}\r\n", srv.cookie_of(&user));
            let is_over = Arc::new(AtomicBool::new(false));
            let thieves: Vec<_> = (0..4)
                .map(|_| {
                    let (srv, over) = (Arc::clone(&srv), Arc::clone(&is_over));
                    let (cookie, store) = (cookie.clone(), store.clone());
                    tokio::spawn(async move {
                        while !over.load(Ordering::Relaxed) {
                            srv.proto_with(&cookie, &store).await;
                            tokio::time::sleep(Duration::from_millis(5)).await;
                        }
                    })
                })
                .collect();
            srv.recover(&user, &recovery_key, NEW_PASSWORD)
                .await
                .unwrap();
            is_over.store(true, Ordering::Relaxed);
            for thief in thieves {
                thief.await.unwrap();
            }
            let saved = srv
                .proto(request(ClientWireOp::FetchPrivateData, &user))
                .await
                .private_data
                .unwrap();
            open_private_data(&srv.keys_of(&user), &saved).is_ok()
        })
    });
    for owner in owners.collect::<Vec<_>>() {
        assert!(owner.await.unwrap(), "вор испортил новые личные данные");
    }
}

/// Прежние ключи получает каждый собеседник, поэтому их число растет медленно.
#[tokio::test]
async fn keys_cannot_be_replaced_without_end() {
    let srv = start().await;
    let recovery_key = srv.register("anna").await;
    for _ in 0..5 {
        srv.recover("anna", &recovery_key, NEW_PASSWORD)
            .await
            .unwrap();
    }
    let refused = srv.recover("anna", &recovery_key, PASSWORD).await;
    assert!(refused.unwrap_err().contains("слишком много раз"));
    // Отказ ничего не сломал: действует последний принятый пароль
    srv.login("anna", NEW_PASSWORD).await.unwrap();
}
