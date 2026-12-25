//! Открытый журнал ключей: доказательства для приложений.

use super::{OpResult, caller, ok_response};
use crate::state::{Account, GatewayState};
use cryptox_proto::{ClientWireRequestProto, ClientWireResponseProto, KeyLogProofProto};
use key_log_svc::{LogServiceError, ProofRequest};

fn unavailable(e: &LogServiceError) -> String {
    crate::telemetry::note_failure();
    tracing::error!(error = %e, "журнал ключей не ответил");
    "Не удалось проверить ключи, попробуйте позже".to_string()
}

/// Доказательство про самого вызывающего или про собеседника вместе с его ключами.
fn prove(
    state: &GatewayState,
    account: &Account,
    is_owner: bool,
    request: &ProofRequest,
) -> Result<ClientWireResponseProto, String> {
    // Вторая попытка нужна, если ключи сменились между чтением и доказательством или их
    // не успели записать в журнал
    for _ in 0..2 {
        let keys = account.keys();
        let proof = if is_owner {
            state.key_log.prove_history(keys.current(), request)
        } else {
            state.key_log.prove_current(keys.current(), request)
        };
        if let Some(proof) = proof.map_err(|e| unavailable(&e))? {
            return Ok(ClientWireResponseProto {
                username: account.username.clone(),
                public_keys: Some(keys.to_proto()),
                ..log_response(proof)
            });
        }
        state.log_keys(account)?;
    }
    Err("Не удалось проверить ключи, попробуйте позже".to_string())
}

fn log_response(proof: KeyLogProofProto) -> ClientWireResponseProto {
    ClientWireResponseProto {
        key_log: Some(proof),
        ..ok_response()
    }
}

/// Без имени отдает только состояние журнала: им сверяются с собеседником.
pub fn fetch(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let me = caller(state, req)?;
    let request = ProofRequest {
        known: req.known_log.clone().unwrap_or_default(),
        peer_size: req.peer_log_size,
    };
    if req.peer_username.is_empty() {
        let proof = state.key_log.prove_state(&request);
        return proof.map(log_response).map_err(|e| unavailable(&e));
    }
    let account = state
        .peer(&req.peer_username)
        .ok_or("Собеседник не найден")?;
    prove(state, &account, account.user_id == me.user_id, &request)
}

/// Доказывает, что после состояния `log_epoch` журнал только дополнился.
pub fn audit(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    match state.key_log.audit(req.log_epoch, 1) {
        Ok(audit) if audit.append_only.is_empty() => Err("Такой записи в журнале нет".to_string()),
        Ok(audit) => Ok(ClientWireResponseProto {
            key_log_audit: Some(audit),
            ..ok_response()
        }),
        Err(e) => Err(unavailable(&e)),
    }
}
