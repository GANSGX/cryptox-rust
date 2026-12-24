//! Ключи сервера, которые нельзя хранить вместе с базой.
//!
//! В папке секретов два файла: `storage.key` открывает базу, `service.key` открывает секрет
//! входа и ключи подписи журнала. В `systemd` обе записи удобно передать через
//! `LoadCredentialEncrypted=`: тогда на диске они заперты ключом TPM.

use crate::hex::{from_hex, to_hex};
use cryptox_storage::ServiceKey;
use rand_core::{OsRng, RngCore};
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

pub const STORAGE_KEY_FILE: &str = "storage.key";
pub const SERVICE_KEY_FILE: &str = "service.key";

pub struct ServerSecrets {
    pub storage_key: ServiceKey,
    pub service_key: ServiceKey,
}

impl ServerSecrets {
    /// Читает секреты. Новые создаются только вместе с новой базой: к существующей они
    /// не подойдут.
    pub fn load_or_create(dir: &Path, db: &Path) -> Result<Self, String> {
        let is_empty = [STORAGE_KEY_FILE, SERVICE_KEY_FILE]
            .iter()
            .all(|name| !dir.join(name).exists());
        if is_empty && db.exists() {
            return Err(format!(
                "база {} есть, а ключей к ней нет. Верните {STORAGE_KEY_FILE} и \
                 {SERVICE_KEY_FILE} в папку {}",
                db.display(),
                dir.display()
            ));
        }
        if is_empty {
            Self::create(dir)?;
        }
        Self::load(dir)
    }

    pub fn load(dir: &Path) -> Result<Self, String> {
        Ok(Self {
            storage_key: read_key(&dir.join(STORAGE_KEY_FILE))?,
            service_key: read_key(&dir.join(SERVICE_KEY_FILE))?,
        })
    }

    /// Создает оба ключа. Существующие файлы не заменяет.
    pub fn create(dir: &Path) -> Result<(), String> {
        create_private_dir(dir)?;
        for name in [STORAGE_KEY_FILE, SERVICE_KEY_FILE] {
            write_new_key(&dir.join(name), &random_key())?;
        }
        Ok(())
    }
}

#[must_use]
pub fn random_key() -> ServiceKey {
    let mut key = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(&mut *key);
    key
}

/// Доступ остается у владельца, системы и администраторов. Файлы внутри наследуют эти права.
#[cfg(windows)]
fn close_to_others(dir: &Path) -> Result<(), String> {
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let icacls = Path::new(&system).join(r"System32\icacls.exe");
    let change = |args: &[&str]| {
        let run = std::process::Command::new(&icacls)
            .arg(dir)
            .args(args)
            .output();
        let output = run.map_err(|e| e.to_string())?;
        if output.status.success() {
            return Ok(());
        }
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    };
    // Права, записанные у самой папки, `/grant:r` не убирает, поэтому сначала сброс
    change(&["/reset"])?;
    change(&[
        "/inheritance:r",
        "/grant:r",
        "*S-1-3-4:(OI)(CI)F",
        "*S-1-5-18:(OI)(CI)F",
        "*S-1-5-32-544:(OI)(CI)F",
    ])
}

fn create_private_dir(dir: &Path) -> Result<(), String> {
    #[cfg(windows)]
    let is_new = !dir.exists();
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
        .create(dir)
        .map_err(|e| format!("не удалось создать папку {}: {e}", dir.display()))?;
    #[cfg(windows)]
    if is_new && let Err(e) = close_to_others(dir) {
        // На дисках без прав доступа, например FAT32, закрыть папку нельзя
        tracing::warn!(error = %e, "папка ключей {} может быть открыта другим", dir.display());
    }
    Ok(())
}

pub fn write_new_key(file: &Path, key: &ServiceKey) -> Result<(), String> {
    let mut open = OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let text = Zeroizing::new(to_hex(&**key));
    open.open(file)
        .and_then(|mut out| {
            out.write_all(text.as_bytes())?;
            out.sync_all()
        })
        .map_err(|e| format!("не удалось создать файл ключа {}: {e}", file.display()))
}

pub fn read_key(file: &Path) -> Result<ServiceKey, String> {
    let raw = match fs::read_to_string(file) {
        Ok(raw) => Zeroizing::new(raw),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(format!("нет файла ключа {}", file.display()));
        }
        Err(e) => return Err(format!("файл ключа {} не читается: {e}", file.display())),
    };
    check_permissions(file)?;
    from_hex(&raw)
        .map(Zeroizing::new)
        .ok_or_else(|| format!("файл ключа {} поврежден", file.display()))
}

#[cfg(unix)]
fn check_permissions(file: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(file)
        .map_err(|e| format!("файл ключа {} не читается: {e}", file.display()))?
        .permissions()
        .mode();
    if mode & 0o007 == 0 {
        return Ok(());
    }
    Err(format!(
        "файл ключа {} доступен всем пользователям системы, выполните chmod 600",
        file.display()
    ))
}

#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)]
const fn check_permissions(_file: &Path) -> Result<(), String> {
    Ok(())
}

/// Лежат ли секреты там же, где база: тогда их украдут вместе.
pub fn is_beside_database(dir: &Path, db: &Path) -> bool {
    let absolute = |path: &Path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let db_dir = absolute(db)
        .parent()
        .map_or_else(PathBuf::new, Path::to_path_buf);
    absolute(dir).starts_with(db_dir)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_created_once_and_never_replaced_for_an_existing_database() {
        let root = tempfile::tempdir().unwrap();
        let (dir, db) = (root.path().join("secrets"), root.path().join("a.redb"));
        let load = || ServerSecrets::load_or_create(&dir, &db);
        let first = load().unwrap();
        assert_ne!(*first.storage_key, *first.service_key);
        assert_eq!(*load().unwrap().storage_key, *first.storage_key);
        assert!(ServerSecrets::create(&dir).is_err());

        // Потерянный ключ не заменяется новым молча
        fs::remove_file(dir.join(SERVICE_KEY_FILE)).unwrap();
        assert!(load().is_err());
        fs::write(&db, b"data").unwrap();
        fs::remove_file(dir.join(STORAGE_KEY_FILE)).unwrap();
        assert!(load().is_err());
        assert!(!dir.join(STORAGE_KEY_FILE).exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_new_key_folder_is_closed_to_other_users() {
        let root = tempfile::tempdir().unwrap();
        // Без прав для наследования Windows записывает создателя у самой новой папки
        let owner = format!("{}:F", std::env::var("USERNAME").unwrap());
        let closed = std::process::Command::new("icacls")
            .arg(root.path())
            .args(["/inheritance:r", "/grant:r", &owner])
            .output();
        assert!(closed.unwrap().status.success());
        let dir = root.path().join("secrets");
        ServerSecrets::create(&dir).unwrap();
        for path in [dir.clone(), dir.join(STORAGE_KEY_FILE)] {
            let shown = std::process::Command::new("icacls").arg(&path).output();
            let rights = String::from_utf8_lossy(&shown.unwrap().stdout).into_owned();
            // Владелец, система и администраторы, больше никого
            assert_eq!(rights.matches("(F)").count(), 3, "{rights}");
            assert_eq!(rights.matches(":(").count(), 3, "{rights}");
        }
        assert!(ServerSecrets::load(&dir).is_ok());
    }

    #[test]
    fn secrets_next_to_the_database_are_recognised() {
        for (dir, db, expected) in [
            ("data/secrets", "data/a.redb", true),
            ("data", "data/a.redb", true),
            ("data/../data/s", "data/a.redb", true),
            ("secrets", "data/a.redb", false),
        ] {
            let is_beside = is_beside_database(Path::new(dir), Path::new(db));
            assert_eq!(is_beside, expected, "{dir} {db}");
        }
    }
}
