//! Where cloud accounts live: names and settings in app data, secrets in the Keychain, and
//! one kubeconfig without credentials per opened cluster.

use super::{Account, CloudCluster};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

#[cfg(all(target_os = "macos", not(test)))]
const KEYCHAIN_SERVICE: &str = "com.kuberniva.desktop.cloud";

pub(super) struct Store {
    directory: PathBuf,
}

impl Store {
    pub(super) fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    pub(super) fn directory(&self) -> &Path {
        &self.directory
    }

    fn accounts_file(&self) -> PathBuf {
        self.directory.join("accounts.json")
    }

    fn clusters_directory(&self) -> PathBuf {
        self.directory.join("clusters")
    }

    pub(super) fn accounts(&self) -> Result<Vec<Account>, String> {
        match fs::read(self.accounts_file()) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|error| format!("The saved cloud accounts could not be read: {error}")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(format!("The saved cloud accounts could not be read: {error}")),
        }
    }

    pub(super) fn account(&self, id: &str) -> Result<Account, String> {
        self.accounts()?
            .into_iter()
            .find(|account| account.id == id)
            .ok_or_else(|| {
                "This cluster's cloud account was removed from Kuberniva. Add it again in Clusters."
                    .to_string()
            })
    }

    fn write_accounts(&self, accounts: &[Account]) -> Result<(), String> {
        crate::ensure_managed_kubeconfig_directory(&self.directory)?;
        let text = serde_json::to_string_pretty(accounts).map_err(|error| error.to_string())?;
        crate::atomically_replace_managed_kubeconfig(&self.accounts_file(), &text)
    }

    pub(super) fn save_account(&self, account: &Account) -> Result<(), String> {
        let mut accounts = self.accounts()?;
        accounts.retain(|saved| saved.id != account.id);
        accounts.push(account.clone());
        self.write_accounts(&accounts)
    }

    pub(super) fn remove_account(&self, id: &str) -> Result<(), String> {
        let mut accounts = self.accounts()?;
        accounts.retain(|account| account.id != id);
        self.write_accounts(&accounts)?;
        for path in self.cluster_files() {
            let owned = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&format!("{id}-")));
            if owned {
                fs::remove_file(&path)
                    .map_err(|error| format!("Could not remove a saved connection: {error}"))?;
            }
        }
        self.delete_secret(id)
    }

    fn cluster_files(&self) -> Vec<PathBuf> {
        fs::read_dir(self.clusters_directory())
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "yaml"))
            .collect()
    }

    /// One file per cluster; opening the same cluster again replaces it.
    pub(super) fn save_cluster(
        &self,
        account: &Account,
        cluster: &CloudCluster,
        document: &Value,
    ) -> Result<PathBuf, String> {
        crate::ensure_managed_kubeconfig_directory(&self.directory)?;
        crate::ensure_managed_kubeconfig_directory(&self.clusters_directory())?;
        let identity = format!("{}|{}|{}", cluster.scope_id, cluster.location, cluster.name);
        let digest = format!("{:x}", Sha256::digest(identity.as_bytes()));
        let path = self
            .clusters_directory()
            .join(format!("{}-{}.yaml", account.id, &digest[..16]));
        let text = serde_yaml::to_string(document).map_err(|error| error.to_string())?;
        crate::atomically_replace_managed_kubeconfig(&path, &text)?;
        Ok(path)
    }

    pub(super) fn point_clusters_at(&self, program: &Path) -> Result<(), String> {
        let program = program.to_string_lossy();
        for path in self.cluster_files() {
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(mut document) = serde_yaml::from_str::<Value>(&text) else {
                continue;
            };
            let exec = &mut document["users"][0]["user"]["exec"];
            if exec["args"][0] != super::TOKEN_COMMAND || exec["command"] == *program {
                continue;
            }
            exec["command"] = Value::from(program.as_ref());
            let text = serde_yaml::to_string(&document).map_err(|error| error.to_string())?;
            crate::atomically_replace_managed_kubeconfig(&path, &text)?;
        }
        Ok(())
    }

    /// Holds other Kuberniva processes back while one renews a sign-in, because some
    /// providers replace the refresh token every time it is used.
    pub(super) async fn lock(&self, id: &str) -> Lock {
        let path = self.directory.join(format!("{id}.lock"));
        for _ in 0..100 {
            match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => return Lock(Some(path)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    let abandoned = fs::metadata(&path)
                        .and_then(|metadata| metadata.modified())
                        .ok()
                        .and_then(|modified| modified.elapsed().ok())
                        .is_some_and(|age| age > Duration::from_secs(45));
                    if abandoned {
                        let _ = fs::remove_file(&path);
                    } else {
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                }
                Err(_) => break,
            }
        }
        Lock(None)
    }

    // ── Secrets ───────────────────────────────────────────────────────────────────────

    #[cfg(all(target_os = "macos", not(test)))]
    pub(super) fn save_secret(&self, id: &str, secret: &Value) -> Result<(), String> {
        security_framework::passwords::set_generic_password(
            KEYCHAIN_SERVICE,
            id,
            secret.to_string().as_bytes(),
        )
        .map_err(|error| format!("The sign-in could not be saved in your Keychain: {error}"))
    }

    #[cfg(all(target_os = "macos", not(test)))]
    pub(super) fn secret(&self, id: &str) -> Result<Value, String> {
        let bytes = security_framework::passwords::get_generic_password(KEYCHAIN_SERVICE, id)
            .map_err(|error| {
                format!("The saved sign-in could not be read from your Keychain: {error}")
            })?;
        serde_json::from_slice(&bytes).map_err(|_| "The saved sign-in is damaged".to_string())
    }

    #[cfg(all(target_os = "macos", not(test)))]
    fn delete_secret(&self, id: &str) -> Result<(), String> {
        const NOT_FOUND: i32 = -25300;
        match security_framework::passwords::delete_generic_password(KEYCHAIN_SERVICE, id) {
            Err(error) if error.code() != NOT_FOUND => Err(format!(
                "The sign-in could not be removed from your Keychain: {error}"
            )),
            _ => Ok(()),
        }
    }

    /// Other systems, and tests, keep secrets in a file only this user can read.
    #[cfg(any(not(target_os = "macos"), test))]
    fn secret_file(&self, id: &str) -> PathBuf {
        self.directory.join(format!("{id}.secret"))
    }

    #[cfg(any(not(target_os = "macos"), test))]
    pub(super) fn save_secret(&self, id: &str, secret: &Value) -> Result<(), String> {
        crate::ensure_managed_kubeconfig_directory(&self.directory)?;
        crate::atomically_replace_managed_kubeconfig(&self.secret_file(id), &secret.to_string())
    }

    #[cfg(any(not(target_os = "macos"), test))]
    pub(super) fn secret(&self, id: &str) -> Result<Value, String> {
        fs::read(self.secret_file(id))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .ok_or_else(|| "The saved sign-in could not be read".to_string())
    }

    #[cfg(any(not(target_os = "macos"), test))]
    fn delete_secret(&self, id: &str) -> Result<(), String> {
        match fs::remove_file(self.secret_file(id)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("The saved sign-in could not be removed: {error}"))
            }
            _ => Ok(()),
        }
    }
}

pub(super) struct Lock(Option<PathBuf>);

impl Drop for Lock {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}
