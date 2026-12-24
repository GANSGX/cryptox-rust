//! Кто, кроме сервера, может прочитать файлы ключей.

use std::path::Path;

/// Файл сервера закрыт от всех остальных. Файл, который выдал `root`, может читать и группа:
/// так ключи передает `systemd`. То же правило у `PostgreSQL`.
#[cfg(any(unix, test))]
const fn is_private(mode: u32, owner: u32) -> bool {
    let forbidden = if owner == 0 { 0o027 } else { 0o077 };
    mode & forbidden == 0
}

#[cfg(unix)]
pub fn check(file: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let info = std::fs::metadata(file)
        .map_err(|e| format!("файл ключа {} не читается: {e}", file.display()))?;
    if is_private(info.mode(), info.uid()) {
        return Ok(());
    }
    Err(format!(
        "файл ключа {} доступен другим пользователям системы, выполните chmod 600",
        file.display()
    ))
}

/// Права на Windows обычно достались файлу от папки, поэтому сервер не отказывается работать,
/// а закрывает его сам.
#[cfg(windows)]
#[allow(clippy::unnecessary_wraps)]
pub fn check(file: &Path) -> Result<(), String> {
    let closed = windows::is_open_to_everyone(file).and_then(|is_open| {
        if is_open {
            tracing::warn!("файл ключа {} был открыт другим, закрываю", file.display());
            windows::close_file(file)?;
        }
        Ok(())
    });
    if let Err(e) = closed {
        tracing::warn!(error = %e, "файл ключа {} может быть открыт другим", file.display());
    }
    Ok(())
}

#[cfg(windows)]
pub use windows::close_dir;

#[cfg(windows)]
mod windows {
    use std::{
        ffi::OsStr,
        path::{Path, PathBuf},
        process::Command,
    };

    const SYSTEM: &str = "*S-1-5-18";
    const ADMINISTRATORS: &str = "*S-1-5-32-544";
    /// Все, вошедшие в систему и пользователи компьютера.
    const BROAD_GROUPS: [&str; 3] = ["*S-1-1-0", "*S-1-5-11", "*S-1-5-32-545"];

    fn run(program: &str, args: &[&OsStr]) -> Result<String, String> {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let program = PathBuf::from(root).join("System32").join(program);
        let output = Command::new(program)
            .args(args)
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }

    fn icacls(path: &Path, args: &[&str]) -> Result<String, String> {
        let mut all = vec![path.as_os_str()];
        all.extend(args.iter().map(OsStr::new));
        run("icacls.exe", &all)
    }

    /// Права, записанные у самого пути, `/grant:r` не убирает, поэтому сначала сброс.
    fn replace_rights(path: &Path, rights: [&str; 3]) -> Result<(), String> {
        icacls(path, &["/reset"])?;
        let [first, second, third] = rights;
        icacls(path, &["/inheritance:r", "/grant:r", first, second, third]).map(|_| ())
    }

    /// Доступ остается у владельца, системы и администраторов. Файлы внутри наследуют эти права.
    pub fn close_dir(dir: &Path) -> Result<(), String> {
        let inherited = |who: &str| format!("{who}:(OI)(CI)F");
        let rights = ["*S-1-3-4", SYSTEM, ADMINISTRATORS].map(inherited);
        replace_rights(dir, rights.each_ref().map(String::as_str))
    }

    /// Файл мог создать кто-то другой, поэтому доступ получает тот, под кем работает сервер.
    pub(super) fn close_file(file: &Path) -> Result<(), String> {
        let shown = run(
            "whoami.exe",
            &["/user", "/fo", "csv", "/nh"].map(OsStr::new),
        )?;
        let me = shown
            .split('"')
            .find(|part| part.starts_with("S-1-"))
            .ok_or("пользователь сервера не определен")?;
        let me = format!("*{me}");
        let rights = [me.as_str(), SYSTEM, ADMINISTRATORS].map(|who| format!("{who}:F"));
        replace_rights(file, rights.each_ref().map(String::as_str))
    }

    /// Текст ответа зависит от языка системы, но путь в нем есть, только если группа найдена.
    pub(super) fn is_open_to_everyone(file: &Path) -> Result<bool, String> {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        for group in BROAD_GROUPS {
            if icacls(file, &["/findsid", group])?.contains(&*name) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    #[cfg(test)]
    #[allow(clippy::unwrap_used)]
    mod tests {
        use super::*;

        #[test]
        fn a_key_that_others_could_read_is_closed_and_stays_readable_for_the_server() {
            let root = tempfile::tempdir().unwrap();
            for (name, is_inherited) in [("own.key", false), ("inherited.key", true)] {
                let dir = root.path().join(name.replace(".key", ""));
                std::fs::create_dir(&dir).unwrap();
                if is_inherited {
                    icacls(&dir, &["/grant", "*S-1-5-32-545:(OI)(CI)R"]).unwrap();
                }
                let file = dir.join(name);
                std::fs::write(&file, b"key").unwrap();
                if !is_inherited {
                    icacls(&file, &["/grant", "*S-1-1-0:R"]).unwrap();
                }
                assert!(is_open_to_everyone(&file).unwrap(), "{name}");
                super::super::check(&file).unwrap();
                assert!(!is_open_to_everyone(&file).unwrap(), "{name}");
                assert_eq!(std::fs::read(&file).unwrap(), b"key");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_private;

    #[test]
    fn a_key_is_readable_only_by_the_server() {
        for (mode, owner, expected) in [
            (0o100_600, 1_000, true),
            (0o100_400, 1_000, true),
            (0o100_640, 1_000, false),
            (0o100_604, 1_000, false),
            (0o100_440, 0, true),
            (0o100_460, 0, false),
            (0o100_444, 0, false),
        ] {
            assert_eq!(is_private(mode, owner), expected, "{mode:o} {owner}");
        }
    }
}
