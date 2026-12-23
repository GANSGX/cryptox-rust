//! Сквозной сетевой E2E-тест Этапов 5–7 (`e2e_live_http_server.rs`).
//!
//! Поднимает реальный `TcpListener` с роутером `Axum 0.8` (`build_app_router`)
//! и зашифрованным дисковым движком `cryptox-storage` (`redb` + `AES-256-GCM` + `Blind Index`)
//! и по живому TCP-сокету проверяет:
//! 1. Загрузку продуктового веб-интерфейса (`GET /`);
//! 2. Живое WebSocket-рукопожатие (`GET /ws` -> `HTTP/1.1 101 Switching Protocols`);
//! 3. Поиск сотрудника по `@username` (`GET /api/search?caller=alice_ceo&q=@bo`);
//! 4. Отправку зашифрованного сообщения (`POST /api/chat/send`), запись на SSD и статус прочтения `✓✓` (`POST /api/chat/mark-read`);
//! 5. Облачную синхронизацию на Новом Ноутбуке #2 (`POST /api/cloud-sync-new-device`);
//! 6. Отключение всех 3 второстепенных сервисов (`POST /api/chaos/toggle`) и успешную отправку сообщения
//!    в открытый чат во время аварии.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::start;
use tempfile::tempdir;

/// Пароль демонстрационных аккаунтов.
const DEMO_PASSWORD: &str = "CryptoX#Enterprise#2026";

#[tokio::test]
async fn test_live_axum_server_e2e_ws_disk_search_chat_cloud_sync_and_chaos() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("e2e_enterprise.redb");

    let srv = start(Some(&db_path), true).await;

    // 1. Проверяем отдачу нового продуктового React + Protobuf SPA (`/`, `/auth`) и NOC Status Dashboard (`/status`)
    let html_resp = srv.json("", "GET", "/", None).await;
    assert!(html_resp.contains("HTTP/1.1 200 OK"));
    assert!(html_resp.contains("CryptoX"));

    let status_html = srv.json("", "GET", "/status", None).await;
    assert!(status_html.contains("HTTP/1.1 200 OK"));
    assert!(status_html.contains("Статус сервисов"));

    let auth_html = srv.json("", "GET", "/auth", None).await;
    assert!(auth_html.contains("HTTP/1.1 200 OK"));
    assert!(
        auth_html.contains("<title>CryptoX</title>") && auth_html.contains("id=\"root\""),
        "экран входа рисует то же приложение"
    );

    let status_json = srv.json("", "GET", "/api/status/overview", None).await;
    assert!(status_json.contains("HTTP/1.1 200 OK"));
    assert!(status_json.contains("\"overall_status\":\"OPERATIONAL\""));

    let metrics_resp = srv.json("", "GET", "/metrics", None).await;
    assert!(metrics_resp.contains("HTTP/1.1 200 OK"));
    assert!(metrics_resp.contains("cryptox_circuit_breaker_state"));

    // 2. Проверяем живое WebSocket-рукопожатие (`GET /ws` -> `101 Switching Protocols`)
    {
        assert!(srv.ws("").await.0.contains("401"), "без входа сокет закрыт");
        for user in ["alice_ceo", "bob_architect"] {
            assert!(srv.login(user, DEMO_PASSWORD).await.ok);
        }
        let _ = srv.ws_as("alice_ceo").await;
    }

    // 3. Поиск `@bo` от лица `alice_ceo` (заодно прогревает слепой индекс в `cryptox-storage`)
    let search_resp = srv
        .json(
            "alice_ceo",
            "GET",
            "/api/search?caller=alice_ceo&q=%40bo",
            None,
        )
        .await;
    assert!(search_resp.contains("HTTP/1.1 200 OK"));
    assert!(search_resp.contains("bob_architect"));

    // 4. Отправка первого зашифрованного сообщения от `alice_ceo` к `bob_architect`
    let send_1 = srv.json(
        "alice_ceo",
        "POST",
        "/api/chat/send",
        Some(r#"{"sender_username":"alice_ceo","recipient_username":"bob_architect","plaintext":"First E2EE message persisted to redb SSD!"}"#),
    )
    .await;
    assert!(send_1.contains("HTTP/1.1 200 OK"));

    // 5. Боб открывает чат и помечает сообщение как прочитанное (`POST /api/chat/mark-read`) -> `✓✓`
    let mark_read = srv
        .json(
            "bob_architect",
            "POST",
            "/api/chat/mark-read",
            Some(r#"{"reader_username":"bob_architect","peer_username":"alice_ceo"}"#),
        )
        .await;
    assert!(mark_read.contains("HTTP/1.1 200 OK"));

    // 6. Облачная синхронизация на Новом Ноутбуке #2 для `alice_ceo`
    let sync_resp = srv
        .json(
            "alice_ceo",
            "POST",
            "/api/cloud-sync-new-device",
            Some(r#"{"username":"alice_ceo"}"#),
        )
        .await;
    assert!(sync_resp.contains("HTTP/1.1 200 OK"));
    assert!(sync_resp.contains(r#""device_number":2"#));

    // 7. ТРОЙНОЙ CHAOS ЧЕРЕЗ HTTP API: выключаем `auth`, `directory` и `presence`
    for svc in ["auth", "directory", "presence"] {
        let chaos = srv
            .json(
                "",
                "POST",
                "/api/chaos/toggle",
                Some(&format!(r#"{{"service":"{svc}","outage":true}}"#)),
            )
            .await;
        assert!(chaos.contains("HTTP/1.1 200 OK"));
    }

    // 8. Во время падения всех 3 сервисов Ноутбук #2 Алисы отправляет второе сообщение в открытый чат!
    let send_2 = srv.json(
        "alice_ceo",
        "POST",
        "/api/chat/send",
        Some(r#"{"sender_username":"alice_ceo","recipient_username":"bob_architect","plaintext":"Second message while 3 services are DOWN!"}"#),
    )
    .await;
    assert!(send_2.contains("HTTP/1.1 200 OK"));

    // 9. Проверяем историю чата от лица Алисы: первое сообщение имеет `"is_read_by_peer":true` (галочки `✓✓`)!
    let hist_resp = srv
        .json(
            "alice_ceo",
            "GET",
            "/api/chat/history?caller=alice_ceo&peer=bob_architect",
            None,
        )
        .await;
    assert!(hist_resp.contains("HTTP/1.1 200 OK"));
    assert!(hist_resp.contains("First E2EE message persisted to redb SSD!"));
    assert!(hist_resp.contains("Second message while 3 services are DOWN!"));
    assert!(hist_resp.contains(r#""is_read_by_peer":true"#));

    // 10. Проверяем метрики зашифрованного диска в `/api/state`
    let state_resp = srv.json("alice_ceo", "GET", "/api/state", None).await;
    assert!(state_resp.contains("HTTP/1.1 200 OK"));
    assert!(!state_resp.contains(r#""storage_records_written":0"#));

    // 11. Проверяем 100% бинарный Protobuf RPC шлюза (`POST /rpc/v1/client-wire`, `application/x-protobuf`)
    {
        use cryptox_proto::{ClientWireOp, ClientWireRequestProto, ClientWireResponseProto};
        use prost::Message;

        let proto_req = ClientWireRequestProto {
            op: ClientWireOp::SendChatMessage as i32,
            caller_username: "alice_ceo".to_string(),
            peer_username: "bob_architect".to_string(),
            plaintext_message: "Binary Protobuf Client-to-Gateway Wire Packet!".to_string(),
            ..ClientWireRequestProto::default()
        };
        let cookie = format!("Cookie: {}\r\n", srv.cookie_of("alice_ceo"));
        let reply = srv.proto_with(&cookie, &proto_req).await;
        assert!(reply.head.contains("HTTP/1.1 200 OK"));
        assert!(reply.head.contains("content-type: application/x-protobuf"));

        let proto_resp =
            ClientWireResponseProto::decode(reply.body.as_slice()).expect("decode binary protobuf");
        assert!(proto_resp.ok, "Protobuf response must be ok");
        assert!(
            proto_resp.wire_bytes_len > 100,
            "Must return encrypted envelope wire length"
        );

        // 12. Включаем обратно все 3 сервиса после chaos-теста и проверяем бинарный Protobuf CheckUsername + строгую политику паролей (запрет 11 и 123)
        for svc in ["auth", "directory", "presence"] {
            let heal = srv
                .json(
                    "",
                    "POST",
                    "/api/chaos/toggle",
                    Some(&format!(r#"{{"service":"{svc}","outage":false}}"#)),
                )
                .await;
            assert!(heal.contains("HTTP/1.1 200 OK"));
        }

        let call_proto = |req: ClientWireRequestProto| srv.proto(req);

        // Занятый username отклоняется
        let taken_check = call_proto(ClientWireRequestProto {
            op: ClientWireOp::CheckUsername as i32,
            caller_username: "alice_ceo".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(!taken_check.ok);

        // Свободный username подтверждается
        let free_check = call_proto(ClientWireRequestProto {
            op: ClientWireOp::CheckUsername as i32,
            caller_username: "cosmos_user_7".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(free_check.ok);

        // Пароль с одинаковыми цифрами подряд (11) отклоняется
        let repeat_digits_reg = call_proto(ClientWireRequestProto {
            op: ClientWireOp::Register as i32,
            caller_username: "cosmos_user_7".to_string(),
            display_name: "Cosmos".to_string(),
            email: "cosmos@mail.ru".to_string(),
            password: "ValidPass#11".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(!repeat_digits_reg.ok);
        assert!(repeat_digits_reg.error_message.contains("одинаковые цифры"));

        // Пароль с идущими подряд цифрами (123) отклоняется
        let seq_digits_reg = call_proto(ClientWireRequestProto {
            op: ClientWireOp::Register as i32,
            caller_username: "cosmos_user_7".to_string(),
            display_name: "Cosmos".to_string(),
            email: "cosmos@mail.ru".to_string(),
            password: "ValidPass#123".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(!seq_digits_reg.ok);
        assert!(seq_digits_reg.error_message.contains("идущие подряд цифры"));

        // Надёжный пароль (8+ символов, A-z, цифра, спецсимвол, без повторов/последовательностей) проходит
        let valid_reg = call_proto(ClientWireRequestProto {
            op: ClientWireOp::Register as i32,
            caller_username: "cosmos_user_7".to_string(),
            display_name: "Cosmos".to_string(),
            email: "cosmos@mail.ru".to_string(),
            password: "ValidPass#907".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(
            valid_reg.ok,
            "Ожидалась успешная регистрация: {}",
            valid_reg.error_message
        );
        assert!(valid_reg.recovery_key.starts_with("CX-"));
    }
}

#[tokio::test]
async fn test_cold_reboot_account_email_password_and_chat_persistence_in_redb() {
    use cryptox_proto::{ClientWireOp, ClientWireRequestProto};

    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("reboot_persistence.redb");

    // ФАЗА 1: Первый запуск сервера — регистрируем аккаунт @vadim_dev и отправляем сообщение @alice_ceo
    {
        let srv = start(Some(&db_path), false).await;

        let call_proto = |req: ClientWireRequestProto| srv.proto(req);

        let reg = call_proto(ClientWireRequestProto {
            op: ClientWireOp::Register as i32,
            caller_username: "vadim_dev".to_string(),
            display_name: "Вадим".to_string(),
            email: "vadim@cryptox.ru".to_string(),
            password: "StrongPass#2026".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(reg.ok, "Регистрация до ребута: {}", reg.error_message);

        let send = call_proto(ClientWireRequestProto {
            op: ClientWireOp::SendChatMessage as i32,
            caller_username: "vadim_dev".to_string(),
            peer_username: "alice_ceo".to_string(),
            plaintext_message: "Сообщение переживёт полный перезапуск сервера!".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(send.ok, "Отправка до ребута: {}", send.error_message);

        srv.stop().await;
    }

    // ФАЗА 2: Холодный перезапуск (новые пустые сервисы в RAM, но тот же файл `reboot_persistence.redb`)
    {
        let srv = start(Some(&db_path), false).await;

        let call_proto = |req: ClientWireRequestProto| srv.proto(req);

        // 1. Вход после ребута по @username работает без повторной регистрации!
        let login_uname = call_proto(ClientWireRequestProto {
            op: ClientWireOp::Login as i32,
            caller_username: "vadim_dev".to_string(),
            password: "StrongPass#2026".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(
            login_uname.ok,
            "Вход по username после ребута: {}",
            login_uname.error_message
        );

        // 2. Вход после ребута по электронной почте также работает!
        let login_email = call_proto(ClientWireRequestProto {
            op: ClientWireOp::Login as i32,
            caller_username: "vadim@cryptox.ru".to_string(),
            password: "StrongPass#2026".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(
            login_email.ok,
            "Вход по email после ребута: {}",
            login_email.error_message
        );

        assert!(srv.login("alice_ceo", DEMO_PASSWORD).await.ok);

        // 3. История чата расшифровывается после холодного перезапуска сервера!
        let hist = call_proto(ClientWireRequestProto {
            op: ClientWireOp::FetchChatHistory as i32,
            caller_username: "vadim_dev".to_string(),
            peer_username: "alice_ceo".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(hist.ok, "История после ребута: {}", hist.error_message);
        assert_eq!(hist.messages.len(), 1);
        assert_eq!(
            hist.messages[0].decrypted_text,
            "Сообщение переживёт полный перезапуск сервера!"
        );

        // 4. Отправка НОВОГО сообщения после холодного перезапуска НЕ затирает старые сообщения с диска!
        let send_after_reboot = call_proto(ClientWireRequestProto {
            op: ClientWireOp::SendChatMessage as i32,
            caller_username: "vadim_dev".to_string(),
            peer_username: "alice_ceo".to_string(),
            plaintext_message: "Второе сообщение уже после перезапуска сервера!".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(
            send_after_reboot.ok,
            "Отправка после ребута: {}",
            send_after_reboot.error_message
        );

        let hist_after_send = call_proto(ClientWireRequestProto {
            op: ClientWireOp::FetchChatHistory as i32,
            caller_username: "vadim_dev".to_string(),
            peer_username: "alice_ceo".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(
            hist_after_send.ok,
            "История после отправки нового сообщения: {}",
            hist_after_send.error_message
        );
        assert_eq!(
            hist_after_send.messages.len(),
            2,
            "Оба сообщения (старое с диска и новое из RAM+диска) должны присутствовать!"
        );
        assert_eq!(
            hist_after_send.messages[0].decrypted_text,
            "Сообщение переживёт полный перезапуск сервера!"
        );
        assert_eq!(
            hist_after_send.messages[1].decrypted_text,
            "Второе сообщение уже после перезапуска сервера!"
        );

        // 5. Проверяем Reply с цитатой, EditChatMessage и DeleteChatMessage в бинарном Protobuf + redb!
        let first_msg_short_id = hist_after_send.messages[0].message_id_short.clone();
        let reply_resp = call_proto(ClientWireRequestProto {
            op: ClientWireOp::SendChatMessage as i32,
            caller_username: "vadim_dev".to_string(),
            peer_username: "alice_ceo".to_string(),
            plaintext_message: "Ответ с цитатой на первое сообщение".to_string(),
            reply_to_message_id_short: first_msg_short_id.clone(),
            reply_to_sender: "vadim_dev".to_string(),
            reply_to_text: "Сообщение переживёт полный перезапуск сервера!".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(reply_resp.ok, "Reply send: {}", reply_resp.error_message);

        // Редактируем первое сообщение
        let edit_resp = call_proto(ClientWireRequestProto {
            op: ClientWireOp::EditChatMessage as i32,
            caller_username: "vadim_dev".to_string(),
            peer_username: "alice_ceo".to_string(),
            target_message_id_short: first_msg_short_id.clone(),
            plaintext_message: "Отредактированное первое сообщение!".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(edit_resp.ok, "Edit message: {}", edit_resp.error_message);

        let hist_after_edit = call_proto(ClientWireRequestProto {
            op: ClientWireOp::FetchChatHistory as i32,
            caller_username: "vadim_dev".to_string(),
            peer_username: "alice_ceo".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(hist_after_edit.ok);
        assert_eq!(hist_after_edit.messages.len(), 3);
        assert_eq!(
            hist_after_edit.messages[0].decrypted_text,
            "Отредактированное первое сообщение!"
        );
        assert!(hist_after_edit.messages[0].is_edited);
        assert_eq!(
            hist_after_edit.messages[2].reply_to_text,
            "Сообщение переживёт полный перезапуск сервера!"
        );

        // Удаляем второе сообщение: сначала проверяем удаление ТОЛЬКО У СЕБЯ (`delete_for_everyone: false`),
        // чтобы у собеседника (`alice_ceo`) оно осталось, а затем удаляем у обоих (`delete_for_everyone: true`)!
        let second_msg_short_id = hist_after_edit.messages[1].message_id_short.clone();
        let del_self_resp = call_proto(ClientWireRequestProto {
            op: ClientWireOp::DeleteChatMessage as i32,
            caller_username: "vadim_dev".to_string(),
            peer_username: "alice_ceo".to_string(),
            target_message_id_short: second_msg_short_id.clone(),
            delete_for_everyone: false,
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(
            del_self_resp.ok,
            "Delete for self: {}",
            del_self_resp.error_message
        );

        // У vadim_dev осталось 2 сообщения, а у alice_ceo — всё ещё все 3 сообщения!
        let hist_vadim = call_proto(ClientWireRequestProto {
            op: ClientWireOp::FetchChatHistory as i32,
            caller_username: "vadim_dev".to_string(),
            peer_username: "alice_ceo".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert_eq!(hist_vadim.messages.len(), 2);

        let hist_alice = call_proto(ClientWireRequestProto {
            op: ClientWireOp::FetchChatHistory as i32,
            caller_username: "alice_ceo".to_string(),
            peer_username: "vadim_dev".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert_eq!(hist_alice.messages.len(), 3);

        // Теперь удаляем третье сообщение У ОБОИХ (`delete_for_everyone: true`)
        let third_msg_short_id = hist_alice.messages[2].message_id_short.clone();
        let del_all_resp = call_proto(ClientWireRequestProto {
            op: ClientWireOp::DeleteChatMessage as i32,
            caller_username: "vadim_dev".to_string(),
            peer_username: "alice_ceo".to_string(),
            target_message_id_short: third_msg_short_id,
            delete_for_everyone: true,
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(
            del_all_resp.ok,
            "Delete for everyone: {}",
            del_all_resp.error_message
        );

        let hist_alice_after = call_proto(ClientWireRequestProto {
            op: ClientWireOp::FetchChatHistory as i32,
            caller_username: "alice_ceo".to_string(),
            peer_username: "vadim_dev".to_string(),
            ..ClientWireRequestProto::default()
        })
        .await;
        assert_eq!(hist_alice_after.messages.len(), 2);

        // 6. Проверяем мгновенный O(log N) поиск по переписке (текст + диапазон дат UUIDv7 + пагинация курсором)
        let search_page1 = call_proto(ClientWireRequestProto {
            op: ClientWireOp::SearchChatMessages as i32,
            caller_username: "alice_ceo".to_string(),
            peer_username: "vadim_dev".to_string(),
            search_query: "сообщение".to_string(),
            limit: 1,
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(
            search_page1.ok,
            "Search page 1: {}",
            search_page1.error_message
        );
        assert_eq!(search_page1.messages.len(), 1);
        assert!(
            search_page1.has_more,
            "Должна быть вторая страница результатов"
        );
        assert!(!search_page1.next_before_message_id_short.is_empty());

        let search_page2 = call_proto(ClientWireRequestProto {
            op: ClientWireOp::SearchChatMessages as i32,
            caller_username: "alice_ceo".to_string(),
            peer_username: "vadim_dev".to_string(),
            search_query: "сообщение".to_string(),
            before_message_id_short: search_page1.next_before_message_id_short.clone(),
            limit: 5,
            ..ClientWireRequestProto::default()
        })
        .await;
        assert!(
            search_page2.ok,
            "Search page 2: {}",
            search_page2.error_message
        );
        assert_eq!(search_page2.messages.len(), 1);
        assert_ne!(
            search_page1.messages[0].message_id_short,
            search_page2.messages[0].message_id_short
        );

        srv.stop().await;
    }
}
