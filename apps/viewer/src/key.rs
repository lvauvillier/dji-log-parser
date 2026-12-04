//! Where the user's DJI API key is kept: the system keychain on the desktop, the browser's local
//! storage on the web (their own key, in their own browser). On the desktop, `DJI_API_KEY` is
//! read when the keychain has none, as the CLI does.
//!
//! A debug build keeps it in a file only the user can read instead: each build is a new binary,
//! which macOS's keychain would ask the user to allow again on every run.
//!
//! The key goes from here to the backend's keychain provider, nowhere else: never in a command,
//! a log or a message.

use std::fmt;

/// Where the key came from
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    #[cfg_attr(
        all(target_arch = "wasm32", not(test)),
        expect(dead_code, reason = "desktop only")
    )]
    Keychain,
    #[cfg_attr(not(target_arch = "wasm32"), expect(dead_code, reason = "web only"))]
    Browser,
    #[cfg_attr(target_arch = "wasm32", expect(dead_code, reason = "desktop only"))]
    Environment,
    #[cfg_attr(target_arch = "wasm32", expect(dead_code, reason = "desktop only"))]
    DebugFile,
}

impl fmt::Display for Stored {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Stored::Keychain => "the system keychain",
            Stored::Browser => "this browser",
            Stored::Environment => "the DJI_API_KEY variable",
            Stored::DebugFile => "a file of the debug build",
        })
    }
}

/// The key and where it is kept
#[derive(Clone)]
pub struct Key {
    pub value: String,
    pub stored: Stored,
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never the value
        f.debug_struct("Key").field("stored", &self.stored).finish()
    }
}

/// A key as the user typed it: none when blank
pub fn clean(typed: &str) -> Option<String> {
    let key = typed.trim();
    (!key.is_empty()).then(|| key.to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
mod store {
    use super::{Key, Stored};

    const SERVICE: &str = "dji-log-viewer";
    const USER: &str = "dji-api-key";

    fn entry() -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, USER)
            .map_err(|error| format!("the system keychain is not available: {error}"))
    }

    pub fn load() -> Result<Option<Key>, String> {
        if cfg!(debug_assertions) {
            return Ok(debug_file::load()?.or_else(from_environment));
        }
        let stored = match entry().and_then(|entry| {
            entry.get_password().map(Some).or_else(|error| match error {
                keyring::Error::NoEntry => Ok(None),
                error => Err(format!("could not read the system keychain: {error}")),
            })
        }) {
            Ok(Some(value)) => Some(Key {
                value,
                stored: Stored::Keychain,
            }),
            Ok(None) => None,
            // With no keychain, the variable may still give a key
            Err(error) if std::env::var_os("DJI_API_KEY").is_none() => return Err(error),
            Err(_) => None,
        };
        Ok(stored.or_else(from_environment))
    }

    /// The key of `DJI_API_KEY`, when set
    pub fn from_environment() -> Option<Key> {
        let value = super::clean(&std::env::var("DJI_API_KEY").ok()?)?;
        Some(Key {
            value,
            stored: Stored::Environment,
        })
    }

    pub fn save(value: &str) -> Result<Stored, String> {
        if cfg!(debug_assertions) {
            return debug_file::save(value);
        }
        entry()?
            .set_password(value)
            .map_err(|error| format!("could not write to the system keychain: {error}"))?;
        Ok(Stored::Keychain)
    }

    pub fn remove() -> Result<(), String> {
        if cfg!(debug_assertions) {
            return debug_file::remove();
        }
        match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(format!(
                "could not remove the key from the system keychain: {error}"
            )),
        }
    }

    /// The key in a file of the app's settings folder, readable by the user only
    mod debug_file {
        use std::path::PathBuf;

        use super::{Key, Stored};

        const FILE: &str = "dji-api-key.debug";

        /// The app's settings folder, where each system puts them
        fn folder() -> Result<PathBuf, String> {
            let var = |name| std::env::var_os(name).map(PathBuf::from);
            let base = if cfg!(target_os = "macos") {
                var("HOME").map(|home| home.join("Library/Application Support"))
            } else if cfg!(target_os = "windows") {
                var("APPDATA")
            } else {
                var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|home| home.join(".config")))
            };
            base.map(|base| base.join("dji-log-viewer"))
                .ok_or_else(|| "no folder for the settings".to_owned())
        }

        pub fn load() -> Result<Option<Key>, String> {
            let path = folder()?.join(FILE);
            #[expect(
                clippy::disallowed_methods,
                reason = "the key's own file, read where it is kept"
            )]
            let read = std::fs::read_to_string(&path);
            match read {
                Ok(value) => Ok(super::super::clean(&value).map(|value| Key {
                    value,
                    stored: Stored::DebugFile,
                })),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(format!("could not read {}: {error}", path.display())),
            }
        }

        pub fn save(value: &str) -> Result<Stored, String> {
            use std::io::Write;

            let folder = folder()?;
            let fail = |error: std::io::Error| format!("could not keep the key: {error}");
            std::fs::create_dir_all(&folder).map_err(fail)?;
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
                options.mode(0o600);
                // A file made before keeps its mode: set it again
                let path = folder.join(FILE);
                if path.exists() {
                    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
                        .map_err(fail)?;
                }
            }
            options
                .open(folder.join(FILE))
                .and_then(|mut file| file.write_all(value.as_bytes()))
                .map_err(fail)?;
            Ok(Stored::DebugFile)
        }

        pub fn remove() -> Result<(), String> {
            match std::fs::remove_file(folder()?.join(FILE)) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(format!("could not remove the key: {error}")),
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod store {
    use super::{Key, Stored};

    const ITEM: &str = "dji-log-viewer.dji-api-key";

    fn storage() -> Result<web_sys::Storage, String> {
        web_sys::window()
            .and_then(|window| window.local_storage().ok().flatten())
            .ok_or_else(|| "this browser keeps no local storage".to_owned())
    }

    pub fn load() -> Result<Option<Key>, String> {
        let value = storage()?
            .get_item(ITEM)
            .map_err(|_| "could not read the local storage".to_owned())?;
        Ok(value
            .and_then(|value| super::clean(&value))
            .map(|value| Key {
                value,
                stored: Stored::Browser,
            }))
    }

    pub fn save(value: &str) -> Result<Stored, String> {
        storage()?
            .set_item(ITEM, value)
            .map_err(|_| "could not write to the local storage".to_owned())?;
        Ok(Stored::Browser)
    }

    pub fn remove() -> Result<(), String> {
        storage()?
            .remove_item(ITEM)
            .map_err(|_| "could not remove the key from the local storage".to_owned())
    }
}

/// The stored key, if any. Natively, a locked keychain may block: run it as a job.
pub async fn load() -> Result<Option<Key>, String> {
    store::load()
}

/// The key of `DJI_API_KEY` only, without asking the system keychain: for screenshots, whose
/// rebuilt binary the keychain would ask the user to allow each time
#[cfg(not(target_arch = "wasm32"))]
pub async fn load_from_environment() -> Result<Option<Key>, String> {
    Ok(store::from_environment())
}

pub async fn save(value: String) -> Result<Key, String> {
    let stored = store::save(&value)?;
    Ok(Key { value, stored })
}

pub async fn remove() -> Result<(), String> {
    store::remove()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_key_is_no_key() {
        assert_eq!(clean("  "), None);
        assert_eq!(clean(" abc \n").as_deref(), Some("abc"));
    }

    #[test]
    fn a_key_never_shows_its_value() {
        let key = Key {
            value: "secret".into(),
            stored: Stored::Keychain,
        };
        assert!(!format!("{key:?}").contains("secret"));
    }
}
