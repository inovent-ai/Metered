use crate::models::AccountsVault;
use std::sync::Mutex;
use thiserror::Error;

pub const KEYRING_SERVICE: &str = "metered-app";
pub const KEYRING_ACCOUNT: &str = "accounts";

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("Keychain error: {0}")]
    Keyring(String),
    #[error("Serialization error: {0}")]
    Serialization(String),
    #[error("Filesystem error: {0}")]
    Io(String),
}

pub trait SecretStore: Send + Sync {
    fn load_vault(&self) -> Result<AccountsVault, StorageError>;
    fn save_vault(&self, vault: &AccountsVault) -> Result<(), StorageError>;
}

#[derive(Debug, Default)]
pub struct KeyringStore;

impl KeyringStore {
    pub fn new() -> Self {
        Self
    }

    fn entry() -> Result<keyring::Entry, StorageError> {
        keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
            .map_err(|e| StorageError::Keyring(e.to_string()))
    }
}

impl SecretStore for KeyringStore {
    fn load_vault(&self) -> Result<AccountsVault, StorageError> {
        let entry = Self::entry()?;
        match entry.get_password() {
            Ok(json) => {
                if json.trim().is_empty() {
                    return Ok(AccountsVault::default());
                }
                serde_json::from_str(&json)
                    .map_err(|e| StorageError::Serialization(e.to_string()))
            }
            Err(keyring::Error::NoEntry) => Ok(AccountsVault::default()),
            Err(e) => Err(StorageError::Keyring(e.to_string())),
        }
    }

    fn save_vault(&self, vault: &AccountsVault) -> Result<(), StorageError> {
        let entry = Self::entry()?;
        let json =
            serde_json::to_string(vault).map_err(|e| StorageError::Serialization(e.to_string()))?;
        entry
            .set_password(&json)
            .map_err(|e| StorageError::Keyring(e.to_string()))
    }
}

#[derive(Debug, Default)]
pub struct InMemorySecretStore {
    inner: Mutex<AccountsVault>,
}

impl InMemorySecretStore {
    pub fn new(vault: AccountsVault) -> Self {
        Self {
            inner: Mutex::new(vault),
        }
    }
}

impl SecretStore for InMemorySecretStore {
    fn load_vault(&self) -> Result<AccountsVault, StorageError> {
        let guard = self
            .inner
            .lock()
            .map_err(|e| StorageError::Keyring(e.to_string()))?;
        Ok(guard.clone())
    }

    fn save_vault(&self, vault: &AccountsVault) -> Result<(), StorageError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|e| StorageError::Keyring(e.to_string()))?;
        *guard = vault.clone();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AccountRecord, ProviderKind};

    #[test]
    fn in_memory_store_roundtrip() {
        let store = InMemorySecretStore::default();
        assert!(store.load_vault().unwrap().accounts.is_empty());

        let vault = AccountsVault {
            accounts: vec![AccountRecord {
                id: "id-1".into(),
                name: "OpenAI - Personal".into(),
                provider: ProviderKind::Openai,
                api_key: "sk-test-123".into(),
                threshold: None,
                enabled: true,
            }],
        };
        store.save_vault(&vault).unwrap();
        let loaded = store.load_vault().unwrap();
        assert_eq!(loaded, vault);
    }
}
