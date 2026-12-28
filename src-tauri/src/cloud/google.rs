//! Google GKE: browser sign-in with an OAuth desktop client, or the credentials the Google
//! Cloud CLI keeps on this Mac; projects and clusters come from Google's APIs.

use super::{
    http, id_token_claims, random_token, run_cli, send, sign_in_again, text, Account, ApiError,
    CloudCluster, ClusterListing, ClusterToken, Connection, Settings, Store, PARALLEL_REQUESTS,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::Utc;
use futures_util::StreamExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

const SCOPES: &str = "openid email https://www.googleapis.com/auth/cloud-platform";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const PROJECTS_URL: &str = "https://cloudresourcemanager.googleapis.com/v1/projects";
const CONTAINER_URL: &str = "https://container.googleapis.com/v1";

pub(super) struct PendingSignIn {
    listener: TcpListener,
    redirect: String,
    client_id: String,
    client_secret: String,
    verifier: String,
    state: String,
}

fn oauth_client(file: &str) -> Result<(String, String), String> {
    let path = crate::resolve_local_path(file);
    let value: Value = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or("Choose the OAuth client file you downloaded from Google Cloud")?;
    let client = &value["installed"];
    let id = text(&client["client_id"]);
    if id.is_empty() {
        return Err("This file is not for a “Desktop app” OAuth client".into());
    }
    Ok((id, text(&client["client_secret"])))
}

pub(super) async fn start_sign_in(settings: Settings) -> Result<(PendingSignIn, String), String> {
    let (client_id, client_secret) =
        oauth_client(settings.get("clientFile").map(String::as_str).unwrap_or(""))?;
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|error| format!("Could not wait for the browser: {error}"))?;
    let port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    let redirect = format!("http://127.0.0.1:{port}");
    let verifier = random_token()?;
    let state = random_token()?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let url = reqwest::Url::parse_with_params(
        "https://accounts.google.com/o/oauth2/v2/auth",
        [
            ("client_id", client_id.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("response_type", "code"),
            ("scope", SCOPES),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("state", state.as_str()),
            ("access_type", "offline"),
            ("prompt", "consent"),
        ],
    )
    .map_err(|error| error.to_string())?;
    Ok((
        PendingSignIn {
            listener,
            redirect,
            client_id,
            client_secret,
            verifier,
            state,
        },
        url.into(),
    ))
}

/// Reads the browser's return request. `None` for anything that is not this sign-in.
fn returned_code(request: &str, state: &str) -> Option<Result<String, String>> {
    let target = request.lines().next()?.strip_prefix("GET ")?.split(' ').next()?;
    let url = reqwest::Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    let get = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    if get("state")? != state {
        return None;
    }
    Some(get("code").ok_or_else(|| "The sign-in was declined in the browser".to_string()))
}

async fn wait_for_code(listener: &TcpListener, state: &str) -> Result<String, String> {
    loop {
        let (mut stream, _) = listener.accept().await.map_err(|error| error.to_string())?;
        let mut buffer = vec![0_u8; 8192];
        let Ok(Ok(length)) =
            tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buffer)).await
        else {
            continue;
        };
        let result = returned_code(&String::from_utf8_lossy(&buffer[..length]), state);
        let (status, message) = match &result {
            Some(Ok(_)) => ("200 OK", "You are signed in. You can close this tab and return to Kuberniva."),
            Some(Err(_)) => ("200 OK", "The sign-in was not completed. You can close this tab."),
            None => ("404 Not Found", "Nothing here."),
        };
        let page = format!("<!doctype html><meta charset=utf-8><title>Kuberniva</title><body style=\"font:16px -apple-system,sans-serif;display:grid;place-items:center;height:90vh\"><p>{message}</p>");
        let _ = stream
            .write_all(
                format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len())
                    .as_bytes(),
            )
            .await;
        let _ = stream.shutdown().await;
        if let Some(result) = result {
            return result;
        }
    }
}

pub(super) async fn finish_sign_in(pending: PendingSignIn) -> Result<(Account, Value), String> {
    let code = tokio::time::timeout(
        Duration::from_secs(600),
        wait_for_code(&pending.listener, &pending.state),
    )
    .await
    .map_err(|_| "The sign-in was not finished in time. Start it again.".to_string())??;
    let token = send(http()?.post(TOKEN_URL).form(&[
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("client_id", pending.client_id.as_str()),
        ("client_secret", pending.client_secret.as_str()),
        ("redirect_uri", pending.redirect.as_str()),
        ("code_verifier", pending.verifier.as_str()),
    ]))
    .await?;
    let email = text(&id_token_claims(&token["id_token"])["email"]);
    let label = if email.is_empty() { "Google Cloud".into() } else { email };
    let secret = json!({
        "clientId": pending.client_id,
        "clientSecret": pending.client_secret,
        "refreshToken": token["refresh_token"],
    });
    Ok((Account::new("gke", "browser", label, Settings::new()), secret))
}

fn default_credentials_file() -> Option<PathBuf> {
    std::env::var_os("GOOGLE_APPLICATION_CREDENTIALS")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| {
                PathBuf::from(home).join(".config/gcloud/application_default_credentials.json")
            })
        })
}

pub(super) fn has_default_credentials() -> bool {
    default_credentials_file().is_some_and(|path| path.is_file())
}

fn default_credentials() -> Result<Value, String> {
    let value: Value = default_credentials_file()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or("No Google Cloud sign-in was found on this Mac")?;
    if value["type"] != "authorized_user" {
        return Err("Only a person's Google sign-in is supported here, not a service account key. Run `gcloud auth application-default login`.".into());
    }
    Ok(value)
}

pub(super) async fn account_for_local(method: &str) -> Result<Account, String> {
    if method == "default" {
        let value = default_credentials()?;
        let project = text(&value["quota_project_id"]);
        let label = if project.is_empty() {
            "Google sign-in on this Mac".into()
        } else {
            format!("Google sign-in on this Mac ({project})")
        };
        return Ok(Account::new("gke", "default", label, Settings::new()));
    }
    let email = run_cli("gcloud", &["config", "get-value", "account"]).await?;
    if email.is_empty() || email == "(unset)" {
        return Err("The Google Cloud CLI is not signed in. Run `gcloud auth login` first.".into());
    }
    Ok(Account::new("gke", "cli", email, Settings::new()))
}

async fn access_token(store: &Store, account: &Account) -> Result<ClusterToken, String> {
    let (id, secret, refresh) = match account.method.as_str() {
        "cli" => {
            let token = run_cli("gcloud", &["auth", "print-access-token", &account.label]).await?;
            return Ok(ClusterToken {
                token,
                // gcloud does not say when it expires, so ask again soon.
                expires_at: Utc::now() + chrono::Duration::minutes(4),
            });
        }
        "default" => {
            let value = default_credentials()?;
            (
                text(&value["client_id"]),
                text(&value["client_secret"]),
                text(&value["refresh_token"]),
            )
        }
        _ => {
            let value = store.secret(&account.id)?;
            (
                text(&value["clientId"]),
                text(&value["clientSecret"]),
                text(&value["refreshToken"]),
            )
        }
    };
    let token = send(http()?.post(TOKEN_URL).form(&[
        ("grant_type", "refresh_token"),
        ("client_id", id.as_str()),
        ("client_secret", secret.as_str()),
        ("refresh_token", refresh.as_str()),
    ]))
    .await
    .map_err(|error| match error.code.as_str() {
        "invalid_grant" => sign_in_again("Google"),
        _ => error.into(),
    })?;
    Ok(ClusterToken {
        token: text(&token["access_token"]),
        expires_at: Utc::now()
            + chrono::Duration::seconds((token["expires_in"].as_i64().unwrap_or(600) - 60).max(30)),
    })
}

fn gke_cluster(value: &Value, project: &str, project_id: &str) -> CloudCluster {
    let status = text(&value["status"]);
    CloudCluster {
        name: text(&value["name"]),
        scope: project.to_string(),
        scope_id: project_id.to_string(),
        location: text(&value["location"]),
        version: text(&value["currentMasterVersion"]),
        running: matches!(status.as_str(), "RUNNING" | "RECONCILING" | "DEGRADED"),
        status: match status.as_str() {
            "RUNNING" => "Running",
            "RECONCILING" => "Updating",
            "PROVISIONING" => "Creating",
            "STOPPING" => "Deleting",
            "DEGRADED" => "Degraded",
            "ERROR" => "Error",
            _ => "Unknown",
        }
        .into(),
        resource_id: text(&value["selfLink"]),
        ..Default::default()
    }
}

async fn projects(token: &str) -> Result<Vec<(String, String)>, ApiError> {
    let mut found = Vec::new();
    let mut page_token = String::new();
    loop {
        let client = http().map_err(|message| ApiError {
            status: 0,
            code: String::new(),
            message,
        })?;
        let page = send(client.get(PROJECTS_URL).bearer_auth(token).query(&[
            ("filter", "lifecycleState:ACTIVE"),
            ("pageSize", "500"),
            ("pageToken", page_token.as_str()),
        ]))
        .await?;
        found.extend(page["projects"].as_array().into_iter().flatten().map(|project| {
            let id = text(&project["projectId"]);
            let name = text(&project["name"]);
            (if name.is_empty() { id.clone() } else { name }, id)
        }));
        page_token = text(&page["nextPageToken"]);
        if page_token.is_empty() {
            return Ok(found);
        }
    }
}

async fn project_clusters(token: &str, project: &str) -> Result<Vec<Value>, ApiError> {
    let client = http().map_err(|message| ApiError {
        status: 0,
        code: String::new(),
        message,
    })?;
    let url = format!("{CONTAINER_URL}/projects/{project}/locations/-/clusters");
    let page = send(client.get(url).bearer_auth(token)).await?;
    Ok(page["clusters"].as_array().cloned().unwrap_or_default())
}

pub(super) async fn clusters(store: &Store, account: &Account) -> Result<ClusterListing, String> {
    let token = access_token(store, account).await?.token;
    let projects = projects(&token).await?;
    if projects.is_empty() {
        return Err("This identity has no Google Cloud projects".into());
    }
    let token = &token;
    let results: Vec<_> = futures_util::stream::iter(projects)
        .map(|(name, id)| async move {
            let found = project_clusters(token, &id).await;
            (name, id, found)
        })
        .buffer_unordered(PARALLEL_REQUESTS)
        .collect()
        .await;
    let mut listing = ClusterListing::default();
    let mut refused = 0;
    for (name, id, found) in results {
        match found {
            Ok(items) => listing
                .clusters
                .extend(items.iter().map(|item| gke_cluster(item, &name, &id))),
            // Most projects never turned Kubernetes on; that is not a problem to report one by one.
            Err(error) if error.denied() => refused += 1,
            Err(error) => listing
                .notes
                .push(format!("{name}: {}", String::from(error))),
        }
    }
    if refused > 0 {
        listing.notes.push(format!(
            "{refused} project{} without Kubernetes Engine, or without access to it",
            if refused == 1 { "" } else { "s" }
        ));
    }
    Ok(listing)
}

fn connection_from(value: &Value) -> Result<Connection, String> {
    let endpoints = &value["controlPlaneEndpointsConfig"];
    let dns = &endpoints["dnsEndpointConfig"];
    let dns_name = text(&dns["endpoint"]);
    let address = text(&value["endpoint"]);
    let private = value["privateClusterConfig"]["enablePrivateEndpoint"] == true
        || endpoints["ipEndpointsConfig"]["enablePublicEndpoint"] == false
        || endpoints["ipEndpointsConfig"]["enabled"] == false
        || address.is_empty();
    // A private control plane is reachable from here only through its DNS endpoint, which
    // has a publicly trusted certificate.
    if private && dns["allowExternalTraffic"] == true && !dns_name.is_empty() {
        return Ok(Connection {
            server: format!("https://{dns_name}"),
            certificate_authority: String::new(),
            token_args: Vec::new(),
            own_user: None,
        });
    }
    if address.is_empty() {
        return Err("Google has not given this cluster an address yet".into());
    }
    Ok(Connection {
        server: format!("https://{address}"),
        certificate_authority: text(&value["masterAuth"]["clusterCaCertificate"]),
        token_args: Vec::new(),
        own_user: None,
    })
}

pub(super) async fn connection(
    store: &Store,
    account: &Account,
    cluster: &CloudCluster,
) -> Result<Connection, String> {
    let token = access_token(store, account).await?.token;
    let found = project_clusters(&token, &cluster.scope_id).await?;
    let value = found
        .iter()
        .find(|value| value["name"] == *cluster.name && value["location"] == *cluster.location)
        .ok_or("This cluster no longer exists")?;
    connection_from(value)
}

pub(super) async fn cluster_token(
    store: &Store,
    account: &Account,
) -> Result<ClusterToken, String> {
    access_token(store, account).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_browser_that_started_the_sign_in_can_finish_it() {
        let request = |query: &str| format!("GET /?{query} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert_eq!(
            returned_code(&request("state=s1&code=4%2Fabc"), "s1"),
            Some(Ok("4/abc".into()))
        );
        assert_eq!(returned_code(&request("state=other&code=x"), "s1"), None);
        assert_eq!(returned_code(&request("code=x"), "s1"), None);
        assert_eq!(returned_code("GET /favicon.ico HTTP/1.1", "s1"), None);
        assert!(matches!(
            returned_code(&request("state=s1&error=access_denied"), "s1"),
            Some(Err(_))
        ));
    }

    #[tokio::test]
    async fn the_return_page_ignores_strangers_and_answers_the_browser() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let waiting = tokio::spawn(async move { wait_for_code(&listener, "good").await });
        let mut answers = Vec::new();
        for query in ["state=bad&code=1", "state=good&code=42"] {
            let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
            stream
                .write_all(format!("GET /?{query} HTTP/1.1\r\n\r\n").as_bytes())
                .await
                .unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).await.unwrap();
            answers.push(answer);
        }
        assert!(answers[0].starts_with("HTTP/1.1 404"));
        assert!(answers[1].contains("You are signed in"));
        assert_eq!(waiting.await.unwrap(), Ok("42".into()));
    }

    #[test]
    fn private_clusters_use_their_public_dns_endpoint() {
        let public = connection_from(&json!({
            "endpoint": "34.1.2.3",
            "masterAuth": { "clusterCaCertificate": "Q0E=" },
            "controlPlaneEndpointsConfig": { "dnsEndpointConfig": { "endpoint": "gke-x.us-central1.gke.goog", "allowExternalTraffic": true } }
        }))
        .unwrap();
        assert_eq!(public.server, "https://34.1.2.3");
        assert_eq!(public.certificate_authority, "Q0E=");
        let private = connection_from(&json!({
            "endpoint": "10.0.0.2",
            "privateClusterConfig": { "enablePrivateEndpoint": true },
            "controlPlaneEndpointsConfig": { "dnsEndpointConfig": { "endpoint": "gke-x.us-central1.gke.goog", "allowExternalTraffic": true } }
        }))
        .unwrap();
        assert_eq!(private.server, "https://gke-x.us-central1.gke.goog");
        assert!(private.certificate_authority.is_empty());
    }
}
