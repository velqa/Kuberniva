//! Everyday operations on one object: restart, scale, pause, run a CronJob now, cordon a
//! Node, force-delete a stuck Pod, sync an ExternalSecret, and create objects from YAML.

use super::*;
use kube::discovery;
use serde_json::json;

const FIELD_MANAGER: &str = "kuberniva";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ActionRequest {
    kubeconfig_path: Option<String>,
    context: Option<String>,
    group: String,
    version: String,
    kind: String,
    plural: String,
    namespace: Option<String>,
    name: String,
    uid: Option<String>,
    action: String,
    replicas: Option<i32>,
}

/// What an action changes, or why it does not apply to this kind.
fn patch_for(kind: &str, action: &str, now: &str) -> Result<Value, String> {
    let unsupported = || Err(format!("{action} is not available for {kind}"));
    match (action, kind) {
        ("restart", "Deployment" | "StatefulSet" | "DaemonSet") => {
            Ok(json!({ "spec": { "template": { "metadata": { "annotations": {
                "kubectl.kubernetes.io/restartedAt": now,
            }}}}}))
        }
        ("suspend" | "resume", "CronJob" | "Job") => {
            Ok(json!({ "spec": { "suspend": action == "suspend" } }))
        }
        ("cordon" | "uncordon", "Node") => {
            Ok(json!({ "spec": { "unschedulable": action == "cordon" } }))
        }
        ("sync", "ExternalSecret" | "PushSecret" | "ClusterExternalSecret") => {
            Ok(json!({ "metadata": { "annotations": { "force-sync": now } } }))
        }
        _ => unsupported(),
    }
}

/// The Job a CronJob would have made, marked as started by hand like `kubectl create job --from`.
fn job_from(cron_job: &Value, suffix: &str) -> Result<Value, String> {
    let name = cron_job["metadata"]["name"].as_str().unwrap_or_default();
    let template = &cron_job["spec"]["jobTemplate"];
    if !template["spec"].is_object() {
        return Err("This CronJob has no job template".into());
    }
    // Job names end up in Pod labels, which allow 63 characters.
    let room = 63 - suffix.len() - "-manual-".len();
    let base: String = name.chars().take(room).collect();
    let mut annotations = template["metadata"]["annotations"].clone();
    if !annotations.is_object() {
        annotations = json!({});
    }
    annotations["cronjob.kubernetes.io/instantiate"] = json!("manual");
    Ok(json!({
        "apiVersion": "batch/v1",
        "kind": "Job",
        "metadata": {
            "name": format!("{}-manual-{suffix}", base.trim_end_matches(['-', '.'])),
            "namespace": cron_job["metadata"]["namespace"],
            "labels": template["metadata"]["labels"],
            "annotations": annotations,
            "ownerReferences": [{
                "apiVersion": "batch/v1", "kind": "CronJob", "name": name,
                "uid": cron_job["metadata"]["uid"], "controller": true,
            }],
        },
        "spec": template["spec"],
    }))
}

/// Runs the action and returns the name of anything it created.
#[tauri::command]
pub(super) async fn workload_action(request: ActionRequest) -> Result<Option<String>, String> {
    bounded_cluster_read(
        "The request",
        cluster_read_timeout(&request.kubeconfig_path, &request.context, 35),
        run_action(request),
    )
    .await
}

async fn run_action(request: ActionRequest) -> Result<Option<String>, String> {
    let client = client_for(request.kubeconfig_path, request.context).await?;
    let resource = api_resource(
        request.group,
        request.version,
        request.kind.clone(),
        request.plural,
    );
    let api: Api<DynamicObject> = match &request.namespace {
        Some(namespace) => Api::namespaced_with(client.clone(), namespace, &resource),
        None => Api::all_with(client.clone(), &resource),
    };
    let params = PatchParams {
        field_manager: Some(FIELD_MANAGER.into()),
        ..Default::default()
    };
    let explain = |error: kube::Error| error.to_string();
    match request.action.as_str() {
        "scale" => {
            let replicas = request
                .replicas
                .filter(|replicas| (0..=100_000).contains(replicas))
                .ok_or("Enter how many replicas to run")?;
            let patch = json!({ "spec": { "replicas": replicas } });
            api.patch_scale(&request.name, &params, &Patch::Merge(&patch))
                .await
                .map_err(explain)?;
        }
        "force-delete" if request.kind == "Pod" => {
            let mut delete = DeleteParams::default().grace_period(0);
            if request.uid.is_some() {
                // Never the replacement that may already have taken the name.
                delete = delete.preconditions(Preconditions {
                    uid: request.uid,
                    resource_version: None,
                });
            }
            api.delete(&request.name, &delete).await.map_err(explain)?;
        }
        "run-now" if request.kind == "CronJob" => {
            let cron_job = api.get(&request.name).await.map_err(explain)?;
            let cron_job = serde_json::to_value(cron_job).map_err(|error| error.to_string())?;
            let suffix = Utc::now().format("%m%d%H%M%S").to_string();
            let job: DynamicObject = serde_json::from_value(job_from(&cron_job, &suffix)?)
                .map_err(|error| error.to_string())?;
            let jobs = api_resource("batch".into(), "v1".into(), "Job".into(), "jobs".into());
            let namespace = request.namespace.unwrap_or_default();
            let created = Api::<DynamicObject>::namespaced_with(client, &namespace, &jobs)
                .create(&PostParams::default(), &job)
                .await
                .map_err(explain)?;
            return Ok(created.metadata.name);
        }
        action => {
            let patch = patch_for(&request.kind, action, &Utc::now().to_rfc3339())?;
            api.patch(&request.name, &params, &Patch::Merge(&patch))
                .await
                .map_err(explain)?;
        }
    }
    Ok(None)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ApplyRequest {
    kubeconfig_path: Option<String>,
    context: Option<String>,
    /// Used for namespaced objects that do not name one.
    namespace: String,
    yaml: String,
    /// Asks the API server to validate everything and change nothing.
    dry_run: bool,
    /// Also changes fields that another tool, such as kubectl or Helm, set before.
    #[serde(default)]
    force: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ApplyResult {
    kind: String,
    group: String,
    name: String,
    namespace: Option<String>,
    exists: bool,
    /// Another tool set these fields, so the cluster asks before changing them.
    conflict: bool,
    error: Option<String>,
}

fn parse_documents(yaml: &str) -> Result<Vec<DynamicObject>, String> {
    let mut objects = Vec::new();
    for (index, document) in serde_yaml::Deserializer::from_str(yaml).enumerate() {
        let place = index + 1;
        let value = Value::deserialize(document)
            .map_err(|error| format!("Document {place} is not valid YAML: {error}"))?;
        if value.is_null() {
            continue;
        }
        let items = match value["items"].as_array() {
            Some(items) if value["kind"] == "List" => items.clone(),
            _ => vec![value],
        };
        for item in items {
            for field in ["apiVersion", "kind"] {
                if item[field].as_str().unwrap_or_default().is_empty() {
                    return Err(format!("Document {place} has no {field}"));
                }
            }
            if item["metadata"]["name"].as_str().unwrap_or_default().is_empty() {
                return Err(format!("Document {place} has no metadata.name"));
            }
            objects.push(
                serde_json::from_value(item)
                    .map_err(|error| format!("Document {place} is not an object: {error}"))?,
            );
        }
    }
    if objects.is_empty() {
        return Err("There is nothing to create yet".into());
    }
    Ok(objects)
}

#[tauri::command]
pub(super) async fn apply_manifests(request: ApplyRequest) -> Result<Vec<ApplyResult>, String> {
    let objects = parse_documents(&request.yaml)?;
    bounded_cluster_read(
        "The request",
        cluster_read_timeout(&request.kubeconfig_path, &request.context, 90),
        async {
            let client = client_for(request.kubeconfig_path.clone(), request.context.clone()).await?;
            let mut results = Vec::new();
            // In order: a Namespace or CRD often comes before the objects that need it.
            for object in objects {
                results.push(
                    apply_one(client.clone(), object, &request).await,
                );
            }
            Ok(results)
        },
    )
    .await
}

async fn apply_one(
    client: Client,
    object: DynamicObject,
    request: &ApplyRequest,
) -> ApplyResult {
    let types = object.types.clone().unwrap_or_default();
    let (group, version) = types
        .api_version
        .split_once('/')
        .unwrap_or(("", &types.api_version));
    let mut result = ApplyResult {
        kind: types.kind.clone(),
        group: group.to_string(),
        name: object.metadata.name.clone().unwrap_or_default(),
        namespace: None,
        exists: false,
        conflict: false,
        error: None,
    };
    let kind = kube::core::GroupVersionKind::gvk(group, version, &types.kind);
    let outcome = async {
        let (resource, capabilities) = discovery::pinned_kind(&client, &kind)
            .await
            .map_err(|_| format!("This cluster has no {} in {}", types.kind, types.api_version))?;
        let api: Api<DynamicObject> = if capabilities.scope == Scope::Namespaced {
            let namespace = object
                .metadata
                .namespace
                .clone()
                .unwrap_or_else(|| request.namespace.clone());
            result.namespace = Some(namespace.clone());
            Api::namespaced_with(client.clone(), &namespace, &resource)
        } else {
            Api::all_with(client.clone(), &resource)
        };
        result.exists = matches!(api.get_opt(&result.name).await, Ok(Some(_)));
        let params = PatchParams {
            field_manager: Some(FIELD_MANAGER.into()),
            dry_run: request.dry_run,
            force: request.force,
            ..Default::default()
        };
        api.patch(&result.name, &params, &Patch::Apply(&object))
            .await
            .map(|_| ())
            .map_err(|error| match error {
                kube::Error::Api(status) => {
                    result.conflict = status.code == 409;
                    status.message.clone()
                }
                other => other.to_string(),
            })
    }
    .await;
    result.error = outcome.err();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_only_apply_to_the_kinds_that_support_them() {
        let now = "2026-12-01T00:00:00Z";
        let restart = patch_for("Deployment", "restart", now).unwrap();
        assert_eq!(
            restart["spec"]["template"]["metadata"]["annotations"]["kubectl.kubernetes.io/restartedAt"],
            now
        );
        assert_eq!(patch_for("CronJob", "resume", now).unwrap()["spec"]["suspend"], false);
        assert_eq!(patch_for("Node", "cordon", now).unwrap()["spec"]["unschedulable"], true);
        for (kind, action) in [("Pod", "restart"), ("Deployment", "cordon"), ("Secret", "sync"), ("Pod", "erase")] {
            assert!(patch_for(kind, action, now).is_err(), "{kind} {action}");
        }
    }

    #[test]
    fn manual_job_keeps_the_template_and_a_valid_name() {
        let long = "a".repeat(52);
        let cron_job = json!({
            "metadata": { "name": long, "namespace": "ops", "uid": "u1" },
            "spec": { "jobTemplate": { "metadata": { "labels": { "team": "x" } }, "spec": { "backoffLimit": 2 } } },
        });
        let job = job_from(&cron_job, "1201093000").unwrap();
        assert!(job["metadata"]["name"].as_str().unwrap().len() <= 63);
        assert_eq!(job["spec"]["backoffLimit"], 2);
        assert_eq!(job["metadata"]["labels"]["team"], "x");
        assert_eq!(job["metadata"]["ownerReferences"][0]["uid"], "u1");
        assert_eq!(job["metadata"]["annotations"]["cronjob.kubernetes.io/instantiate"], "manual");
        assert!(serde_json::from_value::<k8s_openapi::api::batch::v1::Job>(job).is_ok());
    }

    #[test]
    fn several_documents_and_lists_are_read_and_mistakes_are_located() {
        let ok = parse_documents("---\napiVersion: v1\nkind: ConfigMap\nmetadata: {name: a}\n---\n---\napiVersion: v1\nkind: List\nitems:\n- {apiVersion: v1, kind: Secret, metadata: {name: b}}\n").unwrap();
        let names: Vec<_> = ok.iter().map(|object| object.metadata.name.as_deref().unwrap()).collect();
        assert_eq!(names, ["a", "b"]);
        let error = parse_documents("apiVersion: v1\nkind: ConfigMap\nmetadata: {name: a}\n---\nkind: X\nmetadata: {name: b}\n").unwrap_err();
        assert_eq!(error, "Document 2 has no apiVersion");
        assert!(parse_documents("# only a comment\n").is_err());
    }
}
