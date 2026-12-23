//! Сериализация состояния устройства. Внутри секретные ключи: вне устройства состояние
//! можно хранить только зашифрованным.

use crate::{DEVICE_ID_LEN, E2eeError};
use std::collections::HashMap;
use zeroize::Zeroizing;

const MAGIC: &[u8; 5] = b"CXD1\0";

pub(crate) struct DeviceState {
    pub username: String,
    pub device_id: [u8; DEVICE_ID_LEN],
    pub signature_public: Vec<u8>,
    pub records: HashMap<Vec<u8>, Vec<u8>>,
}

fn push(out: &mut Vec<u8>, part: &[u8]) {
    out.extend_from_slice(&(part.len() as u64).to_be_bytes());
    out.extend_from_slice(part);
}

fn take<'a>(rest: &mut &'a [u8]) -> Result<&'a [u8], E2eeError> {
    let (len, tail) = rest
        .split_first_chunk::<8>()
        .ok_or(E2eeError::CorruptState)?;
    let len = usize::try_from(u64::from_be_bytes(*len)).map_err(|_| E2eeError::CorruptState)?;
    let (part, tail) = tail.split_at_checked(len).ok_or(E2eeError::CorruptState)?;
    *rest = tail;
    Ok(part)
}

impl DeviceState {
    pub(crate) fn encode(
        username: &str,
        device_id: &[u8],
        signature_public: &[u8],
        records: &HashMap<Vec<u8>, Vec<u8>>,
    ) -> Zeroizing<Vec<u8>> {
        // Точный размер заранее: при росте буфера в памяти остались бы копии ключей
        let size = MAGIC.len()
            + 3 * 8
            + username.len()
            + device_id.len()
            + signature_public.len()
            + records
                .iter()
                .map(|(k, v)| 16 + k.len() + v.len())
                .sum::<usize>();
        let mut out = Zeroizing::new(Vec::with_capacity(size));
        out.extend_from_slice(MAGIC);
        push(&mut out, username.as_bytes());
        push(&mut out, device_id);
        push(&mut out, signature_public);
        for (key, value) in records {
            push(&mut out, key);
            push(&mut out, value);
        }
        out
    }

    pub(crate) fn decode(raw: &[u8]) -> Result<Self, E2eeError> {
        let mut rest = raw.strip_prefix(MAGIC).ok_or(E2eeError::CorruptState)?;
        let username = std::str::from_utf8(take(&mut rest)?)
            .map_err(|_| E2eeError::CorruptState)?
            .to_string();
        let device_id = take(&mut rest)?
            .try_into()
            .map_err(|_| E2eeError::CorruptState)?;
        let signature_public = take(&mut rest)?.to_vec();
        let mut records = HashMap::new();
        while !rest.is_empty() {
            let key = take(&mut rest)?.to_vec();
            records.insert(key, take(&mut rest)?.to_vec());
        }
        Ok(Self {
            username,
            device_id,
            signature_public,
            records,
        })
    }
}
