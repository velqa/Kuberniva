//! Live connections to managed clusters. An account (AWS, Azure, or Google) is signed in
//! once; its clusters are listed from the provider's API each time, and opening one needs
//! no kubeconfig from the user.
//!
//! How a cluster connects: Kuberniva writes a small kubeconfig into its own app data that
//! holds the API address and certificate, never a cloud credential. Its `exec` entry runs
//! this same program as `kuberniva cloud-token …`, which prints a short-lived token. The
//! built-in client, kubectl, and helm therefore all authenticate the same way.
//!
//! Long-lived secrets (refresh tokens, client secrets) stay in the macOS Keychain.

mod aws;
mod azure;
mod google;
mod store;

use crate::{contexts_from_kubeconfig, KubeconfigSummary};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{DateTime, Utc};
use kube::config::Kubeconfig;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::Duration,
};
use store::Store;
use tauri::Manager;
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;

pub(crate) const TOKEN_COMMAND: &str = "cloud-token";
/// Provider APIs are asked about this many projects, regions, or subscriptions at once.
const PARALLEL_REQUESTS: usize = 12;

type Settings = BTreeMap<String, String>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Account {
    id: String,
    /// "eks", "aks", or "gke".
    provider: String,
    /// How it signs in, for example "sso", "profile", "device", "browser", or "cli".
    method: String,
    label: String,
    #[serde(default)]
    settings: Settings,
}

impl Account {
    fn new(provider: &str, method: &str, label: String, settings: Settings) -> Self {
        // The same identity signed in twice is one account, not two.
        let identity = format!("{provider}|{method}|{label}|{settings:?}");
        let digest = format!("{:x}", Sha256::digest(identity.as_bytes()));
        Self {
            id: format!("{provider}-{}", &digest[..16]),
            provider: provider.into(),
            method: method.into(),
            label,
            settings,
        }
    }

    fn setting(&self, key: &str) -> &str {
        self.settings.get(key).map(String::as_str).unwrap_or("")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CloudCluster {
    name: String,
    /// AWS account, Azure subscription, or Google project.
    scope: String,
    scope_id: String,
    /// Region, or zone for a zonal GKE cluster.
    location: String,
    version: String,
    status: String,
    running: bool,
    /// The provider's own identifier, needed to open the cluster.
    resource_id: String,
    /// AWS only: the role used to reach it, and the others this identity could use.
    role: String,
    roles: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClusterListing {
    clusters: Vec<CloudCluster>,
    /// Places that could not be read, in plain words.
    notes: Vec<String>,
}

/// A bearer token for a cluster and when it stops working.
#[derive(Debug, Clone)]
pub(crate) struct ClusterToken {
    token: String,
    expires_at: DateTime<Utc>,
}

/// What a cluster connection needs apart from the token.
struct Connection {
    server: String,
    /// Base64 PEM; empty when the endpoint has a public certificate.
    certificate_authority: String,
    /// Extra `cloud-token` arguments.
    token_args: Vec<(String, String)>,
    /// Set when the cluster brings its own credentials (Azure clusters without Entra ID).
    own_user: Option<Value>,
}

/// The sign-in needs the person again; the wording is shown as it is.
fn sign_in_again(provider: &str) -> String {
    format!("Your {provider} sign-in has expired. Open Clusters, then sign in again from the account's menu.")
}

fn http() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            let _ = rustls::crypto::ring::default_provider().install_default();
            reqwest::Client::builder()
                .user_agent("kuberniva")
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(30))
                // Tokens are only ever sent to the host that was asked for.
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|error| format!("Could not prepare a secure connection: {error}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

#[derive(Debug)]
struct ApiError {
    status: u16,
    code: String,
    message: String,
}

impl ApiError {
    fn denied(&self) -> bool {
        self.status == 403
    }
}

impl From<ApiError> for String {
    fn from(error: ApiError) -> Self {
        match (error.message.is_empty(), error.code.is_empty()) {
            (false, _) => error.message,
            (true, false) => error.code,
            _ => format!("The provider answered with HTTP {}", error.status),
        }
    }
}

/// Sends a request and reads JSON. Errors never include the request, which may carry a token.
async fn send(request: reqwest::RequestBuilder) -> Result<Value, ApiError> {
    let network = |error: reqwest::Error| ApiError {
        status: 0,
        code: "network".into(),
        message: if error.is_timeout() {
            "The provider did not answer in time".into()
        } else {
            format!(
                "Could not reach {}",
                error
                    .url()
                    .and_then(|url| url.host_str())
                    .unwrap_or("the provider")
            )
        },
    };
    let response = request.send().await.map_err(network)?;
    let status = response.status();
    let body = response.bytes().await.map_err(network)?;
    let value: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(value);
    }
    let text = |candidates: &[&Value]| {
        candidates
            .iter()
            .find_map(|value| value.as_str())
            .unwrap_or_default()
            .to_string()
    };
    Err(ApiError {
        status: status.as_u16(),
        code: text(&[
            &value["error"]["code"],
            &value["error"]["status"],
            &value["error"],
            &value["__type"],
        ]),
        message: text(&[
            &value["error"]["message"],
            &value["error_description"],
            &value["message"],
            &value["Message"],
        ])
        .lines()
        .next()
        .unwrap_or_default()
        .to_string(),
    })
}

/// Runs a provider's own command-line tool, when the person already uses it.
async fn run_cli(program: &str, args: &[&str]) -> Result<String, String> {
    crate::configure_desktop_exec_path();
    if !crate::command_is_available(program) {
        return Err(format!("`{program}` is not installed on this Mac"));
    }
    let output = tokio::time::timeout(
        Duration::from_secs(60),
        tokio::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| format!("`{program}` did not answer in time"))?
    .map_err(|error| format!("Could not run `{program}`: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let reason = stderr
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("it reported an error");
        return Err(format!("`{program}`: {}", reason.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn random_token() -> Result<String, String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| format!("No secure randomness: {error}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Reads the claims of an ID token that came straight from the provider over TLS.
fn id_token_claims(token: &Value) -> Value {
    token
        .as_str()
        .and_then(|token| token.split('.').nth(1))
        .and_then(|part| URL_SAFE_NO_PAD.decode(part.trim_end_matches('=')).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or(Value::Null)
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

// ── Sign-in ───────────────────────────────────────────────────────────────────────────

/// A browser sign-in that has started and is waiting for the person.
enum Pending {
    Aws(aws::PendingSignIn),
    Azure(azure::PendingSignIn),
    Google(google::PendingSignIn),
}

struct Waiting {
    pending: Option<Pending>,
    cancel: Option<oneshot::Sender<()>>,
}

static SIGN_INS: OnceLock<Mutex<HashMap<String, Waiting>>> = OnceLock::new();

fn sign_ins() -> Result<std::sync::MutexGuard<'static, HashMap<String, Waiting>>, String> {
    SIGN_INS
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| "Sign-in is unavailable; restart Kuberniva".to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignInPrompt {
    sign_in_id: String,
    url: String,
    /// The code to compare with the browser; empty when there is none.
    code: String,
}

fn store_for<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<Store, String> {
    app.path()
        .app_data_dir()
        .map(|directory| Store::new(directory.join("cloud")))
        .map_err(|error| format!("Could not locate Kuberniva's app data directory: {error}"))
}

#[tauri::command]
pub(crate) fn cloud_accounts(app: tauri::AppHandle) -> Result<Vec<Account>, String> {
    store_for(&app)?.accounts()
}

/// What is already on this Mac: AWS profiles, and whether each provider's CLI is installed.
#[tauri::command]
pub(crate) fn cloud_local_sources() -> Value {
    crate::configure_desktop_exec_path();
    json!({
        "awsProfiles": aws::local_profiles(),
        "awsCli": crate::command_is_available("aws"),
        "azureCli": crate::command_is_available("az"),
        "googleCli": crate::command_is_available("gcloud"),
        "googleDefault": google::has_default_credentials(),
    })
}

/// Starts a browser sign-in and opens the provider's page.
#[tauri::command]
pub(crate) async fn cloud_start_sign_in(
    app: tauri::AppHandle,
    provider: String,
    settings: Settings,
) -> Result<SignInPrompt, String> {
    let (pending, url, code) = match provider.as_str() {
        "eks" => {
            let (pending, url, code) = aws::start_sign_in(settings).await?;
            (Pending::Aws(pending), url, code)
        }
        "aks" => {
            let (pending, url, code) = azure::start_sign_in(settings).await?;
            (Pending::Azure(pending), url, code)
        }
        "gke" => {
            let (pending, url) = google::start_sign_in(settings).await?;
            (Pending::Google(pending), url, String::new())
        }
        _ => return Err("Unknown cloud provider".into()),
    };
    if !url.starts_with("https://") {
        return Err("The provider returned an unexpected sign-in address".into());
    }
    let sign_in_id = random_token()?;
    sign_ins()?.insert(
        sign_in_id.clone(),
        Waiting {
            pending: Some(pending),
            cancel: None,
        },
    );
    // The link stays on screen, so a browser that does not open is not a dead end.
    if let Err(error) = app.opener().open_url(&url, None::<&str>) {
        log::warn!("Could not open the browser for a cloud sign-in: {error}");
    }
    Ok(SignInPrompt {
        sign_in_id,
        url,
        code,
    })
}

/// Waits until the person finishes in the browser, then saves the account.
#[tauri::command]
pub(crate) async fn cloud_finish_sign_in(
    app: tauri::AppHandle,
    sign_in_id: String,
) -> Result<Account, String> {
    let store = store_for(&app)?;
    let (cancel, cancelled) = oneshot::channel();
    let pending = {
        let mut waiting = sign_ins()?;
        let entry = waiting
            .get_mut(&sign_in_id)
            .ok_or("This sign-in is no longer active")?;
        entry.cancel = Some(cancel);
        entry
            .pending
            .take()
            .ok_or("This sign-in is already waiting")?
    };
    let finish = async {
        match pending {
            Pending::Aws(pending) => aws::finish_sign_in(pending).await,
            Pending::Azure(pending) => azure::finish_sign_in(pending).await,
            Pending::Google(pending) => google::finish_sign_in(pending).await,
        }
    };
    let result = tokio::select! {
        result = finish => result,
        _ = cancelled => Err("Sign-in cancelled".to_string()),
    };
    sign_ins()?.remove(&sign_in_id);
    let (account, secret) = result?;
    store.save_secret(&account.id, &secret)?;
    store.save_account(&account)?;
    Ok(account)
}

#[tauri::command]
pub(crate) fn cloud_cancel_sign_in(sign_in_id: String) -> Result<(), String> {
    if let Some(cancel) = sign_ins()?
        .remove(&sign_in_id)
        .and_then(|waiting| waiting.cancel)
    {
        let _ = cancel.send(());
    }
    Ok(())
}

/// Adds an account that uses credentials already on this Mac. Nothing is copied from them.
#[tauri::command]
pub(crate) async fn cloud_use_local_sign_in(
    app: tauri::AppHandle,
    provider: String,
    method: String,
    settings: Settings,
) -> Result<Account, String> {
    let account = match (provider.as_str(), method.as_str()) {
        ("eks", "profile") => aws::account_for_profile(settings).await?,
        ("aks", "cli") => azure::account_for_cli().await?,
        ("gke", "cli" | "default") => google::account_for_local(&method).await?,
        _ => return Err("This sign-in method is not supported".into()),
    };
    store_for(&app)?.save_account(&account)?;
    Ok(account)
}

/// Forgets an account: its secret, and the connections made through it.
#[tauri::command]
pub(crate) fn cloud_remove_account(
    app: tauri::AppHandle,
    account_id: String,
) -> Result<(), String> {
    store_for(&app)?.remove_account(&account_id)
}

// ── Clusters ──────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub(crate) async fn cloud_clusters(
    app: tauri::AppHandle,
    account_id: String,
) -> Result<ClusterListing, String> {
    let store = store_for(&app)?;
    let account = store.account(&account_id)?;
    let mut listing = match account.provider.as_str() {
        "eks" => aws::clusters(&store, &account).await?,
        "aks" => azure::clusters(&store, &account).await?,
        _ => google::clusters(&store, &account).await?,
    };
    listing.clusters.sort_by(|left, right| {
        (&left.scope, &left.name, &left.location).cmp(&(&right.scope, &right.name, &right.location))
    });
    listing.notes.sort();
    listing.notes.dedup();
    Ok(listing)
}

/// Reads a cluster's address from the provider and makes it available as a context.
#[tauri::command]
pub(crate) async fn cloud_connect(
    app: tauri::AppHandle,
    account_id: String,
    cluster: CloudCluster,
) -> Result<KubeconfigSummary, String> {
    let store = store_for(&app)?;
    let account = store.account(&account_id)?;
    let connection = match account.provider.as_str() {
        "eks" => aws::connection(&store, &account, &cluster).await?,
        "aks" => azure::connection(&store, &account, &cluster).await?,
        _ => google::connection(&store, &account, &cluster).await?,
    };
    let program = std::env::current_exe()
        .map_err(|error| format!("Could not locate Kuberniva: {error}"))?;
    let document = kubeconfig_for(&store, &account, &cluster, &connection, &program);
    let path = store.save_cluster(&account, &cluster, &document)?;
    let source = path.to_string_lossy().into_owned();
    // A role change or new address must not reuse the client made before it.
    crate::invalidate_cluster_client(Some(source.clone()), Some(cluster.name.clone()))?;
    let kubeconfig = Kubeconfig::read_from(&path).map_err(|error| error.to_string())?;
    Ok(KubeconfigSummary {
        current_context: kubeconfig.current_context.clone(),
        contexts: contexts_from_kubeconfig(&kubeconfig, Some(source)),
    })
}

fn provider_name(provider: &str) -> &'static str {
    match provider {
        "eks" => "AWS",
        "aks" => "Azure",
        _ => "Google Cloud",
    }
}

fn kubeconfig_for(
    store: &Store,
    account: &Account,
    cluster: &CloudCluster,
    connection: &Connection,
    program: &Path,
) -> Value {
    let user = connection.own_user.clone().unwrap_or_else(|| {
        let mut args = vec![
            TOKEN_COMMAND.to_string(),
            "--store".into(),
            store.directory().to_string_lossy().into_owned(),
            "--account".into(),
            account.id.clone(),
            "--provider".into(),
            account.provider.clone(),
        ];
        for (name, value) in &connection.token_args {
            args.extend([format!("--{name}"), value.clone()]);
        }
        json!({ "exec": {
            "apiVersion": "client.authentication.k8s.io/v1",
            "command": program,
            "args": args,
            "interactiveMode": "Never",
        }})
    });
    let mut endpoint = json!({ "server": connection.server });
    if !connection.certificate_authority.is_empty() {
        endpoint["certificate-authority-data"] = json!(connection.certificate_authority);
    }
    // The cluster entry's name is what the cluster list shows under the context name.
    let place = format!(
        "{} · {} · {}",
        account.provider.to_uppercase(),
        cluster.location,
        cluster.scope
    );
    json!({
        "apiVersion": "v1",
        "kind": "Config",
        "current-context": cluster.name,
        "clusters": [{ "name": place, "cluster": endpoint }],
        "contexts": [{ "name": cluster.name, "context": { "cluster": place, "user": "cloud" } }],
        "users": [{ "name": "cloud", "user": user }],
    })
}

// ── Tokens ────────────────────────────────────────────────────────────────────────────

/// True for a kubeconfig user that Kuberniva signs in itself.
pub(crate) fn token_provider(exec: &kube::config::ExecConfig) -> Option<&'static str> {
    let args = exec.args.as_ref()?;
    (args.first()? == TOKEN_COMMAND).then(|| {
        let provider = args
            .iter()
            .position(|arg| arg == "--provider")
            .and_then(|index| args.get(index + 1));
        provider_name(provider.map(String::as_str).unwrap_or_default())
    })
}

fn parse_args(args: &[String]) -> HashMap<String, String> {
    args.chunks_exact(2)
        .filter_map(|pair| Some((pair[0].strip_prefix("--")?.to_string(), pair[1].clone())))
        .collect()
}

async fn cluster_token(args: &[String]) -> Result<ClusterToken, String> {
    let args = parse_args(args);
    let argument = |name: &str| args.get(name).map(String::as_str).unwrap_or_default();
    let store = Store::new(PathBuf::from(argument("store")));
    let account = store.account(argument("account"))?;
    match account.provider.as_str() {
        "eks" => aws::cluster_token(&store, &account, &args).await,
        "aks" => azure::cluster_token(&store, &account, argument("server-id")).await,
        _ => google::cluster_token(&store, &account).await,
    }
}

/// Checks a cloud sign-in before the cluster is contacted, so an expired one is reported in
/// plain words instead of as a failed credential plugin.
pub(crate) async fn check_sign_in(exec: &kube::config::ExecConfig) -> Result<(), String> {
    if token_provider(exec).is_none() {
        return Ok(());
    }
    cluster_token(&exec.args.as_deref().unwrap_or_default()[1..])
        .await
        .map(|_| ())
}

fn exec_credential(token: &ClusterToken) -> Value {
    json!({
        "apiVersion": "client.authentication.k8s.io/v1",
        "kind": "ExecCredential",
        "status": {
            "token": token.token,
            "expirationTimestamp": token.expires_at.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        },
    })
}

/// `kuberniva cloud-token …`: prints a Kubernetes ExecCredential and returns the exit code.
pub fn run_token_command(args: &[String]) -> i32 {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    match runtime.block_on(cluster_token(args)) {
        Ok(token) => {
            println!("{}", exec_credential(&token));
            0
        }
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

/// The app may have moved or been renamed since a connection was saved.
pub(crate) fn refresh_program_paths<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let (Ok(store), Ok(program)) = (store_for(app), std::env::current_exe()) else {
        return;
    };
    if let Err(error) = store.point_clusters_at(&program) {
        log::warn!("Could not update saved cloud connections: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (tempdir::Dir, Store, Account, CloudCluster, Connection) {
        let directory = tempdir::Dir::new();
        let store = Store::new(directory.path().join("cloud"));
        let account = Account::new("eks", "sso", "acme".into(), Settings::new());
        let cluster = CloudCluster {
            name: "prod".into(),
            scope: "Acme Production".into(),
            scope_id: "111122223333".into(),
            location: "us-east-1".into(),
            ..Default::default()
        };
        let connection = Connection {
            server: "https://prod.example".into(),
            certificate_authority: "Q0E=".into(),
            token_args: vec![("cluster".into(), "prod".into())],
            own_user: None,
        };
        (directory, store, account, cluster, connection)
    }

    pub(super) mod tempdir {
        use std::path::{Path, PathBuf};
        pub struct Dir(PathBuf);
        impl Dir {
            pub fn new() -> Self {
                let path = std::env::temp_dir()
                    .join(format!("kuberniva-cloud-{}", super::random_token().unwrap()));
                std::fs::create_dir_all(&path).unwrap();
                Self(path)
            }
            pub fn path(&self) -> &Path {
                &self.0
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn saved_connection_holds_no_credential_and_reads_back_as_a_cloud_context() {
        let (_directory, store, account, cluster, connection) = sample();
        let document =
            kubeconfig_for(&store, &account, &cluster, &connection, Path::new("/App/kuberniva"));
        let path = store.save_cluster(&account, &cluster, &document).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let kubeconfig = Kubeconfig::read_from(&path).unwrap();
        let contexts = contexts_from_kubeconfig(&kubeconfig, None);
        assert_eq!(contexts[0].name, "prod");
        assert_eq!(contexts[0].cluster, "EKS · us-east-1 · Acme Production");
        assert_eq!(contexts[0].auth_method, "AWS sign-in");
        let user = kubeconfig.auth_infos[0].auth_info.as_ref().unwrap();
        assert!(user.token.is_none() && user.client_key_data.is_none());
        let args = user.exec.as_ref().unwrap().args.clone().unwrap();
        assert_eq!(args[0], TOKEN_COMMAND);
        assert_eq!(parse_args(&args[1..])["cluster"], "prod");
    }

    #[test]
    fn saved_connections_follow_the_app_when_it_moves() {
        let (_directory, store, account, cluster, connection) = sample();
        let document =
            kubeconfig_for(&store, &account, &cluster, &connection, Path::new("/old/kuberniva"));
        let path = store.save_cluster(&account, &cluster, &document).unwrap();
        store.point_clusters_at(Path::new("/new/kuberniva")).unwrap();
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.contains("/new/kuberniva") && !text.contains("/old/kuberniva"));
    }

    #[test]
    fn removing_an_account_removes_its_secret_and_connections_only() {
        let (_directory, store, account, cluster, connection) = sample();
        let other = Account::new("aks", "device", "someone".into(), Settings::new());
        for item in [&account, &other] {
            store.save_account(item).unwrap();
            store.save_secret(&item.id, &json!({ "refreshToken": "r" })).unwrap();
        }
        let document =
            kubeconfig_for(&store, &account, &cluster, &connection, Path::new("/App/kuberniva"));
        let mine = store.save_cluster(&account, &cluster, &document).unwrap();
        let theirs = store.save_cluster(&other, &cluster, &document).unwrap();
        store.remove_account(&account.id).unwrap();
        assert_eq!(store.accounts().unwrap(), vec![other.clone()]);
        assert!(!mine.exists() && theirs.exists());
        assert!(store.secret(&account.id).is_err());
        assert!(store.secret(&other.id).is_ok());
    }

    #[test]
    fn token_output_is_a_kubernetes_exec_credential() {
        let token = ClusterToken {
            token: "abc".into(),
            expires_at: DateTime::from_timestamp(1_800_000_000, 0).unwrap(),
        };
        let value = exec_credential(&token);
        assert_eq!(value["kind"], "ExecCredential");
        assert_eq!(value["status"]["token"], "abc");
        assert_eq!(value["status"]["expirationTimestamp"], "2027-01-15T08:00:00Z");
    }

    #[test]
    fn signing_in_again_updates_the_same_account() {
        let one = Account::new("gke", "browser", "a@b.c".into(), Settings::new());
        let two = Account::new("gke", "browser", "a@b.c".into(), Settings::new());
        assert_eq!(one.id, two.id);
        assert_ne!(one.id, Account::new("gke", "cli", "a@b.c".into(), Settings::new()).id);
    }
}
