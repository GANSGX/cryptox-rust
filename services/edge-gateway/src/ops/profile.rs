//! Имя владельца аккаунта.

use super::{OpResult, account_response, caller, display_name};
use crate::state::GatewayState;
use cryptox_proto::ClientWireRequestProto;

/// Меняет имя и сообщает о нем собеседникам и другим устройствам владельца.
pub fn rename(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let me = caller(state, req)?;
    let name = display_name::parse(&req.display_name, &me.username)?;
    if name != me.display_name() {
        state.rename(&me, name)?;
        let mut people = me.chat_partners();
        people.push(me.username.clone());
        let people: Vec<&str> = people.iter().map(String::as_str).collect();
        state
            .events
            .publish_to(&people, "profile_changed", &me.username, "", 0);
    }
    Ok(account_response(&me))
}
