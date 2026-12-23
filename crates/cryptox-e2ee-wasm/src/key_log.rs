//! Проверка открытого журнала ключей.

use crate::{Account, input, key_chain};
use cryptox_keylog::{KeyLogError, KeyLogWatcher, Subject, verify_audit};
use cryptox_proto::{KeyLogAuditProto, KeyLogMemoryProto, KeyLogProofProto, KeyLogViewProto};
use prost::Message;
use wasm_bindgen::prelude::wasm_bindgen;

/// Чем закончилась проверка.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LogVerdict {
    Honest = 0,
    /// За человеком числятся другие ключи.
    WrongKeys = 1,
    /// Самому журналу верить нельзя.
    BrokenLog = 2,
}

const fn verdict(result: Result<(), KeyLogError>) -> LogVerdict {
    match result {
        Ok(()) => LogVerdict::Honest,
        Err(KeyLogError::KeysMismatch) => LogVerdict::WrongKeys,
        Err(_) => LogVerdict::BrokenLog,
    }
}

/// Размеры журнала помещаются в число JavaScript без потерь.
#[allow(clippy::cast_precision_loss)]
const fn size_of(view: &KeyLogViewProto) -> f64 {
    view.size as f64
}

fn view(raw: &[u8]) -> Result<KeyLogViewProto, String> {
    KeyLogViewProto::from_wire_bytes(raw).map_err(|e| e.to_string())
}

/// Размер журнала, который видел собеседник.
#[wasm_bindgen]
pub fn log_view_size(raw: &[u8]) -> Result<f64, String> {
    view(raw).map(|view| size_of(&view))
}

#[wasm_bindgen]
pub struct KeyLog(KeyLogWatcher);

#[wasm_bindgen]
impl KeyLog {
    /// Устройство еще не видело журнала.
    #[wasm_bindgen(constructor)]
    #[must_use]
    #[allow(clippy::new_without_default)]
    pub fn new() -> KeyLog {
        Self(KeyLogWatcher::default())
    }

    #[must_use]
    pub fn memory(&self) -> Vec<u8> {
        self.0.memory().encode_to_vec()
    }

    /// Объединяет с памятью другого своего устройства. Возвращает состояние журнала, которое
    /// осталось сверить, или пустоту. Ошибка: устройства видели разные журналы.
    pub fn absorb(&mut self, memory: &[u8]) -> Result<Vec<u8>, String> {
        let memory = KeyLogMemoryProto::from_wire_bytes(memory).map_err(|e| e.to_string())?;
        self.0
            .absorb(memory)
            .map(|view| view.map(|view| view.encode_to_vec()).unwrap_or_default())
            .map_err(|e| e.to_string())
    }

    /// Каким журнал видит это устройство.
    #[must_use]
    pub fn view(&self) -> Vec<u8> {
        self.0.view().encode_to_vec()
    }

    #[must_use]
    pub fn size(&self) -> f64 {
        size_of(&self.0.view())
    }

    #[must_use]
    pub fn check_peer(&mut self, chain: &[u8], proof: &[u8]) -> LogVerdict {
        match (key_chain(chain), KeyLogProofProto::from_wire_bytes(proof)) {
            (Err(_), _) => LogVerdict::WrongKeys,
            (_, Err(_)) => LogVerdict::BrokenLog,
            (Ok(chain), Ok(proof)) => {
                verdict(self.0.check(&Subject::Peer(chain.current()), &proof))
            }
        }
    }

    /// Все ли записи о самом владельце сделаны им.
    #[must_use]
    pub fn check_owner(&mut self, account: &Account, proof: &[u8]) -> LogVerdict {
        let Ok(proof) = KeyLogProofProto::from_wire_bytes(proof) else {
            return LogVerdict::BrokenLog;
        };
        let versions: Vec<_> = account.0.chain().versions().cloned().collect();
        verdict(self.0.check(&Subject::Owner(&versions), &proof))
    }

    /// Нужно ли сверять журнал, который видел другой человек.
    #[must_use]
    pub fn needs_comparison(&self, theirs: &[u8]) -> bool {
        view(theirs).is_ok_and(|theirs| self.0.needs_comparison(&theirs))
    }

    #[must_use]
    pub fn compare(&mut self, theirs: &[u8], proof: &[u8]) -> LogVerdict {
        match (view(theirs), KeyLogProofProto::from_wire_bytes(proof)) {
            (Ok(theirs), Ok(proof)) => verdict(self.0.compare(&theirs, &proof)),
            _ => LogVerdict::BrokenLog,
        }
    }

    /// Проверяет один шаг журнала. Ошибка, если журнал успел вырасти и сверять не с чем.
    pub fn audit(&self, raw: &[u8]) -> Result<LogVerdict, String> {
        let audit = KeyLogAuditProto::from_wire_bytes(raw).map_err(|e| e.to_string())?;
        if audit.head.as_ref().map(|head| head.view()) != Some(self.0.view()) {
            return Err(input("журнал вырос")());
        }
        Ok(verdict(verify_audit(&self.0.view(), &audit)))
    }
}
