//! Запас свободного места. На полном диске база не смогла бы даже удалять, поэтому заранее
//! останавливаются операции, от которых она растет. Вход, чтение и удаление продолжают работать.

use crate::state::GatewayState;
use cryptox_proto::ClientWireOp;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

/// Чаще спрашивать систему незачем: за это время запас не израсходовать.
const REFRESH_MS: u64 = 2_000;

pub const DISK_IS_FULL: &str = "На сервере заканчивается место, попробуйте позже";

pub struct DiskSpace {
    db: PathBuf,
    min_free_bytes: u64,
    free_bytes: AtomicU64,
    checked_ms: AtomicU64,
}

fn dir_of(file: &Path) -> &Path {
    file.parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// Увеличивает ли эта операция базу.
#[must_use]
pub const fn needs_space(op: ClientWireOp) -> bool {
    matches!(
        op,
        ClientWireOp::StartRegister
            | ClientWireOp::FinishRegister
            | ClientWireOp::SendChatMessage
            | ClientWireOp::EditChatMessage
            | ClientWireOp::UploadMediaChunk
            | ClientWireOp::PublishChatKey
            | ClientWireOp::StorePrivateData
    )
}

impl DiskSpace {
    #[must_use]
    pub fn new(db: PathBuf, min_free_bytes: u64) -> Self {
        Self {
            db,
            min_free_bytes,
            free_bytes: AtomicU64::new(u64::MAX),
            checked_ms: AtomicU64::new(0),
        }
    }

    /// Свободное место на диске с базой.
    pub fn free_bytes(&self) -> u64 {
        let now_ms = GatewayState::now_ms();
        let checked = self.checked_ms.load(Ordering::Relaxed);
        if now_ms.saturating_sub(checked) >= REFRESH_MS {
            self.checked_ms.store(now_ms, Ordering::Relaxed);
            match fs4::available_space(dir_of(&self.db)) {
                Ok(free) => self.free_bytes.store(free, Ordering::Relaxed),
                Err(e) => tracing::error!(error = %e, "свободное место не определено"),
            }
        }
        self.free_bytes.load(Ordering::Relaxed)
    }

    pub fn is_low(&self) -> bool {
        self.free_bytes() < self.min_free_bytes
    }

    /// Поместится ли копия базы так, чтобы запас остался и на том диске.
    pub fn check_backup(&self, dir: &Path) -> io::Result<()> {
        let needed = fs::metadata(&self.db)?
            .len()
            .saturating_add(self.min_free_bytes);
        if fs4::available_space(dir)? < needed {
            return Err(io::Error::new(
                io::ErrorKind::StorageFull,
                "для резервной копии не хватает места",
            ));
        }
        Ok(())
    }
}
