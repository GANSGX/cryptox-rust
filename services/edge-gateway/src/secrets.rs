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

fn create_private_dir(dir: &Path) -> Result<(), String> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
        .create(dir)
        .map_err(|e| format!("не удалось создать папку {}: {e}", dir.display()))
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
