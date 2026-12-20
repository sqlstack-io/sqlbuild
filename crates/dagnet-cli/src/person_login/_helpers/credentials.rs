//! Prefer the OS credential store; the headless Linux fallback is one owner-only 0600 file.

use crate::person_login::models::CredentialStore;

fn headless_linux() -> bool {
    cfg!(target_os = "linux")
        && std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none()
        && std::env::var_os("XDG_RUNTIME_DIR").is_none()
}

impl CredentialStore {
    /// Read the encoded session for this origin, if present.
    pub fn load(self, origin: &str) -> Result<Option<String>, std::io::Error> {
        let encoded = match keyring::Entry::new(self.service, origin)
            .and_then(|entry| entry.get_password())
        {
            Ok(value) => Some(value),
            Err(keyring::Error::NoEntry) => self.private_file(origin, None)?,
            Err(keyring::Error::PlatformFailure(_)) if headless_linux() => {
                self.private_file(origin, None)?
            }
            Err(_) => {
                return Err(std::io::Error::other(
                    "OS credential store could not be read; unlock it before retrying",
                ));
            }
        };
        Ok(encoded)
    }

    /// Return true for OS storage or false for a private fallback file.
    pub fn save(self, origin: &str, encoded: &str) -> Result<bool, std::io::Error> {
        match keyring::Entry::new(self.service, origin)
            .and_then(|entry| entry.set_password(encoded))
        {
            Ok(()) => {
                self.remove_file(origin)?;
                Ok(true)
            }
            Err(keyring::Error::PlatformFailure(_)) if headless_linux() => {
                self.private_file(origin, Some(encoded))?;
                Ok(false)
            }
            Err(_) => Err(std::io::Error::other(
                "OS credential store rejected persistence; unlock it before retrying",
            )),
        }
    }

    /// Clear both the OS entry and any fallback file.
    pub fn remove(self, origin: &str) -> Result<(), std::io::Error> {
        let removed = match keyring::Entry::new(self.service, origin)
            .and_then(|entry| entry.delete_credential())
        {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(keyring::Error::PlatformFailure(_)) if headless_linux() => Ok(()),
            Err(_) => Err(std::io::Error::other(
                "OS credential store cleanup could not be confirmed",
            )),
        };
        self.remove_file(origin)?;
        removed
    }

    #[cfg(target_os = "linux")]
    fn path(
        self,
        origin: &str,
        create: bool,
    ) -> Result<Option<std::path::PathBuf>, std::io::Error> {
        use std::os::unix::fs::DirBuilderExt;
        let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) else {
            return if create {
                Err(std::io::Error::other(
                    "a user home directory is required for credential storage",
                ))
            } else {
                Ok(None)
            };
        };
        let directory = std::path::PathBuf::from(home).join(self.directory);
        if !directory.is_absolute() {
            return Err(std::io::Error::other(
                "the credential home directory must be absolute",
            ));
        }
        if create {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&directory)?;
        }
        Ok(Some(directory.join(format!(
            "{}.json",
            blake3::hash(origin.as_bytes()).to_hex()
        ))))
    }

    #[cfg(target_os = "linux")]
    fn private_file(
        self,
        origin: &str,
        encoded: Option<&str>,
    ) -> Result<Option<String>, std::io::Error> {
        use std::io::{Read, Write};
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        let Some(path) = self.path(origin, encoded.is_some())? else {
            return Ok(None);
        };
        if let Some(encoded) = encoded {
            let mut bytes = [0_u8; 16];
            getrandom::fill(&mut bytes).map_err(std::io::Error::other)?;
            let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::from_bytes(bytes)));
            let result = (|| {
                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&temporary)?;
                file.write_all(encoded.as_bytes())?;
                file.sync_all()?;
                std::fs::rename(&temporary, &path)
            })();
            if result.is_err() {
                let _ = std::fs::remove_file(&temporary);
            }
            result?;
            return Ok(None);
        }
        let mut file = match std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(&path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let metadata = file.metadata()?;
        if !metadata.is_file()
            || metadata.uid() != rustix::process::geteuid().as_raw()
            || metadata.mode() & 0o077 != 0
        {
            return Err(std::io::Error::other(
                "CLI credential file must be owned by you and accessible only to you",
            ));
        }
        let mut encoded = String::new();
        file.read_to_string(&mut encoded)?;
        Ok(Some(encoded))
    }

    #[cfg(target_os = "linux")]
    fn remove_file(self, origin: &str) -> Result<bool, std::io::Error> {
        let Some(path) = self.path(origin, false)? else {
            return Ok(false);
        };
        match std::fs::remove_file(path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn private_file(
        self,
        _origin: &str,
        encoded: Option<&str>,
    ) -> Result<Option<String>, std::io::Error> {
        match encoded {
            None => Ok(None),
            Some(_) => Err(std::io::Error::other(
                "an available OS credential store is required on this platform",
            )),
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn remove_file(self, _origin: &str) -> Result<bool, std::io::Error> {
        Ok(false)
    }
}
