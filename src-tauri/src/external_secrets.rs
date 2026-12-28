//! One picture of External Secrets Operator: which secrets sync, which do not and why,
//! the store behind each, and the workloads that use the result, including Pods still
//! running with a value that has since changed. Secret values are never read; only
//! metadata is.

use super::*;
use chrono::DateTime;
use k8s_openapi::api::{apps::v1::Deployment, core::v1::Secret};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OverviewRequest {
    kubeconfig_path: Option<String>,
    context: Option<String>,
    /// Empty or "all namespaces" for the whole cluster.
    namespace: Option<String>,
    /// The operator's types this cluster serves, in the version it serves them.
    resources: Vec<TypeRef>,
}

#[derive(Debug, Clone, Deserialize)]
struct TypeRef {
    group: String,
    version: String,
    kind: String,
    plural: String,
    namespaced: bool,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Overview {
    operator: Option<Operator>,
    secrets: Vec<SyncedSecret>,
    stores: Vec<StoreRow>,
    others: Vec<OtherRow>,
    /// Parts that could not be read with this identity.
    notes: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Operator {
    name: String,
    namespace: String,
    ready: i32,
    desired: i32,
    version: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncedSecret {
    name: String,
    namespace: String,
    /// "synced", "failed", "late", or "pending".
    state: &'static str,
    reason: String,
    message: String,
    /// The Secret it writes.
    target: String,
    creation_policy: String,
    store_kind: String,
    store_name: String,
    /// "ready", "failed", or "" when unknown.
    store_state: &'static str,
    store_message: String,
    provider: String,
    refresh_interval: String,
    refreshed_at: Option<String>,
    next_refresh_at: Option<String>,
    /// When the Secret's contents last changed, which is not every refresh.
    changed_at: Option<String>,
    keys: Vec<KeyRow>,
    users: Vec<UserRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct KeyRow {
    /// Empty when a whole entry is copied and its keys are not named here.
    secret_key: String,
    remote_key: String,
    property: String,
}

/// A workload that uses the Secret.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct UserRow {
    kind: String,
    name: String,
    /// One of its Pods, to open.
    pod: String,
    pods: usize,
    /// "environment", "volume", or both.
    uses: Vec<&'static str>,
    /// Pods that started before the last change and will not see it until they restart.
    outdated_pods: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoreRow {
    kind: String,
    name: String,
    namespace: String,
    state: &'static str,
    reason: String,
    message: String,
    provider: String,
    used_by: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct OtherRow {
    kind: String,
    name: String,
    namespace: String,
    state: &'static str,
    message: String,
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

fn ready_condition(object: &Value) -> Option<&Value> {
    object["status"]["conditions"]
        .as_array()?
        .iter()
        .find(|condition| condition["type"] == "Ready")
}

fn ready_state(object: &Value) -> (&'static str, String, String) {
    match ready_condition(object) {
        Some(condition) => (
            if condition["status"] == "True" {
                "ready"
            } else {
                "failed"
            },
            string(&condition["reason"]),
            string(&condition["message"]),
        ),
        None => ("", String::new(), String::new()),
    }
}

/// Go durations as Kubernetes writes them, such as "1h0m0s", "15s", or "1.5h".
fn duration_seconds(value: &str) -> Option<i64> {
    let mut total = 0.0;
    let mut number = String::new();
    let mut unit = String::new();
    let mut parts = Vec::new();
    for char in value.trim().chars() {
        if char.is_ascii_digit() || char == '.' {
            if !unit.is_empty() {
                parts.push((std::mem::take(&mut number), std::mem::take(&mut unit)));
            }
            number.push(char);
        } else {
            unit.push(char);
        }
    }
    if number.is_empty() {
        return None;
    }
    parts.push((number, unit));
    for (number, unit) in parts {
        let scale = match unit.as_str() {
            "h" => 3600.0,
            "m" => 60.0,
            "s" => 1.0,
            "" if number == "0" => 0.0,
            "ms" | "us" | "µs" | "ns" => 0.0,
            _ => return None,
        };
        total += number.parse::<f64>().ok()? * scale;
    }
    Some(total as i64)
}

fn time(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|time| time.with_timezone(&Utc))
}

fn key_rows(spec: &Value) -> Vec<KeyRow> {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let mut rows: Vec<KeyRow> = list(&spec["data"])
        .iter()
        .map(|entry| KeyRow {
            secret_key: string(&entry["secretKey"]),
            remote_key: string(&entry["remoteRef"]["key"]),
            property: string(&entry["remoteRef"]["property"]),
        })
        .collect();
    for entry in list(&spec["dataFrom"]) {
        let generator = &entry["sourceRef"]["generatorRef"];
        let (remote_key, property) = if entry["extract"].is_object() {
            (
                string(&entry["extract"]["key"]),
                string(&entry["extract"]["property"]),
            )
        } else if entry["find"].is_object() {
            let find = &entry["find"];
            let pattern = string(&find["name"]["regexp"]);
            let place = string(&find["path"]);
            (
                match (place.is_empty(), pattern.is_empty()) {
                    (false, false) => format!("{place} matching {pattern}"),
                    (true, false) => format!("names matching {pattern}"),
                    (false, true) => place,
                    _ => "entries with matching tags".into(),
                },
                String::new(),
            )
        } else if generator.is_object() {
            (
                format!(
                    "generated by {} {}",
                    string(&generator["kind"]),
                    string(&generator["name"])
                ),
                String::new(),
            )
        } else {
            continue;
        };
        rows.push(KeyRow {
            secret_key: String::new(),
            remote_key,
            property,
        });
    }
    rows
}

fn provider_of(store: &Value) -> String {
    store["spec"]["provider"]
        .as_object()
        .and_then(|provider| provider.keys().next().cloned())
        .unwrap_or_default()
}

fn synced_secret(object: &Value, now: DateTime<Utc>) -> SyncedSecret {
    let spec = &object["spec"];
    let name = string(&object["metadata"]["name"]);
    let (ready, reason, message) = ready_state(object);
    let interval_text = spec["refreshInterval"].as_str().unwrap_or("1h").to_string();
    let policy = spec["refreshPolicy"].as_str().unwrap_or("Periodic");
    let interval = (policy == "Periodic")
        .then(|| duration_seconds(&interval_text))
        .flatten()
        .filter(|seconds| *seconds > 0);
    let refreshed = object["status"]["refreshTime"].as_str().and_then(time);
    let next = refreshed
        .zip(interval)
        .map(|(at, seconds)| at + chrono::Duration::seconds(seconds));
    // The operator spreads refreshes out, so allow a full extra interval before calling it late.
    let late = next.zip(interval).is_some_and(|(next, seconds)| {
        now > next + chrono::Duration::seconds(seconds.min(3600) + 120)
    });
    let from_generator = spec["dataFrom"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|entry| entry["sourceRef"]["generatorRef"].is_object());
    let store_name = string(&spec["secretStoreRef"]["name"]);
    SyncedSecret {
        namespace: string(&object["metadata"]["namespace"]),
        state: match ready {
            "ready" if late => "late",
            "ready" => "synced",
            "failed" => "failed",
            _ => "pending",
        },
        reason,
        message,
        target: spec["target"]["name"]
            .as_str()
            .filter(|target| !target.is_empty())
            .unwrap_or(&name)
            .to_string(),
        creation_policy: spec["target"]["creationPolicy"]
            .as_str()
            .unwrap_or("Owner")
            .to_string(),
        store_kind: if store_name.is_empty() {
            String::new()
        } else {
            spec["secretStoreRef"]["kind"]
                .as_str()
                .unwrap_or("SecretStore")
                .to_string()
        },
        provider: if store_name.is_empty() && from_generator {
            "generator".into()
        } else {
            String::new()
        },
        store_name,
        refresh_interval: match policy {
            "CreatedOnce" => "once".into(),
            "OnChange" => "when changed".into(),
            _ if interval.is_none() => "once".into(),
            _ => interval_text,
        },
        refreshed_at: refreshed.map(|time| time.to_rfc3339()),
        next_refresh_at: next.map(|time| time.to_rfc3339()),
        keys: key_rows(spec),
        name,
        ..Default::default()
    }
}

type SecretKey = (String, String);

#[derive(Default)]
struct PodUse {
    environment: bool,
    volume: bool,
    /// Only read when a container starts, unlike a normal volume, which updates in place.
    fixed_since: Option<DateTime<Utc>>,
}

/// Which Secrets a Pod uses and how.
fn pod_uses(pod: &Pod) -> HashMap<String, PodUse> {
    let mut uses: HashMap<String, PodUse> = HashMap::new();
    let Some(spec) = &pod.spec else {
        return uses;
    };
    let status = pod.status.as_ref();
    let started = |container: &str| {
        status
            .and_then(|status| status.container_statuses.as_ref())
            .into_iter()
            .flatten()
            .find(|status| status.name == container)
            .and_then(|status| status.state.as_ref()?.running.as_ref()?.started_at.as_ref())
            .and_then(|at| time(&at.0.to_string()))
    };
    let mut volumes: HashMap<&str, Vec<String>> = HashMap::new();
    for volume in spec.volumes.iter().flatten() {
        let mut names: Vec<String> = volume
            .secret
            .iter()
            .filter_map(|secret| secret.secret_name.clone())
            .collect();
        names.extend(
            volume
                .projected
                .iter()
                .filter_map(|projected| projected.sources.as_ref())
                .flatten()
                .filter_map(|source| source.secret.as_ref())
                .map(|secret| secret.name.clone()),
        );
        for name in &names {
            uses.entry(name.clone()).or_default().volume = true;
        }
        volumes.insert(&volume.name, names);
    }
    let mut fixed = |name: &str, container: &str, environment: bool| {
        let entry = uses.entry(name.to_string()).or_default();
        entry.environment |= environment;
        if let Some(at) = started(container) {
            entry.fixed_since = Some(entry.fixed_since.map_or(at, |earlier| earlier.min(at)));
        }
    };
    for container in &spec.containers {
        let from_env = container
            .env
            .iter()
            .flatten()
            .filter_map(|env| env.value_from.as_ref()?.secret_key_ref.as_ref())
            .map(|reference| &reference.name);
        let from_all = container
            .env_from
            .iter()
            .flatten()
            .filter_map(|source| source.secret_ref.as_ref())
            .map(|reference| &reference.name);
        for name in from_env.chain(from_all) {
            fixed(name, &container.name, true);
        }
        for mount in container.volume_mounts.iter().flatten() {
            if mount.sub_path.is_some() || mount.sub_path_expr.is_some() {
                for name in volumes.get(mount.name.as_str()).into_iter().flatten() {
                    fixed(name, &container.name, false);
                }
            }
        }
    }
    uses
}

/// The workload to restart: a Deployment rather than its ReplicaSet.
fn pod_owner(pod: &Pod) -> (String, String) {
    let name = pod.metadata.name.clone().unwrap_or_default();
    let Some(owner) = pod
        .metadata
        .owner_references
        .iter()
        .flatten()
        .find(|owner| owner.controller == Some(true))
    else {
        return ("Pod".into(), name);
    };
    let hash = pod
        .metadata
        .labels
        .as_ref()
        .and_then(|labels| labels.get("pod-template-hash"));
    match hash.and_then(|hash| owner.name.strip_suffix(&format!("-{hash}"))) {
        Some(deployment) if owner.kind == "ReplicaSet" => ("Deployment".into(), deployment.into()),
        _ => (owner.kind.clone(), owner.name.clone()),
    }
}

fn users_by_secret(
    pods: &[Pod],
    changed: &HashMap<SecretKey, DateTime<Utc>>,
) -> HashMap<SecretKey, Vec<UserRow>> {
    let mut grouped: HashMap<SecretKey, BTreeMap<(String, String), UserRow>> = HashMap::new();
    for pod in pods {
        // Finished Pods, and Pods being shut down, are not what a restart would fix.
        let phase = pod.status.as_ref().and_then(|status| status.phase.as_deref());
        if matches!(phase, Some("Succeeded" | "Failed")) || pod.metadata.deletion_timestamp.is_some() {
            continue;
        }
        let namespace = pod.metadata.namespace.clone().unwrap_or_default();
        let owner = pod_owner(pod);
        for (secret, usage) in pod_uses(pod) {
            let key = (namespace.clone(), secret);
            let outdated = usage
                .fixed_since
                .zip(changed.get(&key))
                .is_some_and(|(since, changed)| since < *changed);
            let row = grouped
                .entry(key)
                .or_default()
                .entry(owner.clone())
                .or_insert_with(|| UserRow {
                    kind: owner.0.clone(),
                    name: owner.1.clone(),
                    pod: pod.metadata.name.clone().unwrap_or_default(),
                    pods: 0,
                    uses: Vec::new(),
                    outdated_pods: 0,
                });
            row.pods += 1;
            row.outdated_pods += usize::from(outdated);
            for (used, label) in [(usage.environment, "environment"), (usage.volume, "volume")] {
                if used && !row.uses.contains(&label) {
                    row.uses.push(label);
                }
            }
        }
    }
    grouped
        .into_iter()
        .map(|(key, rows)| (key, rows.into_values().collect()))
        .collect()
}

/// When the operator last wrote the Secret. It only writes when something changed.
fn secret_changed_at(metadata: &kube::api::ObjectMeta) -> Option<DateTime<Utc>> {
    let fields = metadata.managed_fields.as_ref()?;
    let by_operator = |manager: Option<&str>| manager.is_some_and(|name| name.contains("external"));
    let newest = |only_operator: bool| {
        fields
            .iter()
            .filter(|field| !only_operator || by_operator(field.manager.as_deref()))
            .filter_map(|field| time(&field.time.as_ref()?.0.to_string()))
            .max()
    };
    newest(true).or_else(|| newest(false))
}

/// The operator keeps the real cause of a failure out of the object ("could not get secret
/// data from provider") and writes it to its own log. This is the newest one per object.
fn logged_causes(log: &str) -> HashMap<(String, SecretKey), String> {
    let mut causes = HashMap::new();
    for line in log.lines().filter(|line| line.contains("\"error\"")) {
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let (kind, name) = (string(&entry["controllerKind"]), string(&entry["name"]));
        let cause: String = string(&entry["error"]).chars().take(600).collect();
        if !kind.is_empty() && !name.is_empty() && !cause.is_empty() {
            causes.insert((kind, (string(&entry["namespace"]), name)), cause);
        }
    }
    causes
}

/// Puts the logged cause in place of the general message of everything that fails now.
fn explain_failures(objects: &mut HashMap<String, Vec<Value>>, causes: &HashMap<(String, SecretKey), String>) {
    for (kind, items) in objects {
        for object in items {
            let key = (
                kind.clone(),
                (string(&object["metadata"]["namespace"]), string(&object["metadata"]["name"])),
            );
            let Some(cause) = causes.get(&key) else { continue };
            if let Some(conditions) = object["status"]["conditions"].as_array_mut() {
                for condition in conditions {
                    if condition["type"] == "Ready" && condition["status"] != "True" {
                        condition["message"] = Value::String(cause.clone());
                    }
                }
            }
        }
    }
}

/// Reading the operator's log is optional: without access, the general message stays.
async fn operator_log(client: Client, operator: &Operator) -> String {
    let pods = Api::<Pod>::namespaced(client, &operator.namespace);
    let read = async {
        let list = pods
            .list(&ListParams::default().labels("app.kubernetes.io/name=external-secrets"))
            .await
            .map(|list| list.items)
            .unwrap_or_default();
        let params = LogParams {
            tail_lines: Some(500),
            ..Default::default()
        };
        // Only the leader reconciles, and nothing says which Pod that is.
        let logs = list.iter().take(3).filter_map(|pod| pod.metadata.name.as_deref());
        futures_util::future::join_all(logs.map(|name| pods.logs(name, &params)))
            .await
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n")
    };
    tokio::time::timeout(std::time::Duration::from_secs(5), read)
        .await
        .unwrap_or_default()
}

fn assemble(
    objects: &HashMap<String, Vec<Value>>,
    pods: &[Pod],
    changed: &HashMap<SecretKey, DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Overview {
    let of = |kind: &str| objects.get(kind).map(Vec::as_slice).unwrap_or_default();
    let mut secrets: Vec<SyncedSecret> = of("ExternalSecret")
        .iter()
        .map(|object| synced_secret(object, now))
        .collect();
    let mut stores = Vec::new();
    for kind in ["SecretStore", "ClusterSecretStore"] {
        for object in of(kind) {
            let (state, reason, message) = ready_state(object);
            stores.push(StoreRow {
                kind: kind.into(),
                name: string(&object["metadata"]["name"]),
                namespace: string(&object["metadata"]["namespace"]),
                state,
                reason,
                message,
                provider: provider_of(object),
                used_by: 0,
            });
        }
    }
    let users = users_by_secret(pods, changed);
    for secret in &mut secrets {
        if let Some(store) = stores.iter_mut().find(|store| {
            store.kind == secret.store_kind
                && store.name == secret.store_name
                && (store.namespace.is_empty() || store.namespace == secret.namespace)
        }) {
            store.used_by += 1;
            secret.store_state = store.state;
            secret.store_message = store.message.clone();
            secret.provider = store.provider.clone();
        }
        let key = (secret.namespace.clone(), secret.target.clone());
        secret.changed_at = changed.get(&key).map(|time| time.to_rfc3339());
        secret.users = users.get(&key).cloned().unwrap_or_default();
    }
    let mut others = Vec::new();
    for kind in ["ClusterExternalSecret", "PushSecret", "ClusterPushSecret"] {
        for object in of(kind) {
            let (state, reason, message) = ready_state(object);
            others.push(OtherRow {
                kind: kind.into(),
                name: string(&object["metadata"]["name"]),
                namespace: string(&object["metadata"]["namespace"]),
                state,
                message: if message.is_empty() { reason } else { message },
            });
        }
    }
    secrets.sort_by(|left, right| {
        (&left.namespace, &left.name).cmp(&(&right.namespace, &right.name))
    });
    Overview {
        secrets,
        stores,
        others,
        ..Default::default()
    }
}

async fn operator(client: Client) -> Option<Operator> {
    let deployments = Api::<Deployment>::all(client)
        .list(&ListParams::default().labels("app.kubernetes.io/name=external-secrets"))
        .await
        .ok()?;
    let deployment = deployments.items.into_iter().next()?;
    let status = deployment.status.unwrap_or_default();
    let spec = deployment.spec.unwrap_or_default();
    let image = spec
        .template
        .spec
        .and_then(|pod| pod.containers.into_iter().next())
        .and_then(|container| container.image)
        .unwrap_or_default();
    let version = image
        .split('@')
        .next()
        .and_then(|image| image.rsplit('/').next())
        .and_then(|image| image.split_once(':'))
        .map(|(_, tag)| tag.to_string())
        .unwrap_or_default();
    Some(Operator {
        name: deployment.metadata.name.unwrap_or_default(),
        namespace: deployment.metadata.namespace.unwrap_or_default(),
        ready: status.ready_replicas.unwrap_or(0),
        desired: spec.replicas.unwrap_or(1),
        version,
    })
}

#[tauri::command]
pub(super) async fn external_secrets_overview(
    request: OverviewRequest,
) -> Result<Overview, String> {
    bounded_cluster_read(
        "Reading External Secrets",
        cluster_read_timeout(&request.kubeconfig_path, &request.context, 45),
        overview(request),
    )
    .await
}

async fn overview(request: OverviewRequest) -> Result<Overview, String> {
    let client = client_for(request.kubeconfig_path, request.context).await?;
    let namespace = request
        .namespace
        .filter(|namespace| !namespace.is_empty() && namespace != "all namespaces");
    let lists = futures_util::future::join_all(request.resources.into_iter().map(|resource| {
        let client = client.clone();
        let namespace = namespace.clone();
        async move {
            let api_resource = api_resource(
                resource.group,
                resource.version,
                resource.kind.clone(),
                resource.plural,
            );
            let api: Api<DynamicObject> = match &namespace {
                Some(namespace) if resource.namespaced => {
                    Api::namespaced_with(client, namespace, &api_resource)
                }
                _ => Api::all_with(client, &api_resource),
            };
            (resource.kind, api.list(&ListParams::default()).await)
        }
    }));
    let pods = async {
        match &namespace {
            Some(namespace) => Api::<Pod>::namespaced(client.clone(), namespace),
            None => Api::<Pod>::all(client.clone()),
        }
        .list(&ListParams::default().match_any())
        .await
    };
    let secrets = async {
        match &namespace {
            Some(namespace) => Api::<Secret>::namespaced(client.clone(), namespace),
            None => Api::<Secret>::all(client.clone()),
        }
        // The API server's cache is enough here and far cheaper on large clusters.
        .list_metadata(&ListParams::default().match_any())
        .await
    };
    let (lists, pods, secrets, operator) =
        tokio::join!(lists, pods, secrets, operator(client.clone()));

    let mut objects: HashMap<String, Vec<Value>> = HashMap::new();
    let mut notes = Vec::new();
    for (kind, result) in lists {
        match result {
            Ok(list) => {
                let values = list
                    .items
                    .into_iter()
                    .filter_map(|object| serde_json::to_value(object).ok())
                    .collect();
                objects.insert(kind, values);
            }
            Err(error) if kind == "ExternalSecret" => return Err(error.to_string()),
            Err(_) => notes.push(format!("{kind} objects could not be read")),
        }
    }
    let failing = objects
        .values()
        .any(|items: &Vec<Value>| items.iter().any(|object| ready_state(object).0 == "failed"));
    if let (true, Some(operator)) = (failing, &operator) {
        let log = operator_log(client.clone(), operator).await;
        explain_failures(&mut objects, &logged_causes(&log));
    }
    let pods = pods.map(|list| list.items).unwrap_or_else(|_| {
        notes.push("Pods could not be read, so users of each Secret are not shown".into());
        Vec::new()
    });
    let changed = match secrets {
        Ok(list) => list
            .items
            .into_iter()
            .filter_map(|secret| {
                let at = secret_changed_at(&secret.metadata)?;
                Some(((secret.metadata.namespace?, secret.metadata.name?), at))
            })
            .collect(),
        Err(_) => {
            notes.push(
                "Secrets could not be listed, so Pods with old values are not detected".into(),
            );
            HashMap::new()
        }
    };
    Ok(Overview {
        operator,
        notes,
        ..assemble(&objects, &pods, &changed, Utc::now())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn now() -> DateTime<Utc> {
        time("2026-12-01T12:00:00Z").unwrap()
    }

    #[test]
    fn the_logged_cause_replaces_the_general_message_only_where_it_fails_now() {
        let line = |name: &str, error: &str| json!({ "level": "error", "controllerKind": "ExternalSecret", "namespace": "shop", "name": name, "error": error }).to_string();
        let log = [line("db", "older"), "not json \"error\"".into(), line("db", "key db/main not found"), line("ok", "from before it recovered")].join("\n");
        let mut objects = HashMap::from([(
            "ExternalSecret".to_string(),
            vec![external("db", Some("False"), ""), external("ok", Some("True"), "")],
        )]);
        explain_failures(&mut objects, &logged_causes(&log));
        let items = &objects["ExternalSecret"];
        assert_eq!(ready_state(&items[0]).2, "key db/main not found");
        assert_eq!(ready_state(&items[1]).2, "could not get secret data");
    }

    fn external(name: &str, ready: Option<&str>, refreshed: &str) -> Value {
        json!({
            "metadata": { "name": name, "namespace": "shop" },
            "spec": {
                "refreshInterval": "1h0m0s",
                "secretStoreRef": { "name": "vault", "kind": "ClusterSecretStore" },
                "target": { "name": format!("{name}-credentials") },
                "data": [{ "secretKey": "password", "remoteRef": { "key": "db/main", "property": "password" } }],
            },
            "status": {
                "refreshTime": refreshed,
                "conditions": ready.map(|status| json!([{ "type": "Ready", "status": status, "reason": "SecretSyncedError", "message": "could not get secret data" }])),
            },
        })
    }

    fn pod(name: &str, started: &str, env: bool, sub_path: bool) -> Pod {
        serde_json::from_value(json!({
            "metadata": {
                "name": name, "namespace": "shop",
                "labels": { "pod-template-hash": "7d9f" },
                "ownerReferences": [{ "apiVersion": "apps/v1", "kind": "ReplicaSet", "name": "api-7d9f", "uid": "1", "controller": true }],
            },
            "spec": {
                "volumes": [{ "name": "v", "secret": { "secretName": "db-credentials" } }],
                "containers": [{
                    "name": "api",
                    "envFrom": if env { json!([{ "secretRef": { "name": "db-credentials" } }]) } else { json!([]) },
                    "volumeMounts": [{ "name": "v", "mountPath": "/etc/db", "subPath": sub_path.then_some("password") }],
                }],
            },
            "status": { "phase": "Running", "containerStatuses": [{ "name": "api", "image": "", "imageID": "", "ready": true, "restartCount": 0, "state": { "running": { "startedAt": started } } }] },
        }))
        .unwrap()
    }

    #[test]
    fn go_durations_are_read_in_every_form_kubernetes_writes() {
        for (text, seconds) in [("1h0m0s", 3600), ("15s", 15), ("1.5h", 5400), ("0", 0), ("0s", 0)] {
            assert_eq!(duration_seconds(text), Some(seconds), "{text}");
        }
        assert_eq!(duration_seconds("soon"), None);
        assert_eq!(duration_seconds(""), None);
    }

    #[test]
    fn a_secret_that_stopped_refreshing_is_late_even_if_it_says_ready() {
        let state = |ready, at| synced_secret(&external("db", ready, at), now()).state;
        assert_eq!(state(Some("True"), "2026-12-01T11:30:00Z"), "synced");
        assert_eq!(state(Some("True"), "2026-12-01T10:30:00Z"), "synced");
        assert_eq!(state(Some("True"), "2026-12-01T09:00:00Z"), "late");
        assert_eq!(state(Some("False"), "2026-12-01T11:30:00Z"), "failed");
        assert_eq!(state(None, "2026-12-01T11:30:00Z"), "pending");
        let mut once = external("db", Some("True"), "2026-01-01T00:00:00Z");
        once["spec"]["refreshInterval"] = json!("0");
        let once = synced_secret(&once, now());
        assert_eq!((once.state, once.refresh_interval.as_str()), ("synced", "once"));
    }

    #[test]
    fn each_secret_is_joined_with_its_store_and_the_workloads_using_it() {
        let objects = HashMap::from([
            (
                "ExternalSecret".to_string(),
                vec![external("db", Some("False"), "2026-12-01T11:30:00Z")],
            ),
            (
                "ClusterSecretStore".to_string(),
                vec![json!({
                    "metadata": { "name": "vault" },
                    "spec": { "provider": { "vault": { "server": "https://vault" } } },
                    "status": { "conditions": [{ "type": "Ready", "status": "False", "reason": "InvalidProviderConfig", "message": "permission denied" }] },
                })],
            ),
        ]);
        let changed = HashMap::from([(
            ("shop".to_string(), "db-credentials".to_string()),
            time("2026-12-01T10:00:00Z").unwrap(),
        )]);
        let pods = [
            pod("api-1", "2026-12-01T09:00:00Z", true, false),
            pod("api-2", "2026-12-01T11:00:00Z", true, false),
        ];
        let overview = assemble(&objects, &pods, &changed, now());
        let secret = &overview.secrets[0];
        assert_eq!((secret.provider.as_str(), secret.store_state), ("vault", "failed"));
        assert_eq!(secret.store_message, "permission denied");
        assert_eq!(overview.stores[0].used_by, 1);
        let user = &secret.users[0];
        assert_eq!((user.kind.as_str(), user.name.as_str()), ("Deployment", "api"));
        assert_eq!((user.pods, user.outdated_pods), (2, 1));
        assert_eq!(user.uses, ["environment", "volume"]);
    }

    #[test]
    fn a_plain_volume_updates_in_place_but_a_sub_path_does_not() {
        let changed = HashMap::from([(
            ("shop".to_string(), "db-credentials".to_string()),
            time("2026-12-01T10:00:00Z").unwrap(),
        )]);
        let outdated = |sub_path| {
            let pods = [pod("api-1", "2026-12-01T09:00:00Z", false, sub_path)];
            users_by_secret(&pods, &changed).into_values().next().unwrap()[0].outdated_pods
        };
        assert_eq!(outdated(false), 0);
        assert_eq!(outdated(true), 1);
    }

    #[test]
    fn bulk_and_generated_sources_are_described() {
        let rows = key_rows(&json!({ "dataFrom": [
            { "extract": { "key": "app/config" } },
            { "find": { "name": { "regexp": "^db-" } } },
            { "sourceRef": { "generatorRef": { "kind": "Password", "name": "strong" } } },
        ]}));
        let sources: Vec<_> = rows.iter().map(|row| row.remote_key.as_str()).collect();
        assert_eq!(sources, ["app/config", "names matching ^db-", "generated by Password strong"]);
    }
}
