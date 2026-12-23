//! Передача данных сквозного шифрования. Сервер проверяет только размеры и владельцев:
//! прочитать содержимое он не может.

use super::{OpResult, ok_response};
use crate::state::GatewayState;
use cryptox_proto::{ClientWireRequestProto, ClientWireResponseProto};
use cryptox_storage::{DeviceId16, EncryptedStorageEngine, StorageError};

const MAX_KEY_PACKAGE_BYTES: usize = 8 * 1024;
/// Текст с запасом. Весь запрос вместе ограничен в `router`, медиа идут отдельно.
const MAX_PAYLOAD_BYTES: usize = 64 * 1024;
/// Все устройства обоих собеседников.
const MAX_DELIVERIES: usize = 32;
const FETCH_LIMIT: usize = 100;

fn storage(state: &GatewayState) -> Result<&EncryptedStorageEngine, String> {
    if !state.e2ee_preview {
        return Err("Сквозное шифрование на этом сервере выключено".to_string());
    }
    state
        .disk_storage
        .as_deref()
        .ok_or_else(|| "Сквозному шифрованию нужна база на диске".to_string())
}

fn device_id(raw: &[u8]) -> Result<DeviceId16, String> {
    raw.try_into()
        .map_err(|_| "Неверный идентификатор устройства".to_string())
}

fn count_u32(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn storage_error(err: StorageError) -> String {
    match err {
        StorageError::LimitReached(what) => format!("Превышен предел: {what}"),
        other => {
            tracing::error!(error = %other, "ошибка передачи шифрованных данных");
            "Внутренняя ошибка сервера".to_string()
        }
    }
}

pub fn publish_key_packages(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let storage = storage(state)?;
    let device = device_id(&req.device_id)?;
    let last_resort =
        (!req.last_resort_key_package.is_empty()).then_some(req.last_resort_key_package.as_slice());
    let is_bad = |p: &[u8]| p.is_empty() || p.len() > MAX_KEY_PACKAGE_BYTES;
    if req.key_packages.iter().any(|p| is_bad(p)) || last_resort.is_some_and(is_bad) {
        return Err("Неверный размер пакета ключей".to_string());
    }
    let known = storage
        .count_key_packages(state.tenant_id, &req.caller_username, device)
        .map_err(storage_error)?;
    // Пустой запрос только спрашивает, что уже опубликовано
    if req.key_packages.is_empty() && last_resort.is_none() {
        return Ok(ClientWireResponseProto {
            key_packages_left: count_u32(known.unwrap_or(0)),
            is_device_known: known.is_some(),
            ..ok_response()
        });
    }
    if known.is_none() && last_resort.is_none() {
        return Err("Новому устройству нужен запасной пакет ключей".to_string());
    }
    let left = storage
        .publish_key_packages(
            state.tenant_id,
            &req.caller_username,
            device,
            &req.key_packages,
            last_resort,
        )
        .map_err(storage_error)?;
    Ok(ClientWireResponseProto {
        key_packages_left: count_u32(left),
        is_device_known: true,
        ..ok_response()
    })
}

pub fn claim_key_packages(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let storage = storage(state)?;
    let peer = state.resolve_identifier(&req.peer_username);
    if !state.client_enclaves.contains_key(&peer) {
        return Err("Пользователь не найден".to_string());
    }
    let device_key_packages = storage
        .claim_key_packages(state.tenant_id, &peer)
        .map_err(storage_error)?;
    if device_key_packages.is_empty() {
        return Err("У собеседника пока нет устройства со сквозным шифрованием".to_string());
    }
    Ok(ClientWireResponseProto {
        username: peer,
        device_key_packages,
        ..ok_response()
    })
}

pub fn send(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let storage = storage(state)?;
    if req.sealed_deliveries.is_empty() || req.sealed_deliveries.len() > MAX_DELIVERIES {
        return Err("Неверное число получателей".to_string());
    }
    let mut deliveries = Vec::with_capacity(req.sealed_deliveries.len());
    for delivery in &req.sealed_deliveries {
        if delivery.payload.is_empty() || delivery.payload.len() > MAX_PAYLOAD_BYTES {
            return Err("Неверный размер сообщения".to_string());
        }
        let device = device_id(&delivery.recipient_device_id)?;
        // Ящики заводятся только для настоящих устройств, иначе базу можно было бы забить мусором
        let exists = storage
            .count_key_packages(state.tenant_id, &delivery.recipient_username, device)
            .map_err(|_| "Получатель не найден".to_string())?
            .is_some();
        if !exists {
            return Err("Получатель не найден".to_string());
        }
        deliveries.push((device, delivery));
    }
    storage
        .deliver_sealed(
            state.tenant_id,
            &req.caller_username,
            GatewayState::now_ms(),
            &deliveries,
        )
        .map_err(storage_error)?;
    for (_, delivery) in &deliveries {
        let peer = delivery.recipient_username.as_str();
        state
            .events
            .publish_to(&[peer], "sealed", &req.caller_username, peer, 0);
    }
    Ok(ok_response())
}

pub fn fetch(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let (sealed_items, has_more) = storage(state)?
        .fetch_sealed(
            state.tenant_id,
            &req.caller_username,
            device_id(&req.device_id)?,
            req.acknowledged_sequence,
            FETCH_LIMIT,
        )
        .map_err(storage_error)?;
    Ok(ClientWireResponseProto {
        sealed_items,
        has_more,
        ..ok_response()
    })
}
