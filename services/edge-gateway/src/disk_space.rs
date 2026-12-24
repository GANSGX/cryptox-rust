//! Запас свободного места. На полном диске база не смогла бы даже удалять, поэтому заранее
//! останавливаются операции, от которых она растет. Вход, чтение и удаление продолжают работать.
//!
//! Удаленное освобождает место внутри файла базы, а сам файл не уменьшается. Точный размер этого
//! места redb без обхода всей базы не сообщает, поэтому он оценивается с запасом: по росту файла,
//! записанному и удаленному. Пока оно есть, новое принимается и на почти полном диске.

use crate::state::GatewayState;
use cryptox_proto::ClientWireOp;
use cryptox_storage::DiskTraffic;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

/// Чаще спрашивать систему незачем: за это время запас не израсходовать.
const REFRESH_MS: u64 = 2_000;

/// Столько свободного места внутри файла хватает на записи, которые уже идут, и на удаление.
const MIN_ROOM_BYTES: u64 = 16 * 1024 * 1024;
/// Запись занимает на страницах базы не больше чем вдвое.
const PAGE_OVERHEAD: u64 = 2;
/// Файл базы растет удвоением, а большой сразу на столько.
const MAX_GROWTH_BYTES: u64 = 4 * 1024 * 1024 * 1024;

pub const DISK_IS_FULL: &str = "На сервере заканчивается место, попробуйте позже";

pub struct DiskSpace {
    db: PathBuf,
    min_free_bytes: u64,
    seen: Mutex<Seen>,
}

/// Состояние диска при последней проверке.
#[derive(Clone, Copy)]
struct Seen {
    checked_ms: u64,
    free_bytes: u64,
    db_bytes: u64,
    /// Сколько места свободно внутри файла базы. Оценка снизу.
    room: u64,
    traffic: DiskTraffic,
}

impl Seen {
    fn room_after(&self, now: DiskTraffic) -> u64 {
        let written = now.written.saturating_sub(self.traffic.written);
        let removed = now.removed.saturating_sub(self.traffic.removed);
        (self.room.saturating_add(removed)).saturating_sub(written.saturating_mul(PAGE_OVERHEAD))
    }

    /// Учитывает, что файл базы мог вырасти: новое место в нем свободно.
    fn update(&mut self, traffic: DiskTraffic, db_bytes: u64) {
        let growth = db_bytes.saturating_sub(self.db_bytes);
        self.room = self.room_after(traffic).saturating_add(growth);
        self.traffic = traffic;
        self.db_bytes = db_bytes;
    }
}

fn dir_of(file: &Path) -> &Path {
    file.parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn size_of_file(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |file| file.len())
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
        let seen = Seen {
            checked_ms: 0,
            free_bytes: u64::MAX,
            db_bytes: size_of_file(&db),
            room: 0,
            traffic: DiskTraffic::default(),
        };
        Self {
            db,
            min_free_bytes,
            seen: Mutex::new(seen),
        }
    }

    /// Обновляет сведения о диске, если они устарели. `traffic` нужен для оценки места в файле.
    fn look(&self, traffic: Option<DiskTraffic>) -> MutexGuard<'_, Seen> {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let now_ms = GatewayState::now_ms();
        if now_ms.saturating_sub(seen.checked_ms) >= REFRESH_MS {
            match fs4::available_space(dir_of(&self.db)) {
                Ok(free) => seen.free_bytes = free,
                Err(e) => tracing::error!(error = %e, "свободное место не определено"),
            }
            if let Some(traffic) = traffic {
                seen.checked_ms = now_ms;
                seen.update(traffic, size_of_file(&self.db));
            }
        }
        seen
    }

    /// Свободное место на диске с базой.
    pub fn free_bytes(&self) -> u64 {
        self.look(None).free_bytes
    }

    /// Пора ли отказывать в новых записях.
    pub fn is_low(&self, traffic: DiskTraffic) -> bool {
        let seen = self.look(Some(traffic));
        if seen.room_after(traffic) >= MIN_ROOM_BYTES {
            return false;
        }
        // Следующая запись может увеличить файл. Если места на это не хватит, база остановится
        let growth = seen.db_bytes.min(MAX_GROWTH_BYTES);
        seen.free_bytes < self.min_free_bytes.saturating_add(growth)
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

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;

    #[test]
    fn room_inside_the_file_grows_with_it_and_with_deleted_files() {
        let mut seen = Seen {
            checked_ms: 0,
            free_bytes: 0,
            db_bytes: 100 * MB,
            room: 0,
            traffic: DiskTraffic::default(),
        };
        let mut now = DiskTraffic {
            written: 10 * MB,
            removed: 0,
        };
        assert_eq!(seen.room_after(now), 0);
        // Файл удвоился, и половина его свободна
        seen.update(now, 200 * MB);
        assert_eq!(seen.room_after(now), 100 * MB);
        now.written += 40 * MB;
        assert_eq!(seen.room_after(now), 20 * MB);
        seen.update(now, 200 * MB);
        now.written += 30 * MB;
        assert_eq!(seen.room_after(now), 0);
        seen.update(now, 200 * MB);
        now.removed += 25 * MB;
        assert_eq!(seen.room_after(now), 25 * MB);
    }
}
