use std::collections::HashMap;
use std::sync::Mutex;

use crate::error::{Error, Result};

const KEYRING_SERVICE: &str = "lyra.kugou";

pub trait Secrets: Send + Sync + 'static {
    fn set(&self, user: &str, secret: &str) -> Result<()>;

    fn get(&self, user: &str) -> Result<Option<String>>;

    fn delete(&self, user: &str) -> Result<()>;
}

pub struct KeyringSecrets;

impl Secrets for KeyringSecrets {
    fn set(&self, user: &str, secret: &str) -> Result<()> {
        entry(user)?.set_password(secret).map_err(Error::Secret)
    }

    fn get(&self, user: &str) -> Result<Option<String>> {
        match entry(user)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(Error::Secret(e)),
        }
    }

    fn delete(&self, user: &str) -> Result<()> {
        match entry(user)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(Error::Secret(e)),
        }
    }
}

fn entry(user: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, user).map_err(Error::Secret)
}

#[derive(Default)]
pub struct MemorySecrets {
    map: Mutex<HashMap<String, String>>,
}

impl MemorySecrets {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl Secrets for MemorySecrets {
    fn set(&self, user: &str, secret: &str) -> Result<()> {
        self.map
            .lock()
            .map_err(|_| poisoned())?
            .insert(user.to_owned(), secret.to_owned());
        Ok(())
    }

    fn get(&self, user: &str) -> Result<Option<String>> {
        Ok(self.map.lock().map_err(|_| poisoned())?.get(user).cloned())
    }

    fn delete(&self, user: &str) -> Result<()> {
        self.map.lock().map_err(|_| poisoned())?.remove(user);
        Ok(())
    }
}

fn poisoned() -> Error {
    Error::SecretState("内存凭据锁已中毒".to_owned())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    #[ignore = "需要真实的 Windows 凭据管理器；用 cargo test -p lyra-store -- --ignored 显式执行"]
    fn keyring_backend_persists_across_instances() {
        let user = "lyra-store-keyring-test";
        let secrets = KeyringSecrets;
        secrets.delete(user).unwrap();

        secrets.set(user, "CROSS-INSTANCE-SECRET").unwrap();
        let other = KeyringSecrets;
        assert_eq!(
            other.get(user).unwrap().as_deref(),
            Some("CROSS-INSTANCE-SECRET"),
            "凭据必须跨实例可见（真实 Windows 凭据管理器）"
        );
        other.delete(user).unwrap();
        assert!(other.get(user).unwrap().is_none());
    }

    #[test]
    fn memory_backend_round_trips() {
        let secrets = MemorySecrets::new();
        assert!(secrets.get("u").unwrap().is_none());
        secrets.set("u", "s").unwrap();
        assert_eq!(secrets.get("u").unwrap().as_deref(), Some("s"));
        secrets.delete("u").unwrap();
        assert!(secrets.get("u").unwrap().is_none());
    }
}
