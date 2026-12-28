//! Azure AKS: Microsoft Entra device sign-in or the Azure CLI, subscriptions and clusters
//! from Azure Resource Manager, and Entra tokens for the cluster.

use super::{
    http, id_token_claims, run_cli, send, sign_in_again, text, Account, ApiError, CloudCluster,
    ClusterListing, ClusterToken, Connection, Settings, Store, PARALLEL_REQUESTS,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use kube::config::Kubeconfig;
use serde_json::{json, Value};
use std::time::Duration;

/// Microsoft's shared public client for developer tools, and the default of its own Azure
/// SDKs. Organisations can use their own app registration instead.
const DEFAULT_CLIENT: &str = "04b07795-8ddb-461a-bbee-02f9e1bf7b46";
/// The AKS Entra server application, the same in every tenant.
const AKS_SERVER: &str = "6dae42f8-4368-4678-94ff-3960e28e3630";
const MANAGEMENT: &str = "https://management.azure.com";
const AKS_API: &str = "2024-05-01";

pub(super) struct PendingSignIn {
    settings: Settings,
    tenant: String,
    client: String,
    device_code: String,
    interval: u64,
    expires_in: u64,
}

/// Tenants and client IDs become part of an address.
fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && !value.contains("..")
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'))
}

fn login_url(tenant: &str, endpoint: &str) -> String {
    format!("https://login.microsoftonline.com/{tenant}/oauth2/v2.0/{endpoint}")
}

pub(super) async fn start_sign_in(
    mut settings: Settings,
) -> Result<(PendingSignIn, String, String), String> {
    settings.retain(|_, value| {
        *value = value.trim().to_string();
        !value.is_empty()
    });
    let setting = |key: &str, fallback: &str| {
        settings
            .get(key)
            .cloned()
            .unwrap_or_else(|| fallback.to_string())
    };
    let tenant = setting("tenant", "organizations");
    let client = setting("clientId", DEFAULT_CLIENT);
    if !valid_id(&tenant) || !valid_id(&client) {
        return Err("Enter the tenant as a domain or ID, such as contoso.onmicrosoft.com".into());
    }
    let scope = format!("{MANAGEMENT}/.default offline_access openid profile");
    let device = send(
        http()?
            .post(login_url(&tenant, "devicecode"))
            .form(&[("client_id", client.as_str()), ("scope", scope.as_str())]),
    )
    .await?;
    Ok((
        PendingSignIn {
            settings,
            tenant,
            client,
            device_code: text(&device["device_code"]),
            interval: device["interval"].as_u64().unwrap_or(5).max(1),
            expires_in: device["expires_in"].as_u64().unwrap_or(900),
        },
        text(&device["verification_uri"]),
        text(&device["user_code"]),
    ))
}

pub(super) async fn finish_sign_in(pending: PendingSignIn) -> Result<(Account, Value), String> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(pending.expires_in);
    let mut interval = pending.interval;
    while tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_secs(interval)).await;
        let answer = send(http()?.post(login_url(&pending.tenant, "token")).form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("client_id", pending.client.as_str()),
            ("device_code", pending.device_code.as_str()),
        ]))
        .await;
        match answer {
            Ok(token) => {
                let claims = id_token_claims(&token["id_token"]);
                let mut settings = pending.settings;
                // Renewals must go to the tenant the person actually signed in to.
                let tenant = text(&claims["tid"]);
                if valid_id(&tenant) {
                    settings.insert("tenant".into(), tenant);
                }
                settings.insert("clientId".into(), pending.client);
                let label = ["preferred_username", "name"]
                    .iter()
                    .map(|key| text(&claims[*key]))
                    .find(|value| !value.is_empty())
                    .unwrap_or_else(|| "Azure".into());
                let secret = json!({ "refreshToken": token["refresh_token"] });
                return Ok((Account::new("aks", "device", label, settings), secret));
            }
            Err(error) if error.code == "authorization_pending" || error.status == 0 => {}
            Err(error) if error.code == "slow_down" => interval += 5,
            Err(error) if error.code == "authorization_declined" => {
                return Err("The sign-in was declined in the browser".into())
            }
            Err(error) if error.code == "expired_token" => break,
            Err(error) => return Err(error.into()),
        }
    }
    Err("The sign-in was not finished in time. Start it again.".into())
}

pub(super) async fn account_for_cli() -> Result<Account, String> {
    let output = run_cli("az", &["account", "show", "--output", "json"]).await?;
    let value: Value = serde_json::from_str(&output).unwrap_or(Value::Null);
    let user = text(&value["user"]["name"]);
    Ok(Account::new(
        "aks",
        "cli",
        if user.is_empty() { "Azure CLI".into() } else { user },
        Settings::new(),
    ))
}

/// An Entra access token for `resource`, an address or an application ID.
async fn access_token(
    store: &Store,
    account: &Account,
    resource: &str,
) -> Result<ClusterToken, String> {
    if account.method == "cli" {
        let output = run_cli(
            "az",
            &["account", "get-access-token", "--resource", resource, "--output", "json"],
        )
        .await?;
        let value: Value = serde_json::from_str(&output)
            .map_err(|_| "The Azure CLI returned no token".to_string())?;
        return Ok(ClusterToken {
            token: text(&value["accessToken"]),
            expires_at: value["expires_on"]
                .as_i64()
                .and_then(|seconds| DateTime::from_timestamp(seconds, 0))
                .unwrap_or_else(|| Utc::now() + chrono::Duration::minutes(5)),
        });
    }
    let _lock = store.lock(&account.id).await;
    let secret = store.secret(&account.id)?;
    let refresh = text(&secret["refreshToken"]);
    let scope = format!("{resource}/.default offline_access");
    let token = send(
        http()?
            .post(login_url(account.setting("tenant"), "token"))
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", account.setting("clientId")),
                ("refresh_token", refresh.as_str()),
                ("scope", scope.as_str()),
            ]),
    )
    .await
    .map_err(|error| match error.code.as_str() {
        "invalid_grant" | "interaction_required" => sign_in_again("Azure"),
        _ => error.into(),
    })?;
    let next = text(&token["refresh_token"]);
    if !next.is_empty() && next != refresh {
        store.save_secret(&account.id, &json!({ "refreshToken": next }))?;
    }
    Ok(ClusterToken {
        token: text(&token["access_token"]),
        expires_at: Utc::now()
            + chrono::Duration::seconds((token["expires_in"].as_i64().unwrap_or(600) - 60).max(30)),
    })
}

/// Reads every page of a Resource Manager list, never leaving Azure's own host.
async fn list(token: &str, path: &str) -> Result<Vec<Value>, ApiError> {
    let mut items = Vec::new();
    let mut url = format!("{MANAGEMENT}{path}");
    while url.starts_with(&format!("{MANAGEMENT}/")) {
        let client = http().map_err(|message| ApiError {
            status: 0,
            code: String::new(),
            message,
        })?;
        let page = send(client.get(&url).bearer_auth(token)).await?;
        items.extend(page["value"].as_array().cloned().unwrap_or_default());
        url = text(&page["nextLink"]);
    }
    Ok(items)
}

fn aks_cluster(value: &Value, subscription: &str, subscription_id: &str) -> CloudCluster {
    let properties = &value["properties"];
    let power = text(&properties["powerState"]["code"]);
    let provisioning = text(&properties["provisioningState"]);
    let running = power != "Stopped" && !matches!(provisioning.as_str(), "Creating" | "Deleting" | "Failed");
    CloudCluster {
        name: text(&value["name"]),
        scope: subscription.to_string(),
        scope_id: subscription_id.to_string(),
        location: text(&value["location"]),
        version: Some(text(&properties["currentKubernetesVersion"]))
            .filter(|version| !version.is_empty())
            .unwrap_or_else(|| text(&properties["kubernetesVersion"])),
        status: if power == "Stopped" {
            power
        } else if provisioning.is_empty() || provisioning == "Succeeded" {
            "Running".into()
        } else {
            provisioning
        },
        running,
        resource_id: text(&value["id"]),
        ..Default::default()
    }
}

pub(super) async fn clusters(store: &Store, account: &Account) -> Result<ClusterListing, String> {
    let token = access_token(store, account, MANAGEMENT).await?.token;
    let subscriptions = list(&token, "/subscriptions?api-version=2022-12-01").await?;
    if subscriptions.is_empty() {
        return Err("This identity has no Azure subscriptions in this tenant. If yours is in another tenant, add the account again with that tenant.".into());
    }
    let token = &token;
    let results: Vec<_> = futures_util::stream::iter(subscriptions)
        .map(|subscription| async move {
            let id = text(&subscription["subscriptionId"]);
            let name = text(&subscription["displayName"]);
            let path = format!("/subscriptions/{id}/providers/Microsoft.ContainerService/managedClusters?api-version={AKS_API}");
            let found = list(token, &path).await;
            (id, name, found)
        })
        .buffer_unordered(PARALLEL_REQUESTS)
        .collect()
        .await;
    let mut listing = ClusterListing::default();
    for (id, name, found) in results {
        match found {
            Ok(items) => listing
                .clusters
                .extend(items.iter().map(|item| aks_cluster(item, &name, &id))),
            Err(error) => listing
                .notes
                .push(format!("{name}: {}", String::from(error))),
        }
    }
    Ok(listing)
}

/// Turns the kubeconfig Azure returns into a connection. Clusters with Entra ID get our
/// token command; the others come with their own certificate.
fn connection_from(kubeconfig: &Kubeconfig) -> Result<Connection, String> {
    let endpoint = kubeconfig
        .clusters
        .first()
        .and_then(|cluster| cluster.cluster.as_ref())
        .ok_or("Azure returned no address for this cluster")?;
    let user = kubeconfig
        .auth_infos
        .first()
        .and_then(|user| user.auth_info.as_ref())
        .ok_or("Azure returned no sign-in details for this cluster")?;
    let uses_entra = user.exec.is_some() || user.auth_provider.is_some();
    let server_id = user
        .exec
        .as_ref()
        .and_then(|exec| exec.args.as_ref())
        .and_then(|args| {
            let index = args.iter().position(|arg| arg == "--server-id")?;
            args.get(index + 1).cloned()
        })
        .filter(|id| valid_id(id))
        .unwrap_or_else(|| AKS_SERVER.to_string());
    Ok(Connection {
        server: endpoint.server.clone().unwrap_or_default(),
        certificate_authority: endpoint
            .certificate_authority_data
            .clone()
            .unwrap_or_default(),
        token_args: vec![("server-id".into(), server_id)],
        own_user: if uses_entra {
            None
        } else {
            Some(serde_json::to_value(user).map_err(|error| error.to_string())?)
        },
    })
}

pub(super) async fn connection(
    store: &Store,
    account: &Account,
    cluster: &CloudCluster,
) -> Result<Connection, String> {
    if !cluster.resource_id.starts_with("/subscriptions/")
        || cluster.resource_id.contains(['?', '#'])
        || cluster.resource_id.contains("..")
    {
        return Err("This cluster has no valid Azure identifier".into());
    }
    let token = access_token(store, account, MANAGEMENT).await?.token;
    let url = format!(
        "{MANAGEMENT}{}/listClusterUserCredential?api-version={AKS_API}&format=exec",
        cluster.resource_id
    );
    let value = send(http()?.post(url).bearer_auth(token).header("content-length", "0"))
        .await
        .map_err(|error| {
            if error.denied() {
                "Azure does not let you open this cluster. You need the “Azure Kubernetes Service Cluster User” role on it.".to_string()
            } else {
                error.into()
            }
        })?;
    let yaml = value["kubeconfigs"][0]["value"]
        .as_str()
        .and_then(|encoded| STANDARD.decode(encoded).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .ok_or("Azure returned no connection for this cluster")?;
    let kubeconfig = Kubeconfig::from_yaml(&yaml).map_err(|error| error.to_string())?;
    connection_from(&kubeconfig)
}

pub(super) async fn cluster_token(
    store: &Store,
    account: &Account,
    server_id: &str,
) -> Result<ClusterToken, String> {
    access_token(
        store,
        account,
        if server_id.is_empty() { AKS_SERVER } else { server_id },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kubeconfig(user: &str) -> Kubeconfig {
        Kubeconfig::from_yaml(&format!(
            "apiVersion: v1\nkind: Config\nclusters:\n- name: a\n  cluster: {{server: 'https://a.azmk8s.io:443', certificate-authority-data: Q0E=}}\ncontexts: []\nusers:\n- name: u\n  user: {user}\n"
        ))
        .unwrap()
    }

    #[test]
    fn entra_clusters_use_our_token_and_others_keep_their_certificate() {
        let entra = connection_from(&kubeconfig(
            "{exec: {apiVersion: client.authentication.k8s.io/v1beta1, command: kubelogin, args: [get-token, --server-id, 11111111-2222-3333-4444-555555555555]}}",
        ))
        .unwrap();
        assert!(entra.own_user.is_none());
        assert_eq!(entra.token_args[0].1, "11111111-2222-3333-4444-555555555555");
        assert_eq!(entra.server, "https://a.azmk8s.io:443");

        let local = connection_from(&kubeconfig(
            "{client-certificate-data: Q0VSVA==, client-key-data: S0VZ}",
        ))
        .unwrap();
        let user = local.own_user.unwrap();
        assert_eq!(user["client-certificate-data"], "Q0VSVA==");
        assert_eq!(user["client-key-data"], "S0VZ");
    }

    #[test]
    fn stopped_and_failed_clusters_are_not_offered_as_running() {
        let row = |power: &str, state: &str| {
            aks_cluster(
                &json!({ "name": "a", "location": "westeurope", "properties": { "powerState": { "code": power }, "provisioningState": state, "kubernetesVersion": "1.33" } }),
                "Sub",
                "id",
            )
        };
        assert_eq!(row("Running", "Succeeded").status, "Running");
        assert!(row("Running", "Upgrading").running);
        assert!(!row("Stopped", "Succeeded").running);
        assert!(!row("Running", "Failed").running);
        assert_eq!(row("Running", "Succeeded").version, "1.33");
    }

    #[test]
    fn tenant_cannot_change_the_sign_in_address() {
        assert!(valid_id("contoso.onmicrosoft.com") && valid_id(DEFAULT_CLIENT));
        for bad in ["", "a/b", "a?b", "../x", "a b", "a@evil.com"] {
            assert!(!valid_id(bad), "{bad}");
        }
    }
}
