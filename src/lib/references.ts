/** Objects a manifest points at, so every name in the details pane can be opened with a click. */
export type ObjectReference = { label: string; kind: string; group?: string; name: string; namespace?: string };

type Json = Record<string, unknown>;
const rec = (value: unknown): Json => (value && typeof value === 'object' && !Array.isArray(value) ? value as Json : {});
const list = (value: unknown): Json[] => (Array.isArray(value) ? value.map(rec) : []);
const text = (value: unknown) => (typeof value === 'string' ? value : '');
const groupOf = (apiVersion: unknown) => { const value = text(apiVersion); return value.includes('/') ? value.split('/')[0] : ''; };

/** The Pod spec of a Pod, a workload with a template, or a CronJob. */
function podSpec(manifest: Json): Json {
  const spec = rec(manifest.spec);
  if (manifest.kind === 'Pod') return spec;
  const template = manifest.kind === 'CronJob' ? rec(rec(rec(spec.jobTemplate).spec).template) : rec(spec.template);
  return rec(template.spec);
}

export function objectReferences(source: Record<string, unknown> | null | undefined): ObjectReference[] {
  const manifest = rec(source);
  const metadata = rec(manifest.metadata);
  const spec = rec(manifest.spec);
  const namespace = text(metadata.namespace) || undefined;
  const found: ObjectReference[] = [];
  const seen = new Set<string>();
  const add = (label: string, kind: unknown, name: unknown, group?: string, ns: string | undefined = namespace) => {
    if (!text(kind) || !text(name)) return;
    const key = `${group ?? '*'}/${kind}/${ns || ''}/${name}`;
    if (seen.has(key)) return;
    seen.add(key);
    found.push({ label, kind: text(kind), name: text(name), ...(group === undefined ? {} : { group }), ...(ns ? { namespace: ns } : {}) });
  };

  for (const owner of list(metadata.ownerReferences)) add(owner.controller ? 'Controlled by' : 'Owned by', owner.kind, owner.name, groupOf(owner.apiVersion));

  const pod = podSpec(manifest);
  add('Node', 'Node', pod.nodeName, '', '');
  add('Service account', 'ServiceAccount', pod.serviceAccountName, '');

  switch (manifest.kind) {
    case 'StatefulSet':
      add('Service', 'Service', spec.serviceName, '');
      break;
    case 'HorizontalPodAutoscaler': {
      const target = rec(spec.scaleTargetRef);
      add('Scales', target.kind, target.name, groupOf(target.apiVersion));
      break;
    }
    case 'PersistentVolumeClaim':
      add('Volume', 'PersistentVolume', spec.volumeName, '', '');
      add('Storage class', 'StorageClass', spec.storageClassName, 'storage.k8s.io', '');
      break;
    case 'PersistentVolume': {
      const claim = rec(spec.claimRef);
      add('Claim', 'PersistentVolumeClaim', claim.name, '', text(claim.namespace));
      add('Storage class', 'StorageClass', spec.storageClassName, 'storage.k8s.io', '');
      break;
    }
    case 'Ingress':
      add('Class', 'IngressClass', spec.ingressClassName, 'networking.k8s.io', '');
      add('Backend', 'Service', rec(rec(spec.defaultBackend).service).name, '');
      for (const rule of list(spec.rules)) for (const path of list(rec(rule.http).paths)) add('Backend', 'Service', rec(rec(path.backend).service).name, '');
      for (const tls of list(spec.tls)) add('TLS Secret', 'Secret', tls.secretName, '');
      break;
    case 'RoleBinding':
    case 'ClusterRoleBinding': {
      const role = rec(manifest.roleRef);
      add('Role', role.kind, role.name, 'rbac.authorization.k8s.io', role.kind === 'ClusterRole' ? '' : namespace);
      for (const subject of list(manifest.subjects)) if (subject.kind === 'ServiceAccount') add('Subject', 'ServiceAccount', subject.name, '', text(subject.namespace) || namespace);
      break;
    }
    case 'ServiceAccount':
      for (const secret of [...list(manifest.secrets), ...list(manifest.imagePullSecrets)]) add('Secret', 'Secret', secret.name, '');
      break;
  }
  return found;
}
