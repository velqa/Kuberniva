//! The namespaces a view covers: all of them, one, or several chosen together.
//! Several are sent as a comma-separated list, which no namespace name can contain.

use super::*;
use kube::api::ObjectList;
use serde::de::DeserializeOwned;

/// Requests per object type that run at once when several namespaces are read.
const PARALLEL_READS: usize = 6;

/// One entry per API request: `None` reads the whole cluster.
pub(super) fn namespaces_in(scope: Option<&str>) -> Vec<Option<String>> {
    let scope = scope.unwrap_or_default().trim();
    if scope == "all namespaces" {
        return vec![None];
    }
    let names: BTreeSet<&str> = scope
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    if names.is_empty() {
        return vec![None];
    }
    names.into_iter().map(|name| Some(name.into())).collect()
}

/// The request split into one per namespace. Cluster-wide types need only one.
pub(super) fn per_namespace(request: &ResourceRequest) -> Vec<ResourceRequest> {
    if !request.namespaced {
        return vec![request.clone()];
    }
    namespaces_in(request.namespace.as_deref())
        .into_iter()
        .map(|namespace| ResourceRequest {
            namespace,
            ..request.clone()
        })
        .collect()
}

pub(super) fn typed_apis<K>(client: &Client, scopes: &[Option<String>]) -> Vec<Api<K>>
where
    K: kube::Resource<Scope = k8s_openapi::NamespaceResourceScope>,
    <K as kube::Resource>::DynamicType: Default,
{
    scopes
        .iter()
        .map(|scope| match scope {
            Some(namespace) => Api::namespaced(client.clone(), namespace),
            None => Api::all(client.clone()),
        })
        .collect()
}

pub(super) fn dynamic_apis(
    client: &Client,
    scopes: &[Option<String>],
    resource: &ApiResource,
) -> Vec<Api<DynamicObject>> {
    scopes
        .iter()
        .map(|scope| match scope {
            Some(namespace) => Api::namespaced_with(client.clone(), namespace, resource),
            None => Api::all_with(client.clone(), resource),
        })
        .collect()
}

/// Runs one read per namespace, a few at a time, and keeps their order.
/// Any failure fails the whole read, so a partial list is never shown as complete.
pub(super) async fn read_each<T, R, E, F>(
    targets: Vec<T>,
    read: impl Fn(T) -> F,
) -> Result<Vec<R>, E>
where
    F: std::future::Future<Output = Result<R, E>>,
{
    use futures_util::TryStreamExt;
    futures_util::stream::iter(targets.into_iter().map(read))
        .buffered(PARALLEL_READS)
        .try_collect()
        .await
}

pub(super) async fn list_each<K>(
    apis: Vec<Api<K>>,
    params: &ListParams,
) -> Result<Vec<K>, kube::Error>
where
    K: Clone + DeserializeOwned + std::fmt::Debug,
{
    let lists: Vec<ObjectList<K>> =
        read_each(apis, |api| async move { api.list(params).await }).await?;
    Ok(lists.into_iter().flat_map(|list| list.items).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scope_is_everything_one_or_several_namespaces() {
        let some = |names: &[&str]| {
            names
                .iter()
                .map(|name| Some(name.to_string()))
                .collect::<Vec<_>>()
        };
        for whole in [None, Some(""), Some("all namespaces"), Some(" , ")] {
            assert_eq!(namespaces_in(whole), vec![None], "{whole:?}");
        }
        assert_eq!(namespaces_in(Some("shop")), some(&["shop"]));
        assert_eq!(namespaces_in(Some("web, api,web")), some(&["api", "web"]));
    }

    #[tokio::test]
    async fn one_failed_namespace_fails_the_read() {
        let read = |targets: Vec<i32>| {
            read_each(targets, |n| async move {
                if n == 3 {
                    Err("no access to 3")
                } else {
                    Ok(n * 10)
                }
            })
        };
        assert_eq!(read(vec![2, 1]).await, Ok(vec![20, 10]));
        assert_eq!(read(vec![1, 3, 2]).await, Err("no access to 3"));
    }
}
