//! Резервные копии по расписанию: снимаются на ходу, лишние старые удаляются.

use crate::{disk_space::DiskSpace, state::GatewayState};
use cryptox_storage::EncryptedStorageEngine;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Mutex, TryLockError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::UNIX_EPOCH,
};

const PREFIX: &str = "cryptox-";
const SUFFIX: &str = ".redb";
const DAY_SECONDS: u64 = 86_400;

#[derive(Clone, Debug)]
pub struct BackupOptions {
    pub dir: PathBuf,
    pub every_ms: u64,
    /// Сколько последних копий хранить.
    pub keep: usize,
}

pub struct Backups {
    options: BackupOptions,
    running: Mutex<()>,
    is_stopping: AtomicBool,
    last_success_ms: AtomicU64,
    /// Копии, снятые раньше, уже не годятся.
    outdated_before_ms: AtomicU64,
}

/// Дата по Гринвичу для имени файла: `20261223-165315`. Такие имена сортируются по времени.
fn stamp(now_ms: u64) -> String {
    let seconds = now_ms / 1_000;
    let time = seconds % DAY_SECONDS;
    // Год считается с марта, тогда високосный день последний и месяцы идут без исключений
    let days = seconds / DAY_SECONDS + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = era * 400 + year_of_era + u64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        time / 3_600,
        time / 60 % 60,
        time % 60
    )
}

fn is_backup_name(name: &str) -> bool {
    name.strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_suffix(SUFFIX))
        .is_some_and(|date| {
            date.len() == 15
                && date.bytes().enumerate().all(|(at, b)| {
                    if at == 8 {
                        b == b'-'
                    } else {
                        b.is_ascii_digit()
                    }
                })
        })
}

/// Копии в папке, от старых к новым. Чужие файлы не трогаем.
pub fn list(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name().to_str().is_some_and(is_backup_name) {
            found.push(entry.path());
        }
    }
    found.sort_unstable();
    Ok(found)
}

fn modified_ms(path: &Path) -> Option<u64> {
    let age = fs::metadata(path).ok()?.modified().ok()?;
    let since = age.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

impl Backups {
    /// Недоступная папка останавливает запуск: иначе о копиях вспомнят, когда они понадобятся.
    pub fn open(options: BackupOptions) -> Result<Self, String> {
        let failed = |e: io::Error| format!("папка копий {}: {e}", options.dir.display());
        fs::create_dir_all(&options.dir).map_err(failed)?;
        let newest = list(&options.dir).map_err(failed)?.pop();
        let last = newest.and_then(|path| modified_ms(&path)).unwrap_or(0);
        Ok(Self {
            options,
            running: Mutex::new(()),
            is_stopping: AtomicBool::new(false),
            last_success_ms: AtomicU64::new(last),
            outdated_before_ms: AtomicU64::new(0),
        })
    }

    /// Базу восстановили из копии. Прежние копии знают об этом только вместе со списком
    /// восстановлений из папки ключей, а он может потеряться, поэтому новая копия нужна сразу.
    pub fn note_restore(&self, restored_at_ms: u64) {
        self.outdated_before_ms
            .store(restored_at_ms, Ordering::Relaxed);
    }

    pub fn is_due(&self, now_ms: u64) -> bool {
        let last = self.last_success_ms();
        last < self.outdated_before_ms.load(Ordering::Relaxed)
            || now_ms.saturating_sub(last) >= self.options.every_ms
    }

    /// Ноль, если копий еще не было.
    pub fn last_success_ms(&self) -> u64 {
        self.last_success_ms.load(Ordering::Relaxed)
    }

    /// Прерывает копирование, чтобы сервер остановился сразу.
    pub fn stop(&self) {
        self.is_stopping.store(true, Ordering::Relaxed);
    }

    /// Снимает копию. Вторая одновременно не начинается.
    pub fn run(
        &self,
        storage: &EncryptedStorageEngine,
        disk: &DiskSpace,
    ) -> Result<PathBuf, String> {
        let _running = match self.running.try_lock() {
            Err(TryLockError::WouldBlock) => return Err("копия уже снимается".to_string()),
            Err(TryLockError::Poisoned(broken)) => broken.into_inner(),
            Ok(guard) => guard,
        };
        disk.check_backup(&self.options.dir)
            .map_err(|e| e.to_string())?;
        let now_ms = GatewayState::now_ms();
        let name = format!("{PREFIX}{}{SUFFIX}", stamp(now_ms));
        let path = self.options.dir.join(name);
        let info = storage
            .backup_to(&path, now_ms, &self.is_stopping)
            .map_err(|e| e.to_string())?;
        self.last_success_ms.store(now_ms, Ordering::Relaxed);
        tracing::info!(records = info.records, file = %path.display(), "резервная копия готова");
        if let Err(e) = self.remove_old() {
            tracing::error!(error = %e, "старые копии не удалены");
        }
        Ok(path)
    }

    fn remove_old(&self) -> io::Result<()> {
        let all = list(&self.options.dir)?;
        let extra = all.len().saturating_sub(self.options.keep.max(1));
        all.iter().take(extra).try_for_each(fs::remove_file)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_readable_and_sorted() {
        for (ms, expected) in [
            (0, "19700101-000000"),
            (951_782_400_000, "20000229-000000"),
            (1_798_761_599_999, "20261231-235959"),
            (1_798_761_600_000, "20270101-000000"),
            (4_107_542_400_000, "21000301-000000"),
        ] {
            assert_eq!(stamp(ms), expected);
        }
        assert!(is_backup_name("cryptox-20261223-165315.redb"));
        for other in [
            "cryptox-20261223-165315.partial",
            "cryptox-main.redb",
            "cryptox-2026122311653150.redb",
        ] {
            assert!(!is_backup_name(other), "{other}");
        }
    }

    #[test]
    fn only_the_last_copies_are_kept_and_other_files_stay() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("copies");
        let options = BackupOptions {
            dir: dir.clone(),
            every_ms: 1_000_000,
            keep: 2,
        };
        let backups = Backups::open(options.clone()).unwrap();
        assert!(backups.is_due(GatewayState::now_ms()));
        for name in [
            "cryptox-20200101-000000.redb",
            "cryptox-20210101-000000.redb",
            "family-photos.redb",
        ] {
            fs::write(dir.join(name), b"x").unwrap();
        }
        let db = root.path().join("a.redb");
        let storage = EncryptedStorageEngine::open_or_create(&db, &[1; 32], 64).unwrap();
        let full = DiskSpace::new(db.clone(), u64::MAX);
        assert!(full.is_low(storage.disk_traffic()) && backups.run(&storage, &full).is_err());
        let made = backups.run(&storage, &DiskSpace::new(db, 0)).unwrap();
        assert_eq!(
            list(&dir).unwrap(),
            [dir.join("cryptox-20210101-000000.redb"), made]
        );
        assert!(dir.join("family-photos.redb").exists());
        assert!(!backups.is_due(GatewayState::now_ms()));
        // После перезапуска расписание не начинается заново
        let reopened = Backups::open(options).unwrap();
        assert!(!reopened.is_due(GatewayState::now_ms()));
        reopened.note_restore(GatewayState::now_ms() + 1);
        assert!(reopened.is_due(GatewayState::now_ms()));
    }
}
