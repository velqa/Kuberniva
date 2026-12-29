import assert from 'node:assert/strict';
import test from 'node:test';
import { ALL_NAMESPACES, combineAccess, inNamespaceScope, namespaceLabel, namespaceNames, namespaceScope, singleNamespace, toggleNamespace } from './namespace-scope.ts';

test('checking namespaces builds one scope whatever the order, and unchecking the last shows all', () => {
  const both = toggleNamespace(toggleNamespace(ALL_NAMESPACES, 'web'), 'api');
  assert.equal(both, 'api,web');
  assert.equal(both, namespaceScope(['web', 'api', 'web']));
  assert.equal(toggleNamespace(both, 'web'), 'api');
  assert.equal(toggleNamespace('api', 'api'), ALL_NAMESPACES);
  assert.deepEqual(namespaceNames(ALL_NAMESPACES), []);
});

test('only a single choice counts as the current namespace', () => {
  assert.deepEqual([ALL_NAMESPACES, 'api', 'api,web'].map(singleNamespace), ['', 'api', '']);
  assert.deepEqual([ALL_NAMESPACES, 'api,web', 'a,b,c'].map(namespaceLabel), ['All namespaces', 'api, web', '3 namespaces']);
});

test('scope matching compares whole names and keeps cluster-wide objects', () => {
  assert.ok(inNamespaceScope('api,web', 'web'));
  assert.ok(!inNamespaceScope('api-v2,web', 'api'));
  assert.ok(inNamespaceScope('api', undefined));
});

test('a combined list needs access in every namespace and names the ones that refuse', () => {
  const part = (namespace, allowed, evaluationError) => ({ namespace, decision: { key: namespace, allowed, denied: !allowed, evaluationError } });
  assert.equal(combineAccess('k', [part('a', true), part('b', true)]).allowed, true);
  assert.deepEqual(combineAccess('k', [part('a', true), part('b', false)]), { key: 'k', allowed: false, denied: true, reason: 'Not allowed in b' });
  assert.equal(combineAccess('k', [part('a', true), part('b', false, 'timeout')]).evaluationError, 'timeout');
  assert.ok(combineAccess('k', [{ namespace: 'a' }]).evaluationError);
});
