//! Secret storage for AI providers (SECURITY.md 7, D-147, S7-01).
//!
//! API keys live only in the Windows Credential Manager under the target name
//! `NEXUS/ai-provider/<provider_id>`. [`MemorySecretStore`] is for tests and never writes to
//! disk. Errors are deliberately opaque: they never contain a secret or raw backend text.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

/// Prefix of every Credential Manager target name.
pub const SECRET_TARGET_PREFIX: &str = "NEXUS/ai-provider/";

/// Returns the Credential Manager target name of a provider.
#[must_use]
pub fn secret_target(provider_id: &str) -> String {
    format!("{SECRET_TARGET_PREFIX}{provider_id}")
}

/// Opaque error of a [`SecretStore`]. Backend details stay inside the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecretError;

impl fmt::Display for SecretError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the credential store reported an error")
    }
}

impl std::error::Error for SecretError {}

/// Stores one API key per provider (D-147).
pub trait SecretStore: fmt::Debug + Send + Sync {
    /// Returns the stored key, or `None` when no key is stored.
    ///
    /// # Errors
    /// Returns an opaque [`SecretError`] when the backend fails.
    fn get(&self, provider_id: &str) -> Result<Option<String>, SecretError>;

    /// Stores or replaces the key of a provider.
    ///
    /// # Errors
    /// Returns an opaque [`SecretError`] when the backend fails.
    fn set(&self, provider_id: &str, secret: &str) -> Result<(), SecretError>;

    /// Deletes the key of a provider. A missing entry is not an error.
    ///
    /// # Errors
    /// Returns an opaque [`SecretError`] when the backend fails.
    fn delete(&self, provider_id: &str) -> Result<(), SecretError>;
}

/// In-memory store for tests. It never touches the real Credential Manager.
#[derive(Default)]
pub struct MemorySecretStore {
    entries: Mutex<HashMap<String, String>>,
}

impl MemorySecretStore {
    /// Creates an empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl fmt::Debug for MemorySecretStore {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MemorySecretStore")
            .field("entries", &"[redacted]")
            .finish()
    }
}

impl SecretStore for MemorySecretStore {
    fn get(&self, provider_id: &str) -> Result<Option<String>, SecretError> {
        self.entries
            .lock()
            .map(|entries| entries.get(provider_id).cloned())
            .map_err(|_| SecretError)
    }

    fn set(&self, provider_id: &str, secret: &str) -> Result<(), SecretError> {
        self.entries
            .lock()
            .map_err(|_| SecretError)?
            .insert(provider_id.to_owned(), secret.to_owned());
        Ok(())
    }

    fn delete(&self, provider_id: &str) -> Result<(), SecretError> {
        self.entries
            .lock()
            .map_err(|_| SecretError)?
            .remove(provider_id);
        Ok(())
    }
}

/// Windows Credential Manager store (`keyring`, Windows backend only, D-147).
#[derive(Debug, Clone, Copy, Default)]
pub struct KeyringStore;

impl KeyringStore {
    /// Creates the store. Entries are created on demand.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    fn entry(provider_id: &str) -> Result<keyring::Entry, SecretError> {
        keyring::Entry::new_with_target(
            &secret_target(provider_id),
            "NEXUS/ai-provider",
            provider_id,
        )
        .map_err(|_| SecretError)
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, provider_id: &str) -> Result<Option<String>, SecretError> {
        match Self::entry(provider_id)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(SecretError),
        }
    }

    fn set(&self, provider_id: &str, secret: &str) -> Result<(), SecretError> {
        Self::entry(provider_id)?
            .set_password(secret)
            .map_err(|_| SecretError)
    }

    fn delete(&self, provider_id: &str) -> Result<(), SecretError> {
        match Self::entry(provider_id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(SecretError),
        }
    }
}

/// Convenience constructor for an `Arc<dyn SecretStore>` of the in-memory store.
#[must_use]
pub fn memory_store() -> Arc<dyn SecretStore> {
    Arc::new(MemorySecretStore::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_name_uses_the_required_prefix() {
        assert_eq!(
            secret_target("local-ollama"),
            "NEXUS/ai-provider/local-ollama"
        );
    }

    #[test]
    fn memory_store_sets_gets_and_deletes() {
        let store = MemorySecretStore::new();
        assert_eq!(store.get("p1").unwrap(), None);
        store.set("p1", "test-secret-not-real").unwrap();
        assert_eq!(
            store.get("p1").unwrap().as_deref(),
            Some("test-secret-not-real")
        );
        store.delete("p1").unwrap();
        assert_eq!(store.get("p1").unwrap(), None);
        // Deleting a missing entry is not an error.
        store.delete("p1").unwrap();
    }

    #[test]
    fn debug_output_does_not_contain_a_secret() {
        let store = MemorySecretStore::new();
        store.set("p1", "sk-test-NEXUS-DO-NOT-LOG").unwrap();
        let text = format!("{store:?}");
        assert!(!text.contains("sk-test-NEXUS-DO-NOT-LOG"), "{text}");
    }

    #[test]
    fn error_message_is_generic() {
        assert_eq!(
            SecretError.to_string(),
            "the credential store reported an error"
        );
    }

    /// Real Credential Manager roundtrip. Run explicitly with `cargo test -p nexus-ai -- --ignored`
    /// only; it creates and deletes its own uniquely named test entry.
    #[test]
    #[ignore = "uses the real Windows Credential Manager"]
    fn keyring_store_roundtrip_real_credential_manager() {
        let id = format!(
            "test-nexus-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let store = KeyringStore::new();
        assert_eq!(store.get(&id).unwrap(), None);
        store.set(&id, "test-secret-not-real").unwrap();
        assert_eq!(
            store.get(&id).unwrap().as_deref(),
            Some("test-secret-not-real")
        );
        store.delete(&id).unwrap();
        assert_eq!(store.get(&id).unwrap(), None);
    }
}
