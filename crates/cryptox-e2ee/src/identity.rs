//! Имя устройства внутри чата: `пользователь/идентификатор устройства`.

use crate::E2eeError;
use openmls::prelude::{BasicCredential, Credential};

pub const DEVICE_ID_LEN: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeviceIdentity {
    pub username: String,
    pub device_id: [u8; DEVICE_ID_LEN],
}

impl DeviceIdentity {
    pub fn new(username: &str, device_id: [u8; DEVICE_ID_LEN]) -> Result<Self, E2eeError> {
        let is_valid = (3..=32).contains(&username.len())
            && username
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !is_valid {
            return Err(E2eeError::InvalidInput("имя пользователя"));
        }
        Ok(Self {
            username: username.to_string(),
            device_id,
        })
    }

    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.username.as_bytes().to_vec();
        out.push(b'/');
        out.extend_from_slice(&self.device_id);
        out
    }

    pub(crate) fn from_bytes(raw: &[u8]) -> Result<Self, E2eeError> {
        // Имя не содержит `/`, а идентификатор устройства может
        let split = raw
            .iter()
            .position(|b| *b == b'/')
            .ok_or(E2eeError::UntrustedKeyPackage)?;
        let username =
            std::str::from_utf8(&raw[..split]).map_err(|_| E2eeError::UntrustedKeyPackage)?;
        let device_id = raw[split + 1..]
            .try_into()
            .map_err(|_| E2eeError::UntrustedKeyPackage)?;
        Self::new(username, device_id).map_err(|_| E2eeError::UntrustedKeyPackage)
    }

    pub(crate) fn from_credential(credential: &Credential) -> Result<Self, E2eeError> {
        let basic = BasicCredential::try_from(credential.clone())
            .map_err(|_| E2eeError::UntrustedKeyPackage)?;
        Self::from_bytes(basic.identity())
    }
}
