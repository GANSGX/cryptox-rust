//! Внутренний RPC не доверяет ни токену, ни номерам, ни самому кадру.

#![allow(clippy::unwrap_used)]

mod common;

use common::{
    TestServer,
    device::clock,
    services::{Member, chat_key, onboard, seal},
    start, start_with,
};
use cryptox_proto::{
    ChannelHistoryPageProto, InternalRpcRequestProto, InternalRpcResponseProto, RpcMethodId,
};
use prost::Message;

async fn call(srv: &TestServer, body: &[u8]) -> Result<Vec<u8>, String> {
    // Внутренний адрес принимает двоичные тела, поэтому строковый помощник не подходит
    let reply = srv.admin_bytes("/rpc/v1/protobuf", body).await;
    assert_eq!(reply.status(), 200);
    let resp = InternalRpcResponseProto::decode(reply.body.as_slice()).unwrap();
    if resp.ok {
        Ok(resp.payload_wire)
    } else {
        Err(resp.error_message)
    }
}

fn command(method: RpcMethodId, member: &Member) -> InternalRpcRequestProto {
    InternalRpcRequestProto {
        method: method as i32,
        token_wire: member.token.to_wire_bytes(),
        limit: 10,
        ..InternalRpcRequestProto::default()
    }
}

#[tokio::test]
async fn commands_work_only_with_a_live_token_and_real_ids() {
    let srv = start_with(|options| options.diagnostics = true).await;
    let (gateway, tenant, now) = (&srv.state.gateway, srv.state.tenant_id, clock());
    let anna = onboard(gateway, tenant, "anna", now);
    let boris = onboard(gateway, tenant, "boris", now);
    let envelope = seal(&anna, &chat_key(&anna, &boris, now), "через RPC", now);

    let send = InternalRpcRequestProto {
        envelope_wire: envelope.to_wire_bytes(),
        ..command(RpcMethodId::RouteMessage, &anna)
    };
    let history = InternalRpcRequestProto {
        channel_id: envelope.channel_id.clone(),
        ..command(RpcMethodId::FetchHistory, &boris)
    };
    let receipt = InternalRpcRequestProto {
        channel_id: envelope.channel_id.clone(),
        message_id_or_cursor: envelope.message_id.clone(),
        ..command(RpcMethodId::PresenceAndReadReceipt, &boris)
    };
    let search = InternalRpcRequestProto {
        search_prefix: "bor".to_string(),
        ..command(RpcMethodId::SearchDirectory, &anna)
    };
    call(&srv, &send.encode_to_vec()).await.unwrap();
    assert_eq!(
        call(&srv, &receipt.encode_to_vec()).await.unwrap(),
        envelope.message_id
    );
    assert!(
        !call(&srv, &search.encode_to_vec())
            .await
            .unwrap()
            .is_empty()
    );
    // Историю хранит база шлюза, в памяти сервиса ее быть не должно
    let page = call(&srv, &history.encode_to_vec()).await.unwrap();
    let page = ChannelHistoryPageProto::decode(page.as_slice()).unwrap();
    assert!(page.envelopes.is_empty());

    let expired = onboard(gateway, tenant, "vera", now - 30 * 24 * 3_600_000);
    for good in [&send, &history, &receipt, &search] {
        for token_wire in [b"junk".to_vec(), Vec::new(), expired.token.to_wire_bytes()] {
            let bad = InternalRpcRequestProto {
                token_wire,
                ..good.clone()
            };
            assert!(call(&srv, &bad.encode_to_vec()).await.is_err());
        }
    }
    // Борис не может отправить сообщение от имени Анны
    let spoofed = InternalRpcRequestProto {
        token_wire: boris.token.to_wire_bytes(),
        ..send.clone()
    };
    assert!(call(&srv, &spoofed.encode_to_vec()).await.is_err());
    let junk = InternalRpcRequestProto {
        envelope_wire: b"junk".to_vec(),
        ..send
    };
    assert!(call(&srv, &junk.encode_to_vec()).await.is_err());
    for good in [history, receipt] {
        for id in [Vec::new(), vec![1; 15], vec![1; 17]] {
            let bad = InternalRpcRequestProto {
                channel_id: id,
                ..good.clone()
            };
            assert!(call(&srv, &bad.encode_to_vec()).await.is_err());
        }
        let bad = InternalRpcRequestProto {
            message_id_or_cursor: vec![1; 3],
            ..good
        };
        assert!(call(&srv, &bad.encode_to_vec()).await.is_err());
    }
    let unknown = InternalRpcRequestProto {
        method: 99,
        ..InternalRpcRequestProto::default()
    };
    for frame in [unknown.encode_to_vec(), b"junk".to_vec()] {
        let refused = call(&srv, &frame).await.unwrap_err();
        assert!(refused.contains("frame"), "{refused}");
    }
}

#[tokio::test]
async fn the_rpc_is_closed_unless_it_is_turned_on() {
    let srv = start().await;
    let reply = srv.admin_bytes("/rpc/v1/protobuf", b"").await;
    assert_eq!(reply.status(), 404);
}
