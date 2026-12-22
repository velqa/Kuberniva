import assert from 'node:assert/strict';
import test from 'node:test';
import { objectReferences } from './references.ts';

const brief = (manifest) => objectReferences(manifest).map((ref) => `${ref.label}: ${ref.kind} ${ref.namespace || '-'}/${ref.name}`);

test('a Pod links to its owner, node, and service account', () => {
  assert.deepEqual(brief({
    kind: 'Pod',
    metadata: { namespace: 'shop', ownerReferences: [{ apiVersion: 'apps/v1', kind: 'ReplicaSet', name: 'api-7d', controller: true }] },
    spec: { nodeName: 'worker-1', serviceAccountName: 'api' },
  }), ['Controlled by: ReplicaSet shop/api-7d', 'Node: Node -/worker-1', 'Service account: ServiceAccount shop/api']);
});

test('storage, routing, scaling, and access point both ways', () => {
  assert.deepEqual(brief({ kind: 'PersistentVolume', metadata: {}, spec: { claimRef: { name: 'data', namespace: 'shop' }, storageClassName: 'gp3' } }), ['Claim: PersistentVolumeClaim shop/data', 'Storage class: StorageClass -/gp3']);
  assert.deepEqual(brief({ kind: 'Ingress', metadata: { namespace: 'shop' }, spec: { rules: [{ http: { paths: [{ backend: { service: { name: 'web' } } }, { backend: { service: { name: 'web' } } }] } }], tls: [{ secretName: 'cert' }] } }), ['Backend: Service shop/web', 'TLS Secret: Secret shop/cert']);
  assert.deepEqual(objectReferences({ kind: 'HorizontalPodAutoscaler', metadata: { namespace: 'shop' }, spec: { scaleTargetRef: { apiVersion: 'apps/v1', kind: 'Deployment', name: 'api' } } }), [{ label: 'Scales', kind: 'Deployment', name: 'api', group: 'apps', namespace: 'shop' }]);
  assert.deepEqual(brief({ kind: 'RoleBinding', metadata: { namespace: 'shop' }, roleRef: { kind: 'ClusterRole', name: 'view' }, subjects: [{ kind: 'ServiceAccount', name: 'ci', namespace: 'build' }, { kind: 'User', name: 'sam' }] }), ['Role: ClusterRole -/view', 'Subject: ServiceAccount build/ci']);
});

test('tolerates missing manifests', () => {
  assert.deepEqual(objectReferences(null), []);
  assert.deepEqual(objectReferences({ kind: 'Pod', spec: 'broken' }), []);
});
