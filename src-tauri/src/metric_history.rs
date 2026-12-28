//! CPU and memory over time from a Prometheus-compatible server in the cluster (Prometheus,
//! Thanos, VictoriaMetrics, Mimir). It is found by its Service and queried through the
//! Kubernetes API, so nothing has to be exposed or configured.

use super::*;
use k8s_openapi::api::core::v1::Service;

static SOURCES: OnceLock<Mutex<HashMap<String, Source>>> = OnceLock::new();
const POINTS: i64 = 120;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HistoryRequest {
    kubeconfig_path: Option<String>,
    context: Option<String>,
    namespace: String,
    pods: Vec<String>,
    minutes: i64,
    /// "namespace/service:port" chosen by the person, or empty to find one.
    #[serde(default)]
    source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(super) struct Source {
    namespace: String,
    service: String,
    port: String,
    /// Where the Prometheus API starts, such as "/select/0/prometheus".
    prefix: String,
}

#[derive(Debug, Serialize)]
pub(super) struct Series {
    name: String,
    /// Seconds since 1970, and the value.
    points: Vec<(f64, f64)>,
}

#[derive(Debug, Serialize)]
pub(super) struct History {
    source: String,
    /// Cores.
    cpu: Vec<Series>,
    /// Bytes.
    memory: Vec<Series>,
}

/// How likely a Service is the one to ask; higher is better, 0 is not one.
fn rank(service: &Service) -> (u8, &'static str) {
    let name = service.metadata.name.as_deref().unwrap_or_default();
    let label = |key: &str| {
        service
            .metadata
            .labels
            .as_ref()
            .and_then(|labels| labels.get(key))
            .map(String::as_str)
            .unwrap_or_default()
    };
    let app = label("app.kubernetes.io/name");
    let component = label("app.kubernetes.io/component");
    // Helpers that carry the Prometheus name but do not answer queries.
    let helper = [
        "alertmanager", "operator", "node-exporter", "kube-state", "pushgateway", "adapter",
        "blackbox", "grafana", "sidecar", "discovery", "storegateway", "compactor", "ruler",
        "kubelet", "coredns", "kube-proxy", "kube-etcd", "kube-scheduler", "kube-controller",
    ];
    if helper
        .iter()
        .any(|helper| name.contains(helper) || app.contains(helper))
    {
        return (0, "");
    }
    if (name.contains("thanos") || app == "thanos")
        && (name.contains("query") || component.contains("query"))
        && !name.contains("frontend")
    {
        (6, "")
    } else if name.contains("vmselect") || app == "vmselect" {
        (5, "/select/0/prometheus")
    } else if name.contains("vmsingle") || name.contains("victoria-metrics-single") || app == "vmsingle" {
        (5, "")
    } else if app == "prometheus"
        || matches!(name, "prometheus" | "prometheus-server" | "prometheus-k8s")
        || name.ends_with("-prometheus")
        || name.ends_with("-prometheus-server")
    {
        (4, "")
    } else if name == "prometheus-operated" {
        (3, "")
    } else {
        (0, "")
    }
}

fn candidates(services: Vec<Service>) -> Vec<Source> {
    let mut ranked: Vec<(u8, Source)> = services
        .iter()
        .filter_map(|service| {
            let (rank, prefix) = rank(service);
            let ports = service.spec.as_ref()?.ports.as_ref()?;
            let port = ports
                .iter()
                .find(|port| {
                    matches!(port.name.as_deref(), Some("http" | "web" | "http-web" | "http-query" | "api"))
                })
                .or_else(|| ports.first())?;
            (rank > 0).then(|| {
                (
                    rank,
                    Source {
                        namespace: service.metadata.namespace.clone().unwrap_or_default(),
                        service: service.metadata.name.clone().unwrap_or_default(),
                        port: port.port.to_string(),
                        prefix: prefix.to_string(),
                    },
                )
            })
        })
        .collect();
    ranked.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| (&left.1.namespace, &left.1.service).cmp(&(&right.1.namespace, &right.1.service)))
    });
    ranked.into_iter().map(|(_, source)| source).collect()
}

fn dns_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 63
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// "monitoring/prometheus:9090", with an optional path after the port.
fn parse_source(value: &str) -> Result<Source, String> {
    let wrong = || "Enter it as namespace/service:port, such as monitoring/prometheus:9090".to_string();
    let (namespace, rest) = value.trim().split_once('/').ok_or_else(wrong)?;
    let (service, rest) = rest.split_once(':').ok_or_else(wrong)?;
    let (port, prefix) = match rest.find('/') {
        Some(at) => rest.split_at(at),
        None => (rest, ""),
    };
    let path_ok = prefix
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.'))
        && !prefix.contains("..");
    if !dns_name(namespace) || !dns_name(service) || port.parse::<u16>().is_err() || !path_ok {
        return Err(wrong());
    }
    Ok(Source {
        namespace: namespace.into(),
        service: service.into(),
        port: port.into(),
        prefix: prefix.trim_end_matches('/').into(),
    })
}

async fn query(
    client: &Client,
    source: &Source,
    expression: &str,
    start: i64,
    end: i64,
) -> Result<Vec<Series>, String> {
    let step = ((end - start) / POINTS).max(15);
    let parameters = reqwest::Url::parse_with_params(
        "http://unused/",
        [
            ("query", expression),
            ("start", &start.to_string()),
            ("end", &end.to_string()),
            ("step", &step.to_string()),
        ],
    )
    .map_err(|error| error.to_string())?;
    let uri = format!(
        "/api/v1/namespaces/{}/services/{}:{}/proxy{}/api/v1/query_range?{}",
        source.namespace,
        source.service,
        source.port,
        source.prefix,
        parameters.query().unwrap_or_default()
    );
    let request = http::Request::get(uri)
        .body(Vec::new())
        .map_err(|error| error.to_string())?;
    let value: Value = tokio::time::timeout(
        std::time::Duration::from_secs(12),
        client.request(request),
    )
    .await
    .map_err(|_| "it did not answer in time".to_string())?
    .map_err(|error| match error {
        kube::Error::Api(status) => status.message.clone(),
        other => other.to_string(),
    })?;
    series_from(&value)
}

fn series_from(value: &Value) -> Result<Vec<Series>, String> {
    if value["status"] != "success" {
        return Err("it is not a Prometheus server".into());
    }
    let mut series: Vec<Series> = value["data"]["result"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| Series {
            name: entry["metric"]["pod"].as_str().unwrap_or_default().to_string(),
            points: entry["values"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|point| {
                    let value: f64 = point[1].as_str()?.parse().ok()?;
                    value.is_finite().then_some((point[0].as_f64()?, value))
                })
                .collect(),
        })
        .collect();
    series.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(series)
}

/// Matches exactly these Pods. Names are checked, so they cannot change the query.
fn selector(namespace: &str, pods: &[String]) -> Result<String, String> {
    let safe = |value: &str| {
        !value.is_empty()
            && value.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'.')
            })
    };
    if pods.is_empty() || !safe(namespace) || !pods.iter().all(|pod| safe(pod)) {
        return Err("There are no Pods to measure".into());
    }
    let names = pods
        .iter()
        .map(|pod| pod.replace('.', "\\\\."))
        .collect::<Vec<_>>()
        .join("|");
    Ok(format!(
        r#"{{namespace="{namespace}",pod=~"{names}",container!="",container!="POD"}}"#
    ))
}

#[tauri::command]
pub(super) async fn read_metric_history(request: HistoryRequest) -> Result<History, String> {
    let key = client_cache_key(
        request.kubeconfig_path.as_deref(),
        request.context.as_deref(),
    );
    let selector = selector(&request.namespace, &request.pods)?;
    let client = client_for(request.kubeconfig_path, request.context).await?;
    let sources = SOURCES.get_or_init(Default::default);
    let remembered = || sources.lock().ok().and_then(|map| map.get(&key).cloned());
    let choices = if !request.source.trim().is_empty() {
        vec![parse_source(&request.source)?]
    } else if let Some(source) = remembered() {
        vec![source]
    } else {
        let services = Api::<Service>::all(client.clone())
            .list(&ListParams::default())
            .await
            .map_err(|error| format!("Could not look for Prometheus: {error}"))?;
        candidates(services.items)
    };
    if choices.is_empty() {
        return Err("no-source".into());
    }
    let end = Utc::now().timestamp();
    let start = end - request.minutes.clamp(5, 60 * 24 * 30) * 60;
    let window = if request.minutes > 60 * 24 { "30m" } else { "5m" };
    let cpu =
        format!("sum by (pod) (rate(container_cpu_usage_seconds_total{selector}[{window}]))");
    let memory = format!("sum by (pod) (container_memory_working_set_bytes{selector})");
    let mut failure = String::new();
    for source in choices.iter().take(4) {
        let place = format!("{}/{}:{}{}", source.namespace, source.service, source.port, source.prefix);
        let (cpu, memory) = tokio::join!(
            query(&client, source, &cpu, start, end),
            query(&client, source, &memory, start, end),
        );
        match (cpu, memory) {
            (Ok(cpu), Ok(memory)) => {
                if let Ok(mut map) = sources.lock() {
                    map.insert(key, source.clone());
                }
                return Ok(History {
                    source: place,
                    cpu,
                    memory,
                });
            }
            (Err(error), _) | (_, Err(error)) => {
                failure = format!("{place} could not be used: {error}");
            }
        }
    }
    // Look again next time; the server may have moved.
    if let Ok(mut map) = sources.lock() {
        map.remove(&key);
    }
    Err(failure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn service(namespace: &str, name: &str, labels: Value, ports: Value) -> Service {
        serde_json::from_value(json!({
            "metadata": { "name": name, "namespace": namespace, "labels": labels },
            "spec": { "ports": ports },
        }))
        .unwrap()
    }

    #[test]
    fn the_query_server_is_chosen_over_its_helpers() {
        let web = json!([{ "name": "reloader", "port": 8080 }, { "name": "http-web", "port": 9090 }]);
        let found = candidates(vec![
            service("mon", "prometheus-operated", json!({}), json!([{ "name": "http-web", "port": 9090 }])),
            service("mon", "kps-kube-prometheus-stack-prometheus", json!({}), web),
            service("mon", "kps-kube-prometheus-stack-operator", json!({}), json!([{ "port": 443 }])),
            service("mon", "prometheus-node-exporter", json!({ "app.kubernetes.io/name": "prometheus-node-exporter" }), json!([{ "port": 9100 }])),
            service("shop", "api", json!({}), json!([{ "port": 80 }])),
        ]);
        let names: Vec<_> = found.iter().map(|source| source.service.as_str()).collect();
        assert_eq!(names, ["kps-kube-prometheus-stack-prometheus", "prometheus-operated"]);
        assert_eq!(found[0].port, "9090");
        let victoria = candidates(vec![service("vm", "vmselect-main", json!({}), json!([{ "name": "http", "port": 8481 }]))]);
        assert_eq!(victoria[0].prefix, "/select/0/prometheus");
    }

    #[test]
    fn typed_sources_cannot_reach_other_api_paths() {
        assert_eq!(parse_source("mon/prom:9090").unwrap().port, "9090");
        assert_eq!(parse_source("vm/select:8481/select/0/prometheus/").unwrap().prefix, "/select/0/prometheus");
        for bad in ["prom:9090", "mon/prom", "mon/prom:x", "a/b:80/../../secrets", "a?x/b:80", "../b:80"] {
            assert!(parse_source(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn pod_names_cannot_change_the_query() {
        let query = selector("shop", &["api-1".into(), "web.2".into()]).unwrap();
        assert!(query.contains(r#"pod=~"api-1|web\\.2""#));
        assert!(selector("shop", &["x\"} or up{a=\"".into()]).is_err());
        assert!(selector("shop", &[]).is_err());
    }

    #[test]
    fn answers_become_series_and_gaps_are_dropped() {
        let series = series_from(&json!({ "status": "success", "data": { "result": [
            { "metric": { "pod": "b" }, "values": [[1, "0.5"], [2, "NaN"]] },
            { "metric": { "pod": "a" }, "values": [[1, "1"]] },
        ]}}))
        .unwrap();
        assert_eq!(series[0].name, "a");
        assert_eq!(series[1].points, [(1.0, 0.5)]);
        assert!(series_from(&json!("<html>")).is_err());
    }
}
