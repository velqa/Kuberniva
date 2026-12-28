//! Amazon EKS: IAM Identity Center sign-in or a local AWS profile, cluster discovery across
//! accounts and regions, and the presigned STS request EKS accepts as a token.

use super::{
    http, run_cli, send, sign_in_again, text, Account, ApiError, CloudCluster, ClusterListing,
    ClusterToken, Connection, Settings, Store, PARALLEL_REQUESTS,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use hmac::{Hmac, Mac};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    time::Duration,
};

/// Regions AWS turns on for every account; others are opt-in and can be typed by hand.
const DEFAULT_REGIONS: [&str; 17] = [
    "us-east-1",
    "us-east-2",
    "us-west-1",
    "us-west-2",
    "ca-central-1",
    "eu-west-1",
    "eu-west-2",
    "eu-west-3",
    "eu-central-1",
    "eu-north-1",
    "ap-south-1",
    "ap-northeast-1",
    "ap-northeast-2",
    "ap-northeast-3",
    "ap-southeast-1",
    "ap-southeast-2",
    "sa-east-1",
];
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";

#[derive(Clone)]
pub(super) struct Credentials {
    access_key: String,
    secret_key: String,
    session_token: String,
}

// ── Signature Version 4 ───────────────────────────────────────────────────────────────

fn hmac(key: &[u8], data: &str) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(data.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn sha256_hex(data: &str) -> String {
    format!("{:x}", Sha256::digest(data.as_bytes()))
}

/// RFC 3986 encoding, as SigV4 requires.
fn encode(value: &str, keep_slash: bool) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b'/' if keep_slash => out.push('/'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

struct Signing<'a> {
    credentials: &'a Credentials,
    region: &'a str,
    service: &'a str,
    now: DateTime<Utc>,
}

impl Signing<'_> {
    fn stamp(&self) -> String {
        self.now.format("%Y%m%dT%H%M%SZ").to_string()
    }

    fn scope(&self) -> String {
        format!(
            "{}/{}/{}/aws4_request",
            self.now.format("%Y%m%d"),
            self.region,
            self.service
        )
    }

    fn canonical_query(query: &BTreeMap<String, String>) -> String {
        query
            .iter()
            .map(|(name, value)| format!("{}={}", encode(name, false), encode(value, false)))
            .collect::<Vec<_>>()
            .join("&")
    }

    /// The signature of a request with an empty body. `headers` are lowercase and sorted.
    fn signature(
        &self,
        method: &str,
        path: &str,
        query: &BTreeMap<String, String>,
        headers: &BTreeMap<String, String>,
    ) -> String {
        let names = headers.keys().cloned().collect::<Vec<_>>().join(";");
        let lines = headers
            .iter()
            .map(|(name, value)| format!("{name}:{value}\n"))
            .collect::<String>();
        let canonical = format!(
            "{method}\n{path}\n{}\n{lines}\n{names}\n{}",
            Self::canonical_query(query),
            sha256_hex("")
        );
        let to_sign = format!(
            "AWS4-HMAC-SHA256\n{}\n{}\n{}",
            self.stamp(),
            self.scope(),
            sha256_hex(&canonical)
        );
        let mut key = format!("AWS4{}", self.credentials.secret_key).into_bytes();
        for part in [
            self.now.format("%Y%m%d").to_string().as_str(),
            self.region,
            self.service,
            "aws4_request",
        ] {
            key = hmac(&key, part);
        }
        hmac(&key, &to_sign)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}

fn host(service: &str, region: &str) -> String {
    let suffix = if region.starts_with("cn-") {
        "amazonaws.com.cn"
    } else {
        "amazonaws.com"
    };
    format!("{service}.{region}.{suffix}")
}

/// Region names become part of a host name, so nothing else may pass.
fn valid_region(region: &str) -> bool {
    (4..=32).contains(&region.len())
        && region.contains('-')
        && region
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn regions(value: &str) -> Result<Vec<String>, String> {
    let named: Vec<String> = value
        .split([',', ' '])
        .map(str::trim)
        .filter(|region| !region.is_empty())
        .map(str::to_string)
        .collect();
    if let Some(bad) = named.iter().find(|region| !valid_region(region)) {
        return Err(format!("“{bad}” is not an AWS region name, such as us-east-1"));
    }
    Ok(if named.is_empty() {
        DEFAULT_REGIONS.iter().map(|name| name.to_string()).collect()
    } else {
        named
    })
}

async fn eks_get(
    credentials: &Credentials,
    region: &str,
    path: &str,
    query: BTreeMap<String, String>,
) -> Result<Value, ApiError> {
    let host = host("eks", region);
    let signing = Signing {
        credentials,
        region,
        service: "eks",
        now: Utc::now(),
    };
    let mut headers = BTreeMap::from([
        ("host".to_string(), host.clone()),
        ("x-amz-date".to_string(), signing.stamp()),
    ]);
    if !credentials.session_token.is_empty() {
        headers.insert(
            "x-amz-security-token".into(),
            credentials.session_token.clone(),
        );
    }
    let signature = signing.signature("GET", path, &query, &headers);
    let names = headers.keys().cloned().collect::<Vec<_>>().join(";");
    let mut url = format!("https://{host}{path}");
    if !query.is_empty() {
        url = format!("{url}?{}", Signing::canonical_query(&query));
    }
    let client = http().map_err(|message| ApiError {
        status: 0,
        code: String::new(),
        message,
    })?;
    let mut request = client.get(url).header(
        "authorization",
        format!(
            "AWS4-HMAC-SHA256 Credential={}/{}, SignedHeaders={names}, Signature={signature}",
            credentials.access_key,
            signing.scope()
        ),
    );
    for (name, value) in headers.iter().filter(|(name, _)| *name != "host") {
        request = request.header(name, value);
    }
    send(request).await
}

/// EKS accepts a presigned `sts:GetCallerIdentity` URL, bound to one cluster, as a token.
fn presigned_token(
    credentials: &Credentials,
    region: &str,
    cluster: &str,
    now: DateTime<Utc>,
) -> ClusterToken {
    let host = host("sts", region);
    let signing = Signing {
        credentials,
        region,
        service: "sts",
        now,
    };
    let headers = BTreeMap::from([
        ("host".to_string(), host.clone()),
        ("x-k8s-aws-id".to_string(), cluster.to_string()),
    ]);
    let mut query = BTreeMap::from(
        [
            ("Action", "GetCallerIdentity".to_string()),
            ("Version", "2011-06-15".to_string()),
            ("X-Amz-Algorithm", "AWS4-HMAC-SHA256".to_string()),
            (
                "X-Amz-Credential",
                format!("{}/{}", credentials.access_key, signing.scope()),
            ),
            ("X-Amz-Date", signing.stamp()),
            ("X-Amz-Expires", "60".to_string()),
            ("X-Amz-SignedHeaders", "host;x-k8s-aws-id".to_string()),
        ]
        .map(|(name, value)| (name.to_string(), value)),
    );
    if !credentials.session_token.is_empty() {
        query.insert(
            "X-Amz-Security-Token".into(),
            credentials.session_token.clone(),
        );
    }
    let signature = signing.signature("GET", "/", &query, &headers);
    let url = format!(
        "https://{host}/?{}&X-Amz-Signature={signature}",
        Signing::canonical_query(&query)
    );
    ClusterToken {
        token: format!("k8s-aws-v1.{}", URL_SAFE_NO_PAD.encode(url)),
        // EKS honours the token for 15 minutes; renew a little earlier.
        expires_at: now + chrono::Duration::minutes(14),
    }
}

// ── Local profiles ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(super) struct Profile {
    name: String,
    region: String,
    /// "keys" works on its own; "sso" can sign in here; anything else needs the AWS CLI.
    kind: String,
    sso_start_url: String,
    sso_region: String,
}

type Sections = BTreeMap<String, BTreeMap<String, String>>;

fn parse_ini(source: &str) -> Sections {
    let mut sections = Sections::new();
    let mut current = String::new();
    for line in source.lines() {
        // Indented lines are nested settings (for example under `s3 =`), not profile keys.
        if line.starts_with([' ', '\t']) {
            continue;
        }
        let line = line.trim();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|rest| rest.split(']').next()) {
            current = name.split_whitespace().collect::<Vec<_>>().join(" ");
            sections.entry(current.clone()).or_default();
        } else if let Some((key, value)) = line.split_once('=') {
            sections
                .entry(current.clone())
                .or_default()
                .insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    sections
}

fn read_aws_file(variable: &str, name: &str) -> Sections {
    let path = std::env::var_os(variable).map(PathBuf::from).or_else(|| {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".aws").join(name))
    });
    path.and_then(|path| std::fs::read_to_string(path).ok())
        .map(|source| parse_ini(&source))
        .unwrap_or_default()
}

fn profiles_from(config: &Sections, credentials: &Sections) -> Vec<Profile> {
    let mut merged: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (section, values) in config {
        let name = match section.strip_prefix("profile ") {
            Some(name) => name,
            None if section == "default" => section,
            None => continue,
        };
        merged.entry(name.into()).or_default().extend(values.clone());
    }
    for (name, values) in credentials {
        merged.entry(name.clone()).or_default().extend(values.clone());
    }
    merged
        .into_iter()
        .map(|(name, values)| {
            let get = |key: &str| values.get(key).cloned().unwrap_or_default();
            let session = config
                .get(&format!("sso-session {}", get("sso_session")))
                .cloned()
                .unwrap_or_default();
            let sso = |key: &str| {
                Some(get(key))
                    .filter(|value| !value.is_empty())
                    .or_else(|| session.get(key).cloned())
                    .unwrap_or_default()
            };
            let sso_start_url = sso("sso_start_url");
            Profile {
                region: get("region"),
                kind: if values.contains_key("role_arn") {
                    "role"
                } else if values.contains_key("aws_access_key_id") {
                    "keys"
                } else if !sso_start_url.is_empty() {
                    "sso"
                } else {
                    "other"
                }
                .into(),
                sso_region: sso("sso_region"),
                sso_start_url,
                name,
            }
        })
        .collect()
}

pub(super) fn local_profiles() -> Vec<Profile> {
    profiles_from(
        &read_aws_file("AWS_CONFIG_FILE", "config"),
        &read_aws_file("AWS_SHARED_CREDENTIALS_FILE", "credentials"),
    )
}

async fn profile_credentials(name: &str) -> Result<Credentials, String> {
    let config = read_aws_file("AWS_CONFIG_FILE", "config");
    let shared = read_aws_file("AWS_SHARED_CREDENTIALS_FILE", "credentials");
    let from_config = if name == "default" {
        config.get("default")
    } else {
        config.get(&format!("profile {name}"))
    };
    let get = |key: &str| {
        [shared.get(name), from_config]
            .into_iter()
            .flatten()
            .find_map(|values| values.get(key).cloned())
            .unwrap_or_default()
    };
    let (access_key, secret_key) = (get("aws_access_key_id"), get("aws_secret_access_key"));
    if get("role_arn").is_empty() && !access_key.is_empty() && !secret_key.is_empty() {
        return Ok(Credentials {
            access_key,
            secret_key,
            session_token: get("aws_session_token"),
        });
    }
    // Roles, SSO, and credential processes are resolved by the AWS CLI itself.
    let output = run_cli(
        "aws",
        &["configure", "export-credentials", "--profile", name, "--format", "process"],
    )
    .await
    .map_err(|error| format!("AWS profile “{name}” needs the AWS CLI. {error}"))?;
    let value: Value = serde_json::from_str(&output)
        .map_err(|_| format!("The AWS CLI returned no credentials for “{name}”"))?;
    Ok(Credentials {
        access_key: text(&value["AccessKeyId"]),
        secret_key: text(&value["SecretAccessKey"]),
        session_token: text(&value["SessionToken"]),
    })
}

pub(super) async fn account_for_profile(settings: Settings) -> Result<Account, String> {
    let name = settings.get("profile").cloned().unwrap_or_default();
    if name.is_empty() {
        return Err("Choose an AWS profile".into());
    }
    regions(settings.get("regions").map(String::as_str).unwrap_or(""))?;
    profile_credentials(&name).await?;
    Ok(Account::new("eks", "profile", format!("Profile {name}"), settings))
}

// ── IAM Identity Center ───────────────────────────────────────────────────────────────

pub(super) struct PendingSignIn {
    settings: Settings,
    region: String,
    client_id: String,
    client_secret: String,
    device_code: String,
    interval: u64,
    expires_in: u64,
}

pub(super) async fn start_sign_in(
    mut settings: Settings,
) -> Result<(PendingSignIn, String, String), String> {
    let start_url = settings
        .get("startUrl")
        .map(|url| url.trim().trim_end_matches('/').trim_end_matches('#').to_string())
        .unwrap_or_default();
    if !start_url.starts_with("https://") {
        return Err("Enter your AWS access portal address, such as https://acme.awsapps.com/start".into());
    }
    let region = settings
        .get("ssoRegion")
        .map(|region| region.trim().to_string())
        .unwrap_or_default();
    if !valid_region(&region) {
        return Err("Enter the region of your IAM Identity Center, such as us-east-1".into());
    }
    regions(settings.get("regions").map(String::as_str).unwrap_or(""))?;
    settings.insert("startUrl".into(), start_url.clone());
    settings.insert("ssoRegion".into(), region.clone());

    let base = format!("https://{}", host("oidc", &region));
    let client = send(http()?.post(format!("{base}/client/register")).json(&json!({
        "clientName": "Kuberniva",
        "clientType": "public",
        "scopes": ["sso:account:access"],
        "grantTypes": [DEVICE_GRANT, "refresh_token"],
    })))
    .await?;
    let device = send(http()?.post(format!("{base}/device_authorization")).json(&json!({
        "clientId": client["clientId"],
        "clientSecret": client["clientSecret"],
        "startUrl": start_url,
    })))
    .await
    .map_err(|error| match error.code.as_str() {
        "invalid_request" | "InvalidRequestException" => {
            "AWS did not recognise this portal address in that region".to_string()
        }
        _ => error.into(),
    })?;
    Ok((
        PendingSignIn {
            settings,
            region,
            client_id: text(&client["clientId"]),
            client_secret: text(&client["clientSecret"]),
            device_code: text(&device["deviceCode"]),
            interval: device["interval"].as_u64().unwrap_or(5).max(1),
            expires_in: device["expiresIn"].as_u64().unwrap_or(600),
        },
        text(&device["verificationUriComplete"]),
        text(&device["userCode"]),
    ))
}

fn token_secret(client_id: &str, client_secret: &str, token: &Value, previous: &str) -> Value {
    let expires_in = token["expiresIn"].as_i64().unwrap_or(3600);
    json!({
        "clientId": client_id,
        "clientSecret": client_secret,
        "accessToken": token["accessToken"],
        "refreshToken": token["refreshToken"].as_str().unwrap_or(previous),
        "expiresAt": Utc::now().timestamp() + expires_in,
    })
}

pub(super) async fn finish_sign_in(pending: PendingSignIn) -> Result<(Account, Value), String> {
    let url = format!("https://{}/token", host("oidc", &pending.region));
    let deadline = tokio::time::Instant::now() + Duration::from_secs(pending.expires_in);
    let mut interval = pending.interval;
    while tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_secs(interval)).await;
        let answer = send(http()?.post(&url).json(&json!({
            "clientId": pending.client_id,
            "clientSecret": pending.client_secret,
            "grantType": DEVICE_GRANT,
            "deviceCode": pending.device_code,
        })))
        .await;
        match answer {
            Ok(token) => {
                let label = pending.settings["startUrl"]
                    .trim_start_matches("https://")
                    .split(['.', '/'])
                    .next()
                    .unwrap_or("AWS")
                    .to_string();
                let secret =
                    token_secret(&pending.client_id, &pending.client_secret, &token, "");
                return Ok((Account::new("eks", "sso", label, pending.settings), secret));
            }
            Err(error) if error.code == "authorization_pending" || error.status == 0 => {}
            Err(error) if error.code == "slow_down" => interval += 5,
            Err(error) if error.code == "access_denied" => {
                return Err("The sign-in was declined in the browser".into())
            }
            Err(error) => return Err(error.into()),
        }
    }
    Err("The sign-in was not finished in time. Start it again.".into())
}

async fn sso_access_token(store: &Store, account: &Account) -> Result<String, String> {
    let fresh = |secret: &Value| {
        (secret["expiresAt"].as_i64().unwrap_or(0) > Utc::now().timestamp() + 60)
            .then(|| text(&secret["accessToken"]))
    };
    if let Some(token) = fresh(&store.secret(&account.id)?) {
        return Ok(token);
    }
    let _lock = store.lock(&account.id).await;
    // Another process may have renewed it while this one waited.
    let secret = store.secret(&account.id)?;
    if let Some(token) = fresh(&secret) {
        return Ok(token);
    }
    let refresh = text(&secret["refreshToken"]);
    if refresh.is_empty() {
        return Err(sign_in_again("AWS"));
    }
    let url = format!("https://{}/token", host("oidc", account.setting("ssoRegion")));
    let token = send(http()?.post(url).json(&json!({
        "clientId": secret["clientId"],
        "clientSecret": secret["clientSecret"],
        "grantType": "refresh_token",
        "refreshToken": refresh,
    })))
    .await
    .map_err(|error| match error.status {
        400 | 401 => sign_in_again("AWS"),
        _ => error.into(),
    })?;
    let renewed = token_secret(
        &text(&secret["clientId"]),
        &text(&secret["clientSecret"]),
        &token,
        &refresh,
    );
    store.save_secret(&account.id, &renewed)?;
    Ok(text(&renewed["accessToken"]))
}

async fn portal_get(
    account: &Account,
    token: &str,
    path: &str,
    query: &[(&str, &str)],
) -> Result<Value, String> {
    let url = format!(
        "https://{}/{path}",
        host("portal.sso", account.setting("ssoRegion"))
    );
    send(
        http()?
            .get(url)
            .query(query)
            .header("x-amz-sso_bearer_token", token),
    )
    .await
    .map_err(|error| match error.status {
        401 => sign_in_again("AWS"),
        _ => error.into(),
    })
}

async fn portal_list(
    account: &Account,
    token: &str,
    path: &str,
    query: &[(&str, &str)],
    field: &str,
) -> Result<Vec<Value>, String> {
    let mut items = Vec::new();
    let mut next = String::new();
    loop {
        let mut page_query = query.to_vec();
        page_query.push(("max_result", "100"));
        if !next.is_empty() {
            page_query.push(("next_token", &next));
        }
        let page = portal_get(account, token, path, &page_query).await?;
        items.extend(page[field].as_array().cloned().unwrap_or_default());
        next = text(&page["nextToken"]);
        if next.is_empty() {
            return Ok(items);
        }
    }
}

async fn role_credentials(
    account: &Account,
    token: &str,
    account_id: &str,
    role: &str,
) -> Result<Credentials, String> {
    let value = portal_get(
        account,
        token,
        "federation/credentials",
        &[("account_id", account_id), ("role_name", role)],
    )
    .await?;
    let value = &value["roleCredentials"];
    Ok(Credentials {
        access_key: text(&value["accessKeyId"]),
        secret_key: text(&value["secretAccessKey"]),
        session_token: text(&value["sessionToken"]),
    })
}

async fn credentials_for(
    store: &Store,
    account: &Account,
    account_id: &str,
    role: &str,
) -> Result<Credentials, String> {
    if account.method == "profile" {
        return profile_credentials(account.setting("profile")).await;
    }
    let token = sso_access_token(store, account).await?;
    role_credentials(account, &token, account_id, role).await
}

// ── Discovery ─────────────────────────────────────────────────────────────────────────

fn eks_cluster(value: &Value, region: &str) -> CloudCluster {
    let status = text(&value["status"]);
    let arn = text(&value["arn"]);
    let account_id = arn.split(':').nth(4).unwrap_or_default().to_string();
    CloudCluster {
        name: text(&value["name"]),
        location: region.to_string(),
        version: text(&value["version"]),
        running: matches!(status.as_str(), "ACTIVE" | "UPDATING"),
        status: match status.as_str() {
            "ACTIVE" => "Running".into(),
            other => {
                let lower = other.to_lowercase();
                lower[..1.min(lower.len())].to_uppercase() + lower.get(1..).unwrap_or_default()
            }
        },
        scope: account_id.clone(),
        scope_id: account_id,
        resource_id: arn,
        ..Default::default()
    }
}

async fn region_clusters(
    credentials: &Credentials,
    region: &str,
) -> Result<Vec<CloudCluster>, ApiError> {
    let mut names = Vec::new();
    let mut next = String::new();
    loop {
        let mut query = BTreeMap::from([("maxResults".to_string(), "100".to_string())]);
        if !next.is_empty() {
            query.insert("nextToken".into(), next);
        }
        let page = eks_get(credentials, region, "/clusters", query).await?;
        names.extend(
            page["clusters"]
                .as_array()
                .into_iter()
                .flatten()
                .map(text),
        );
        next = text(&page["nextToken"]);
        if next.is_empty() {
            break;
        }
    }
    let described = futures_util::stream::iter(names)
        .map(|name| async move {
            let path = format!("/clusters/{}", encode(&name, false));
            match eks_get(credentials, region, &path, BTreeMap::new()).await {
                Ok(value) => eks_cluster(&value["cluster"], region),
                // Listing is allowed but describing is not: still show that it exists.
                Err(_) => CloudCluster {
                    name,
                    location: region.to_string(),
                    status: "Details not permitted".into(),
                    ..Default::default()
                },
            }
        })
        .buffer_unordered(PARALLEL_REQUESTS)
        .collect()
        .await;
    Ok(described)
}

/// Reads every region. `Err` only when none of them could be read.
async fn all_regions(
    credentials: &Credentials,
    regions: &[String],
) -> Result<Vec<CloudCluster>, ApiError> {
    let results: Vec<_> = futures_util::stream::iter(regions.to_vec())
        .map(|region| async move { region_clusters(credentials, &region).await })
        .buffer_unordered(PARALLEL_REQUESTS)
        .collect()
        .await;
    let mut clusters = Vec::new();
    let mut failure = None;
    let mut any = false;
    for result in results {
        match result {
            Ok(found) => {
                any = true;
                clusters.extend(found);
            }
            Err(error) => failure = Some(error),
        }
    }
    match failure {
        Some(error) if !any => Err(error),
        _ => Ok(clusters),
    }
}

pub(super) async fn clusters(store: &Store, account: &Account) -> Result<ClusterListing, String> {
    let regions = regions(account.setting("regions"))?;
    if account.method == "profile" {
        let credentials = profile_credentials(account.setting("profile")).await?;
        return Ok(ClusterListing {
            clusters: all_regions(&credentials, &regions).await?,
            notes: Vec::new(),
        });
    }
    let token = sso_access_token(store, account).await?;
    let accounts = portal_list(account, &token, "assignment/accounts", &[], "accountList").await?;
    let (token, regions) = (&token, &regions);
    let listings: Vec<ClusterListing> = futures_util::stream::iter(accounts)
        .map(|entry| async move {
            let id = text(&entry["accountId"]);
            let name = Some(text(&entry["accountName"]))
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| id.clone());
            account_clusters(account, token, regions, &id, &name)
                .await
                .unwrap_or_else(|error| ClusterListing {
                    clusters: Vec::new(),
                    notes: vec![format!("{name}: {error}")],
                })
        })
        .buffer_unordered(4)
        .collect()
        .await;
    let mut all = ClusterListing::default();
    for listing in listings {
        all.clusters.extend(listing.clusters);
        all.notes.extend(listing.notes);
    }
    Ok(all)
}

/// Lists one AWS account with the first role that is allowed to see its clusters.
async fn account_clusters(
    account: &Account,
    token: &str,
    regions: &[String],
    id: &str,
    name: &str,
) -> Result<ClusterListing, String> {
    let roles: Vec<String> = portal_list(
        account,
        token,
        "assignment/roles",
        &[("account_id", id)],
        "roleList",
    )
    .await?
    .iter()
    .map(|role| text(&role["roleName"]))
    .collect();
    for role in &roles {
        let credentials = role_credentials(account, token, id, role).await?;
        match all_regions(&credentials, regions).await {
            Ok(mut clusters) => {
                for cluster in &mut clusters {
                    cluster.scope = name.to_string();
                    cluster.scope_id = id.to_string();
                    cluster.role = role.clone();
                    cluster.roles = roles.clone();
                }
                return Ok(ClusterListing {
                    clusters,
                    notes: Vec::new(),
                });
            }
            Err(error) if error.denied() => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err("none of your roles may list EKS clusters".into())
}

pub(super) async fn connection(
    store: &Store,
    account: &Account,
    cluster: &CloudCluster,
) -> Result<Connection, String> {
    if !valid_region(&cluster.location) {
        return Err("This cluster has no valid AWS region".into());
    }
    let credentials = credentials_for(store, account, &cluster.scope_id, &cluster.role).await?;
    let path = format!("/clusters/{}", encode(&cluster.name, false));
    let value = eks_get(&credentials, &cluster.location, &path, BTreeMap::new()).await?;
    let value = &value["cluster"];
    let server = text(&value["endpoint"]);
    if server.is_empty() {
        return Err("AWS has not given this cluster an address yet".into());
    }
    Ok(Connection {
        server,
        certificate_authority: text(&value["certificateAuthority"]["data"]),
        token_args: [
            ("cluster", &cluster.name),
            ("region", &cluster.location),
            ("aws-account", &cluster.scope_id),
            ("role", &cluster.role),
        ]
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(name, value)| (name.to_string(), value.clone()))
        .collect(),
        own_user: None,
    })
}

pub(super) async fn cluster_token(
    store: &Store,
    account: &Account,
    args: &HashMap<String, String>,
) -> Result<ClusterToken, String> {
    let argument = |name: &str| args.get(name).map(String::as_str).unwrap_or_default();
    let region = argument("region");
    if !valid_region(region) {
        return Err("This connection has no valid AWS region".into());
    }
    let credentials =
        credentials_for(store, account, argument("aws-account"), argument("role")).await?;
    Ok(presigned_token(
        &credentials,
        region,
        argument("cluster"),
        Utc::now(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example_credentials() -> Credentials {
        Credentials {
            access_key: "AKIDEXAMPLE".into(),
            secret_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into(),
            session_token: String::new(),
        }
    }

    /// `get-vanilla-query-order-key-case` from the AWS Signature Version 4 test suite.
    #[test]
    fn signature_matches_the_published_aws_example() {
        let credentials = example_credentials();
        let signing = Signing {
            credentials: &credentials,
            region: "us-east-1",
            service: "service",
            now: "2015-08-30T12:36:00Z".parse().unwrap(),
        };
        let headers = BTreeMap::from([
            ("host".to_string(), "example.amazonaws.com".to_string()),
            ("x-amz-date".to_string(), "20150830T123600Z".to_string()),
        ]);
        let query = BTreeMap::from([
            ("Param2".to_string(), "value2".to_string()),
            ("Param1".to_string(), "value1".to_string()),
        ]);
        assert_eq!(
            signing.signature("GET", "/", &query, &headers),
            "b97d918cfa904a5beff61c982a1b6f458b799221646efd99d3219ec94cdf2500"
        );
    }

    #[test]
    fn eks_token_is_a_presigned_identity_request_for_one_cluster() {
        let mut credentials = example_credentials();
        credentials.session_token = "a/b+c=".into();
        let now = "2026-01-02T03:04:05Z".parse().unwrap();
        let token = presigned_token(&credentials, "eu-west-1", "prod", now);
        let encoded = token.token.strip_prefix("k8s-aws-v1.").unwrap();
        assert!(!encoded.contains('='));
        let url = String::from_utf8(URL_SAFE_NO_PAD.decode(encoded).unwrap()).unwrap();
        assert!(url.starts_with("https://sts.eu-west-1.amazonaws.com/?Action=GetCallerIdentity&"));
        assert!(url.contains("X-Amz-Expires=60"));
        assert!(url.contains("X-Amz-SignedHeaders=host%3Bx-k8s-aws-id"));
        assert!(url.contains("X-Amz-Security-Token=a%2Fb%2Bc%3D"));
        assert!(!url.contains("wJalrXUtnFEMI"));
        assert_eq!(token.expires_at - now, chrono::Duration::minutes(14));
    }

    #[test]
    fn region_names_cannot_redirect_a_request() {
        assert!(valid_region("us-gov-west-1"));
        for bad in ["evil.com/", "us-east-1.evil.com", "", "US-EAST-1", "a@b-c"] {
            assert!(!valid_region(bad), "{bad}");
        }
        assert_eq!(regions("eu-west-1, us-east-1").unwrap().len(), 2);
        assert_eq!(regions("").unwrap().len(), DEFAULT_REGIONS.len());
        assert!(regions("eu-west-1, nope!").is_err());
        assert_eq!(host("eks", "cn-north-1"), "eks.cn-north-1.amazonaws.com.cn");
    }

    #[test]
    fn profiles_merge_both_files_and_resolve_sso_sessions() {
        let config = parse_ini(
            "[default]\nregion = us-east-1\n[profile dev]\nsso_session = corp\nregion=eu-west-1\ns3 =\n  max_concurrent_requests = 20\n[sso-session corp]\nsso_start_url = https://corp.awsapps.com/start\nsso_region = us-west-2\n[profile admin]\nrole_arn = arn:aws:iam::1:role/x\nsource_profile = default\n",
        );
        let credentials =
            parse_ini("# keys\n[default]\naws_access_key_id = AK\naws_secret_access_key = S=K\n");
        assert_eq!(credentials["default"]["aws_secret_access_key"], "S=K");
        let profiles = profiles_from(&config, &credentials);
        let kinds: Vec<_> = profiles
            .iter()
            .map(|profile| (profile.name.as_str(), profile.kind.as_str()))
            .collect();
        assert_eq!(kinds, [("admin", "role"), ("default", "keys"), ("dev", "sso")]);
        assert_eq!(profiles[2].sso_start_url, "https://corp.awsapps.com/start");
        assert_eq!(profiles[2].sso_region, "us-west-2");
    }

    #[test]
    fn cluster_description_becomes_a_row() {
        let cluster = eks_cluster(
            &json!({ "name": "prod", "status": "ACTIVE", "version": "1.34", "arn": "arn:aws:eks:us-east-1:111122223333:cluster/prod" }),
            "us-east-1",
        );
        assert_eq!((cluster.scope_id.as_str(), cluster.status.as_str()), ("111122223333", "Running"));
        assert!(cluster.running);
        let creating = eks_cluster(&json!({ "name": "new", "status": "CREATING" }), "us-east-1");
        assert_eq!(creating.status, "Creating");
        assert!(!creating.running);
    }
}
