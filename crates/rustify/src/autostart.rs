//! The per-user Run command is the only persisted startup preference.
use std::{io, path::Path};
use windows_registry::CURRENT_USER;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Melora";
const LEGACY_NAME: &str = "Rustify";
const NORMAL: &str = "--autostart";
const MINIMIZED: &str = "--autostart-minimized";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    Normal,
    Minimized,
}

impl Mode {
    pub fn from_arg(arg: Option<&str>) -> Self {
        match arg {
            Some(NORMAL) => Self::Normal,
            Some(MINIMIZED) => Self::Minimized,
            _ => Self::Off,
        }
    }

    pub fn current() -> io::Result<Self> {
        read(RUN, &std::env::current_exe()?)
    }

    pub fn apply(self) -> io::Result<()> {
        write(RUN, &std::env::current_exe()?, self)
    }
}

fn parse(value: &str) -> Option<(&str, &str)> {
    value.strip_prefix('"')?.split_once("\" ")
}

fn command(path: &Path, mode: Mode) -> io::Result<Option<String>> {
    let arg = match mode {
        Mode::Off => return Ok(None),
        Mode::Normal => NORMAL,
        Mode::Minimized => MINIMIZED,
    };
    let path = path.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    let command = format!("\"{path}\" {arg}");
    if command.encode_utf16().count() > 260 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(Some(command))
}

fn read(key: &str, exe: &Path) -> io::Result<Mode> {
    let key_handle = match CURRENT_USER.open(key) {
        Ok(key) => key,
        Err(error) => {
            let error = io::Error::from(error);
            return if error.kind() == io::ErrorKind::NotFound {
                Ok(Mode::Off)
            } else {
                Err(error)
            };
        }
    };
    // Read the new value first, then the legacy value so upgrades retain the
    // user's startup choice until the new Melora entry is written.
    for name in [NAME, LEGACY_NAME] {
        let value = match key_handle.get_string(name) {
            Ok(value) => value,
            Err(error) => {
                let error = io::Error::from(error);
                if error.kind() == io::ErrorKind::NotFound {
                    continue;
                }
                return Err(error);
            }
        };
        let Some((path, arg)) = parse(&value) else { continue };
        if crate::setup::same_target(Path::new(path), exe) {
            return Ok(Mode::from_arg(Some(arg)));
        }
    }
    Ok(Mode::Off)
}

fn write(key: &str, exe: &Path, mode: Mode) -> io::Result<()> {
    if let Some(command) = command(exe, mode)? {
        let key_handle = CURRENT_USER.create(key)?;
        key_handle.set_string(NAME, command)?;
        // Migrate only this executable's old entry; another portable install
        // may still legitimately own it.
        if let Ok(old) = key_handle.get_string(LEGACY_NAME) {
            if parse(&old).is_some_and(|(path, _)| crate::setup::same_target(Path::new(path), exe)) {
                key_handle.remove_value(LEGACY_NAME)?;
            }
        }
        return Ok(());
    }
    // An installed copy and a portable copy may coexist. Remove only entries
    // that point to this executable, under both the current and legacy names.
    let key_handle = match CURRENT_USER.options().read().write().open(key) {
        Ok(key) => key,
        Err(error) => {
            let error = io::Error::from(error);
            return if error.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(error) };
        }
    };
    for name in [NAME, LEGACY_NAME] {
        if let Ok(value) = key_handle.get_string(name) {
            if parse(&value).is_some_and(|(path, _)| crate::setup::same_target(Path::new(path), exe)) {
                key_handle.remove_value(name)?;
            }
        }
    }
    Ok(())
}

pub fn clear_for(exe: &Path) -> io::Result<()> {
    write(RUN, exe, Mode::Off)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_and_update_launches_are_not_autostart() {
        for arg in [
            None,
            Some("--replace-instance"),
            Some("--install"),
            Some("--uninstall"),
        ] {
            assert_eq!(Mode::from_arg(arg), Mode::Off);
        }
    }

    #[test]
    fn parses_and_formats_the_run_command() {
        let value = r#""D:\Музыка и видео\Rustify portable.exe" --autostart-minimized"#;
        let (path, arg) = parse(value).unwrap();
        assert_eq!(
            Path::new(path),
            Path::new(r"D:\Музыка и видео\Rustify portable.exe")
        );
        assert_eq!(Mode::from_arg(Some(arg)), Mode::Minimized);
        assert_eq!(parse(r"C:\Rustify.exe --autostart"), None);
        assert_eq!(parse(r#""C:\Rustify.exe""#), None);
        assert_eq!(
            command(Path::new(r"C:\Rustify.exe"), Mode::Off).unwrap(),
            None
        );
        assert_eq!(
            command(Path::new(r"C:\Rustify\Rustify.exe"), Mode::Normal)
                .unwrap()
                .as_deref(),
            Some(r#""C:\Rustify\Rustify.exe" --autostart"#)
        );
        let long = format!(r"C:\{}\Rustify.exe", "a".repeat(260));
        assert!(command(Path::new(&long), Mode::Normal).is_err());
    }

    #[test]
    fn legacy_rustify_startup_value_is_migrated_without_touching_other_installs() -> io::Result<()> {
        let key = format!(r"Software\\MeloraMigrationTest-{}", uuid::Uuid::new_v4());
        let installed = Path::new(r"C:\\Program Files\\Melora\\Melora.exe");
        let portable = Path::new(r"D:\\Melora portable\\Melora.exe");
        let legacy = command(installed, Mode::Minimized)?.unwrap();
        CURRENT_USER.create(&key)?.set_string(LEGACY_NAME, legacy.clone())?;

        assert_eq!(read(&key, installed)?, Mode::Minimized);
        write(&key, installed, Mode::Normal)?;
        let values = CURRENT_USER.open(&key)?;
        assert_eq!(values.get_string(NAME)?, command(installed, Mode::Normal)?.unwrap());
        assert!(values.get_string(LEGACY_NAME).is_err());

        let other = command(portable, Mode::Minimized)?.unwrap();
        CURRENT_USER.create(&key)?.set_string(LEGACY_NAME, other.clone())?;
        write(&key, installed, Mode::Off)?;
        assert_eq!(CURRENT_USER.open(&key)?.get_string(LEGACY_NAME)?, other);
        CURRENT_USER.remove_tree(key)?;
        Ok(())
    }

    #[test]
    fn startup_round_trip() -> io::Result<()> {
        let key = format!(r"Software\\MeloraAutostartTest-{}", uuid::Uuid::new_v4());
        let root = std::env::temp_dir().join(format!("melora-autostart-{}", uuid::Uuid::new_v4()));
        let installed_dir = root.join("installed");
        let portable_dir = root.join("portable");
        std::fs::create_dir_all(&installed_dir)?;
        std::fs::create_dir_all(&portable_dir)?;
        let installed = installed_dir.join("Melora.exe");
        let portable = portable_dir.join("Melora.exe");
        std::fs::write(&installed, b"")?;
        std::fs::write(&portable, b"")?;

        assert_eq!(read(&key, &installed)?, Mode::Off);
        write(&key, &installed, Mode::Normal)?;
        assert_eq!(read(&key, &installed)?, Mode::Normal);

        // A portable copy replaces the single Run entry, but uninstalling the
        // installed copy must not remove the portable copy's command.
        write(&key, &portable, Mode::Minimized)?;
        assert_eq!(read(&key, &installed)?, Mode::Off);
        assert_eq!(read(&key, &portable)?, Mode::Minimized);
        write(&key, &installed, Mode::Off)?;
        assert_eq!(read(&key, &portable)?, Mode::Minimized);
        assert_eq!(
            CURRENT_USER.open(&key)?.get_string(NAME)?,
            format!("\\"{}\\" --autostart-minimized", portable.display())
        );

        write(&key, &portable, Mode::Off)?;
        write(&key, &portable, Mode::Off)?;
        assert_eq!(read(&key, &portable)?, Mode::Off);
        assert!(CURRENT_USER.open(&key)?.get_string(NAME).is_err());
        CURRENT_USER.remove_tree(key)?;
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
