//! Уведомления о новых входах в служебном чате.
//!
//! Видят их все устройства хозяина, а подтвердить вход могут только те, кому уже доверяют.
//! Иначе вор, узнавший пароль, сам ответил бы «Это я».

use super::{
    OpResult, caller,
    devices::{announce, own_devices},
    ok_response,
};
use crate::{
    session_registry::{Devices, SessionKey, device_id},
    state::{Account, GatewayState, read_failed, save_failed},
    telemetry::note_failure,
    visit::Visit,
};
use cryptox_proto::{
    ClientWireRequestProto, ClientWireResponseProto, LoginNoticeProto, LoginState,
};
use cryptox_storage::{LoginAnswer, LoginNotice};

const NOT_TRUSTED: &str = "Это устройство вошло недавно. Подтвердить вход можно с того, на котором \
                           вы вошли раньше";

/// Запоминает вход. Если диск не принял запись, вход все равно открывается: устройство останется
/// в списке, а доверять ему без ответа хозяина не начнут.
pub fn record(
    state: &GatewayState,
    username: &str,
    session: &SessionKey,
    visit: &Visit,
    now_ms: u64,
) {
    let Some(account) = state.account(username) else {
        return;
    };
    let place = state.places.find(&visit.address);
    let notice = LoginNotice {
        device_id: device_id(session).to_vec(),
        created_ms: now_ms,
        device_name: visit.name.clone(),
        country: place.country,
        city: place.city,
        is_local: place.is_local,
        is_vpn: place.is_vpn,
        answer: LoginAnswer::None.into(),
    };
    let saved = state
        .storage
        .add_login_notice(state.tenant_id, account.user_id, notice);
    if let Err(e) = saved {
        note_failure();
        tracing::error!(error = %e, "уведомление о входе не сохранено");
    }
}

/// Хозяин завершил вход, поэтому ответа на уведомление больше не нужно.
pub(super) fn note_ended(state: &GatewayState, me: &Account, device_id: &[u8]) {
    let ended = LoginAnswer::Ended;
    let saved = state
        .storage
        .answer_login_notice(state.tenant_id, me.user_id, device_id, ended);
    if let Err(e) = saved {
        save_failed(&e);
    }
}

fn notices_of(state: &GatewayState, me: &Account) -> Result<Vec<LoginNotice>, String> {
    state
        .storage
        .login_notices(state.tenant_id, me.user_id)
        .map_err(|e| read_failed(&e))
}

/// Доверяют устройству, с которого создали аккаунт, вошедшему больше суток назад и тому, чей
/// вход хозяин подтвердил.
fn is_trusted(own: &Devices, notices: &[LoginNotice]) -> bool {
    own.is_settled
        || own.list.iter().filter(|d| d.is_current).any(|device| {
            let is_confirmed = notices
                .iter()
                .any(|n| n.device_id == device.id() && n.answer() == LoginAnswer::Confirmed);
            !device.data.is_announced || is_confirmed
        })
}

fn describe(notice: LoginNotice, own: &Devices, is_trusted: bool) -> LoginNoticeProto {
    let device = own.list.iter().find(|d| d.id()[..] == notice.device_id[..]);
    let state = match (notice.answer(), device) {
        (LoginAnswer::Confirmed, _) => LoginState::Confirmed,
        (LoginAnswer::Ended, _) => LoginState::Ended,
        (LoginAnswer::None, Some(_)) => LoginState::Open,
        (LoginAnswer::None, None) => LoginState::Left,
    };
    let can_end = state == LoginState::Open && device.is_some_and(|d| d.can_end);
    LoginNoticeProto {
        id: notice.device_id,
        name: notice.device_name,
        created_ms: notice.created_ms,
        country: notice.country,
        city: notice.city,
        is_local: notice.is_local,
        is_vpn: notice.is_vpn,
        state: state.into(),
        is_own: device.is_some_and(|d| d.is_current),
        can_end,
        can_confirm: can_end && is_trusted,
    }
}

fn described(
    state: &GatewayState,
    session: &SessionKey,
    me: &Account,
) -> Result<Vec<LoginNoticeProto>, String> {
    let own = own_devices(state, session)?;
    let notices = notices_of(state, me)?;
    let is_trusted = is_trusted(&own, &notices);
    let described = notices.into_iter().map(|n| describe(n, &own, is_trusted));
    Ok(described.collect())
}

pub fn fetch(state: &GatewayState, session: &SessionKey, req: &ClientWireRequestProto) -> OpResult {
    let me = caller(state, req)?;
    Ok(ClientWireResponseProto {
        login_notices: described(state, session, &me)?,
        place_source: state.places.source().to_string(),
        ..ok_response()
    })
}

/// «Это я». Если на вход уже ответили или он завершен, ничего не меняется.
pub fn confirm(
    state: &GatewayState,
    session: &SessionKey,
    req: &ClientWireRequestProto,
) -> OpResult {
    let me = caller(state, req)?;
    let notices = described(state, session, &me)?;
    let found = notices.iter().find(|n| n.id == req.device_id);
    if let Some(notice) = found.filter(|n| n.state() == LoginState::Open) {
        if !notice.can_confirm {
            return Err(NOT_TRUSTED.to_string());
        }
        let answer = LoginAnswer::Confirmed;
        state
            .storage
            .answer_login_notice(state.tenant_id, me.user_id, &notice.id, answer)
            .map_err(|e| save_failed(&e))?;
        announce(state, &me.username);
    }
    Ok(ok_response())
}
