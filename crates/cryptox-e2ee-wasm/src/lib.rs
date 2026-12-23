//! `cryptox-e2ee` для браузера. Логики здесь нет, только перевод типов.

use cryptox_e2ee::{Device, E2eeError};
use wasm_bindgen::prelude::wasm_bindgen;

fn text(err: E2eeError) -> String {
    err.to_string()
}

#[wasm_bindgen]
pub struct E2eeDevice(Device);

#[wasm_bindgen(getter_with_clone)]
pub struct KeyPackages {
    pub one_time: Vec<KeyPackageBytes>,
    pub last_resort: Option<Vec<u8>>,
}

#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct KeyPackageBytes {
    pub bytes: Vec<u8>,
}

#[wasm_bindgen]
impl KeyPackageBytes {
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new(bytes: Vec<u8>) -> Self {
        Self { bytes }
    }
}

#[wasm_bindgen(getter_with_clone)]
pub struct NewChat {
    pub chat_id: Vec<u8>,
    pub welcome: Vec<u8>,
}

#[wasm_bindgen(getter_with_clone)]
pub struct Decrypted {
    pub sender_username: String,
    pub sender_device_id: Vec<u8>,
    pub plaintext: Vec<u8>,
}

#[wasm_bindgen]
impl E2eeDevice {
    pub fn create(username: &str, device_id: &[u8]) -> Result<E2eeDevice, String> {
        let device_id = device_id
            .try_into()
            .map_err(|_| text(E2eeError::InvalidInput("идентификатор устройства")))?;
        Device::create(username, device_id).map(Self).map_err(text)
    }

    pub fn import_state(state: &[u8]) -> Result<E2eeDevice, String> {
        Device::import_state(state).map(Self).map_err(text)
    }

    #[must_use]
    pub fn export_state(&self) -> Vec<u8> {
        self.0.export_state().to_vec()
    }

    #[must_use]
    pub fn device_id(&self) -> Vec<u8> {
        self.0.identity().device_id.to_vec()
    }

    pub fn create_key_packages(
        &self,
        one_time: usize,
        with_last_resort: bool,
    ) -> Result<KeyPackages, String> {
        let batch = self
            .0
            .create_key_packages(one_time, with_last_resort)
            .map_err(text)?;
        Ok(KeyPackages {
            one_time: batch
                .one_time
                .into_iter()
                .map(KeyPackageBytes::new)
                .collect(),
            last_resort: batch.last_resort,
        })
    }

    pub fn start_chat(
        &self,
        peer: &str,
        key_packages: Vec<KeyPackageBytes>,
    ) -> Result<NewChat, String> {
        let raw: Vec<_> = key_packages.into_iter().map(|p| p.bytes).collect();
        let started = self.0.start_chat(peer, &raw).map_err(text)?;
        Ok(NewChat {
            chat_id: started.chat_id,
            welcome: started.welcome,
        })
    }

    pub fn join_chat(&self, inviter: &str, welcome: &[u8]) -> Result<Vec<u8>, String> {
        self.0.join_chat(inviter, welcome).map_err(text)
    }

    pub fn encrypt(&self, chat_id: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, String> {
        self.0.encrypt(chat_id, plaintext).map_err(text)
    }

    pub fn decrypt(&self, chat_id: &[u8], ciphertext: &[u8]) -> Result<Decrypted, String> {
        let incoming = self.0.decrypt(chat_id, ciphertext).map_err(text)?;
        Ok(Decrypted {
            sender_username: incoming.sender.username,
            sender_device_id: incoming.sender.device_id.to_vec(),
            plaintext: incoming.plaintext,
        })
    }

    pub fn safety_code(&self, chat_id: &[u8]) -> Result<String, String> {
        self.0.safety_code(chat_id).map_err(text)
    }
}
