//! Чужие, обрезанные и выдуманные номера не дают ни прочитать, ни изменить переписку.

#![allow(clippy::unwrap_used)]

mod common;

use common::{
    TestServer,
    device::{clock, to_peer},
    request, start, start_with,
};
use cryptox_proto::{ClientWireOp, ClientWireRequestProto};
use edge_gateway::hex::to_hex;

const FILE: [u8; 16] = [7; 16];

/// Анна отправила Борису файл, а Вере текст. Возвращает номера обоих сообщений.
async fn chats() -> (TestServer, String, String) {
    let srv = start().await;
    for user in ["anna", "boris", "vera"] {
        srv.register(user).await;
    }
    srv.upload("anna", FILE, b"scan").await.unwrap();
    let chat = srv.ready_chat("anna", "boris").await;
    let envelope = chat.seal("файл", vec![FILE.to_vec()], None, clock());
    assert!(srv.send_envelope("anna", "boris", envelope).await.ok);
    srv.send("anna", "vera", "вере").await;
    let with_file = srv.history("anna", "boris").await[0].id.clone();
    let to_vera = srv.history("anna", "vera").await[0].id.clone();
    (srv, with_file, to_vera)
}

#[tokio::test]
async fn a_message_is_reached_only_by_its_own_id_in_its_own_chat() {
    let (srv, with_file, to_vera) = chats().await;
    let cut = with_file[..31].to_string();
    let bad_ids = [String::new(), "zz".repeat(16), cut, "0".repeat(32), to_vera];
    for id in &bad_ids {
        for everyone in [true, false] {
            assert!(!srv.delete("anna", "boris", id, everyone).await, "{id}");
        }
        let file = ClientWireRequestProto {
            media_id: to_hex(&FILE),
            target_message_id: id.clone(),
            ..to_peer(ClientWireOp::FetchMediaChunks, "boris", "anna")
        };
        let reply = srv.proto(file).await;
        assert!(!reply.ok && reply.media_chunks.is_empty(), "{id}");
    }
    for cursor in ["zz", &with_file[..31]] {
        let page = ClientWireRequestProto {
            before_message_id: cursor.to_string(),
            ..to_peer(ClientWireOp::FetchChatHistory, "anna", "boris")
        };
        assert!(!srv.proto(page).await.ok, "{cursor}");
    }
    assert_eq!(srv.history("boris", "anna").await.len(), 1);
    assert_eq!(srv.history("vera", "anna").await.len(), 1);
}

#[tokio::test]
async fn a_file_is_not_touched_through_a_wrong_id_or_size() {
    let (srv, with_file, _) = chats().await;
    let upload = |media_id: &str, chunk_index, len| ClientWireRequestProto {
        media_id: media_id.to_string(),
        chunk_index,
        chunk_data: vec![1; len],
        ..request(ClientWireOp::UploadMediaChunk, "vera")
    };
    let fresh = to_hex(&[8; 16]);
    for bad in [
        upload("", 0, 10),
        upload("zz", 0, 10),
        upload(&fresh, 0, 0),
        upload(&fresh, 0, 130_065),
        upload(&fresh, 1_000_000, 10),
        // Вера дописывает чужой файл
        upload(&to_hex(&FILE), 1, 10),
    ] {
        assert!(!srv.proto(bad).await.ok);
    }
    for id in ["zz".to_string(), fresh.clone(), to_hex(&FILE)] {
        let discard = ClientWireRequestProto {
            media_id: id,
            ..request(ClientWireOp::DiscardMediaUpload, "vera")
        };
        assert!(!srv.proto(discard).await.ok);
    }
    let read = ClientWireRequestProto {
        media_id: to_hex(&FILE),
        target_message_id: with_file,
        ..to_peer(ClientWireOp::FetchMediaChunks, "boris", "anna")
    };
    assert_eq!(srv.proto(read).await.media_chunks.len(), 1);
    assert!(
        srv.proto(upload(&fresh, 0, 130_064)).await.ok,
        "предел включен"
    );
}

#[tokio::test]
async fn every_chat_operation_refuses_a_missing_person() {
    let (srv, with_file, _) = chats().await;
    for op in [
        ClientWireOp::FetchChatKeys,
        ClientWireOp::PublishChatKey,
        ClientWireOp::SendChatMessage,
        ClientWireOp::FetchChatHistory,
        ClientWireOp::MarkChatRead,
        ClientWireOp::EditChatMessage,
        ClientWireOp::DeleteChatMessage,
        ClientWireOp::FetchKeyLog,
    ] {
        let mut req = to_peer(op, "anna", "nobody");
        req.target_message_id.clone_from(&with_file);
        let reply = srv.proto(req).await;
        assert!(!reply.ok && !reply.error_message.is_empty(), "{op:?}");
    }
    // Открыть еще пустой чат и отметить его прочитанным можно
    assert!(
        srv.proto(to_peer(ClientWireOp::MarkChatRead, "vera", "boris"))
            .await
            .ok
    );
    let later = ClientWireRequestProto {
        log_epoch: 1_000,
        ..request(ClientWireOp::AuditKeyLog, "anna")
    };
    assert!(!srv.proto(later).await.ok, "такой записи в журнале еще нет");
}

#[tokio::test]
async fn drills_name_a_real_service_and_count_attacks() {
    let srv = start_with(|options| options.diagnostics = true).await;
    let toggle = |body: &'static str| srv.admin("POST", "/api/chaos/toggle", body);
    assert_eq!(
        toggle(r#"{"service":"все","outage":true}"#).await.status(),
        400
    );
    for service in ["auth", "directory", "presence"] {
        for outage in [true, false] {
            let body = format!(r#"{{"service":"{service}","outage":{outage}}}"#);
            assert_eq!(
                srv.admin("POST", "/api/chaos/toggle", &body).await.status(),
                200
            );
        }
    }
    let before = srv.state.gateway.zero_trust_intrusions_blocked();
    let reply = srv.admin("POST", "/api/status/simulate-attack", "").await;
    let expected = format!("\"intrusions_blocked\":{}", before + 1);
    assert!(reply.text().contains(&expected), "{}", reply.text());
    srv.register("anna").await;
}
