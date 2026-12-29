//! Устройства, с которых открыт аккаунт.

use super::{OpResult, caller, login_notices, ok_response};
use crate::{
    session_auth::SESSION_REQUIRED_MESSAGE,
    session_registry::{Devices, SessionKey},
    state::GatewayState,
};
use cryptox_proto::{ClientWireRequestProto, ClientWireResponseProto, DeviceProto};

const TOO_NEW: &str = "Это устройство вошло недавно. Завершать более ранние входы и менять пароль \
                       с него можно через сутки после входа";

/// Список на других устройствах обновляется сам, а завершенные сразу теряют связь: сервер
/// проверяет сессию перед каждым событием.
pub fn announce(state: &GatewayState, username: &str) {
    state
        .events
        .publish_to(&[username], "devices_changed", username, username, 0);
}

pub(super) fn own_devices(state: &GatewayState, session: &SessionKey) -> Result<Devices, String> {
    state
        .sessions
        .devices(session, GatewayState::now_ms())
        .ok_or_else(|| SESSION_REQUIRED_MESSAGE.to_string())
}

/// Можно ли с этого устройства менять пароль и завершать все остальные.
pub fn check_settled(state: &GatewayState, session: &SessionKey) -> Result<(), String> {
    if own_devices(state, session)?.limited_until_ms == 0 {
        Ok(())
    } else {
        Err(TOO_NEW.to_string())
    }
}

pub fn list(state: &GatewayState, session: &SessionKey) -> OpResult {
    let own = own_devices(state, session)?;
    let devices = own.list.into_iter().map(|device| {
        let place = state.places.find(&device.data.last_address);
        DeviceProto {
            id: device.id().to_vec(),
            name: device.data.device_name,
            last_used_ms: device.data.last_used_ms,
            is_current: device.is_current,
            can_end: device.can_end,
            created_ms: device.data.created_ms,
            model: device.data.device_model,
            address: device.data.last_address,
            country: place.country,
            city: place.city,
            is_local: place.is_local,
            is_vpn: place.is_vpn,
        }
    });
    Ok(ClientWireResponseProto {
        devices: devices.collect(),
        limited_until_ms: own.limited_until_ms,
        place_source: state.places.source().to_string(),
        ..ok_response()
    })
}

/// Завершает одно устройство. Уже завершенное ошибкой не считается.
pub fn end(state: &GatewayState, session: &SessionKey, req: &ClientWireRequestProto) -> OpResult {
    let me = caller(state, req)?;
    let own = own_devices(state, session)?;
    let found = own.list.iter().find(|d| d.id()[..] == req.device_id[..]);
    if let Some(device) = found {
        if device.is_current {
            return Err("С этого устройства выходят кнопкой «Выйти»".to_string());
        }
        if !device.can_end {
            return Err(TOO_NEW.to_string());
        }
        state.sessions.revoke(&device.key);
        login_notices::note_ended(state, &me, &req.device_id);
        announce(state, &me.username);
    }
    Ok(ok_response())
}

pub fn end_others(
    state: &GatewayState,
    session: &SessionKey,
    req: &ClientWireRequestProto,
) -> OpResult {
    let me = caller(state, req)?;
    check_settled(state, session)?;
    state.sessions.revoke_others(&me.username, session);
    announce(state, &me.username);
    Ok(ok_response())
}
