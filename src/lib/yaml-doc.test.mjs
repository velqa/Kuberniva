import assert from 'node:assert/strict';
import test from 'node:test';
import { checkYaml, diffLines, diffRows, hasManagedFields, hideManagedFields, yamlSections } from './yaml-doc.ts';

const manifest = `apiVersion: v1
kind: ConfigMap
metadata:
  managedFields:
  - apiVersion: v1
    fieldsV1:
      f:data: {}
    manager: kubectl
  name: settings
  namespace: shop
data:
  managedFields: keep me
`;
const identity = { apiVersion: 'v1', kind: 'ConfigMap', name: 'settings', namespace: 'shop' };

test('hides only metadata.managedFields', () => {
  const hidden = hideManagedFields(manifest);
  assert.equal(hasManagedFields(manifest), true);
  assert.equal(hasManagedFields(hidden), false);
  assert.match(hidden, /metadata:\n {2}name: settings\n {2}namespace: shop\ndata:\n {2}managedFields: keep me/);
});

test('hides managedFields when its list is indented further', () => {
  assert.equal(hideManagedFields('metadata:\n  managedFields:\n    - manager: a\n      time: b\n  name: x\n'), 'metadata:\n  name: x\n');
});

test('reports a syntax error on its line', () => {
  assert.equal(checkYaml(manifest, identity), null);
  assert.equal(checkYaml(manifest.replace('\ndata:\n', '\ndata:\n  a: 1\n  a: 2\n'), identity).line, 12);
  assert.ok(checkYaml('kind: [Pod', identity));
  assert.equal(checkYaml('  ', identity).line, 0);
});

test('refuses to turn the object into another one', () => {
  const problem = checkYaml(manifest.replace('name: settings', 'name: other'), identity);
  assert.equal(problem.line, 8);
  assert.match(problem.message, /metadata\.name/);
  assert.match(checkYaml('hello', identity).message, /Kubernetes object/);
});

test('lists top-level sections', () => {
  assert.deepEqual(yamlSections(manifest).map((section) => [section.name, section.line]), [['apiVersion', 0], ['kind', 1], ['metadata', 2], ['data', 10]]);
});

test('diffs lines and folds unchanged stretches', () => {
  const before = Array.from({ length: 20 }, (_, index) => `line ${index}`);
  const after = [...before];
  after[10] = 'changed';
  after.push('added');
  const diff = diffLines(before.join('\n'), after.join('\n'));
  assert.deepEqual(diff.filter((line) => line.type !== 'same').map((line) => [line.type, line.text]), [['del', 'line 10'], ['add', 'changed'], ['add', 'added']]);
  const rows = diffRows(diff, 1);
  assert.deepEqual(rows[0], { type: 'gap', count: 9 });
  assert.equal(rows.filter((row) => row.type === 'gap').length, 2);
  assert.deepEqual(diffRows(diffLines('a\nb', 'a\nb')), []);
});
