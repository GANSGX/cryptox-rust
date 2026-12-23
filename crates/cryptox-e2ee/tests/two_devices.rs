//! Переписка двух устройств и попытки сервера ее нарушить.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use cryptox_e2ee::{Device, E2eeError};

const TEXT: &[u8] = "Секретный текст".as_bytes();

fn device(name: &str, id: u8) -> Device {
    Device::create(name, [id; 16]).unwrap()
}

/// Анна создала чат с Борисом, Борис вошел по приглашению.
fn chat() -> (Device, Device, Vec<u8>) {
    let (anna, boris) = (device("anna", 1), device("boris", 2));
    let keys = boris.create_key_packages(1, false).unwrap();
    let started = anna.start_chat("boris", &keys.one_time).unwrap();
    let joined = boris.join_chat("anna", &started.welcome).unwrap();
    assert_eq!(joined, started.chat_id);
    (anna, boris, joined)
}

fn reload(device: &Device) -> Device {
    Device::import_state(&device.export_state()).unwrap()
}

#[test]
fn both_sides_read_each_other_and_the_wire_carries_no_plaintext() {
    let (anna, boris, chat) = chat();
    let sealed = anna.encrypt(&chat, TEXT).unwrap();
    assert!(!sealed.windows(TEXT.len()).any(|w| w == TEXT));
    let got = boris.decrypt(&chat, &sealed).unwrap();
    assert_eq!(
        (got.sender.username.as_str(), got.plaintext.as_slice()),
        ("anna", TEXT)
    );

    let reply = boris.encrypt(&chat, b"ok").unwrap();
    assert_eq!(anna.decrypt(&chat, &reply).unwrap().plaintext, b"ok");
    assert_eq!(
        anna.safety_code(&chat).unwrap(),
        boris.safety_code(&chat).unwrap()
    );
}

#[test]
fn state_survives_a_restart_and_messages_may_arrive_out_of_order() {
    let (anna, boris, chat) = chat();
    let first = anna.encrypt(&chat, b"1").unwrap();
    let anna = reload(&anna);
    let second = anna.encrypt(&chat, b"2").unwrap();
    assert_eq!(boris.decrypt(&chat, &second).unwrap().plaintext, b"2");
    let boris = reload(&boris);
    assert_eq!(boris.decrypt(&chat, &first).unwrap().plaintext, b"1");
}

#[test]
fn a_used_message_key_is_gone_even_from_the_exported_state() {
    let (anna, boris, chat) = chat();
    let sealed = anna.encrypt(&chat, TEXT).unwrap();
    boris.decrypt(&chat, &sealed).unwrap();
    // Кража устройства после прочтения не открывает перехваченное ранее сообщение
    for thief in [reload(&boris), reload(&anna)] {
        assert_eq!(thief.decrypt(&chat, &sealed), Err(E2eeError::Undecryptable));
    }
}

#[test]
fn tampered_messages_and_welcomes_are_rejected() {
    let (anna, boris, chat) = chat();
    let sealed = anna.encrypt(&chat, TEXT).unwrap();
    for position in [sealed.len() / 2, sealed.len() - 1] {
        let mut broken = sealed.clone();
        broken[position] ^= 1;
        assert!(boris.decrypt(&chat, &broken).is_err());
    }
    // Подделка не испортила состояние: настоящее сообщение читается
    assert_eq!(boris.decrypt(&chat, &sealed).unwrap().plaintext, TEXT);
    assert!(boris.join_chat("anna", b"garbage").is_err());
}

#[test]
fn the_server_cannot_swap_in_another_user() {
    let (anna, boris, eve) = (device("anna", 1), device("boris", 2), device("eve", 3));
    let foreign = eve.create_key_packages(1, false).unwrap().one_time;
    assert_eq!(
        anna.start_chat("boris", &foreign).err(),
        Some(E2eeError::UntrustedKeyPackage)
    );
    // Приглашение от Евы, которое сервер выдал за приглашение от Анны
    let keys = boris.create_key_packages(1, false).unwrap().one_time;
    let forged = eve.start_chat("boris", &keys).unwrap();
    assert_eq!(
        boris.join_chat("anna", &forged.welcome),
        Err(E2eeError::UntrustedKeyPackage)
    );
}

#[test]
fn a_fake_device_under_the_same_name_changes_the_safety_code() {
    // Сервер завел собственное устройство с именем Бориса: код у Анны и Бориса разойдется
    let (anna, boris, fake) = (device("anna", 1), device("boris", 2), device("boris", 2));
    let real_chat = anna
        .start_chat(
            "boris",
            &boris.create_key_packages(1, false).unwrap().one_time,
        )
        .unwrap();
    let mitm_chat = anna
        .start_chat(
            "boris",
            &fake.create_key_packages(1, false).unwrap().one_time,
        )
        .unwrap();
    assert_ne!(
        anna.safety_code(&real_chat.chat_id).unwrap(),
        anna.safety_code(&mitm_chat.chat_id).unwrap()
    );
}

#[test]
fn one_invitation_reaches_every_device_and_the_reserve_package_is_reusable() {
    let (anna, phone, laptop) = (device("anna", 1), device("boris", 2), device("boris", 3));
    let phone_reserve = phone
        .create_key_packages(0, true)
        .unwrap()
        .last_resort
        .unwrap();
    let laptop_key = laptop
        .create_key_packages(1, false)
        .unwrap()
        .one_time
        .remove(0);
    let started = anna
        .start_chat("boris", &[phone_reserve.clone(), laptop_key])
        .unwrap();
    let sealed = anna.encrypt(&started.chat_id, TEXT).unwrap();
    for device in [&phone, &laptop] {
        let chat = device.join_chat("anna", &started.welcome).unwrap();
        assert_eq!(device.decrypt(&chat, &sealed).unwrap().plaintext, TEXT);
        assert_eq!(device.members(&chat).unwrap().len(), 3);
    }

    let vera = device("vera", 4);
    let second = vera.start_chat("boris", &[phone_reserve]).unwrap();
    phone.join_chat("vera", &second.welcome).unwrap();
}

#[test]
fn damaged_state_is_reported_and_never_panics() {
    let state = device("anna", 1).export_state();
    for len in 0..state.len() {
        assert!(Device::import_state(&state[..len]).is_err(), "длина {len}");
    }
}
