import assert from 'node:assert/strict';
import test from 'node:test';
import { byteSize, relativeTime } from './time-ago.ts';
import { esoProblems, filterSecrets, syncedFrom } from './external-secrets.ts';
import { objectActions } from './object-actions.ts';
import { mergeLogs, shortPodNames } from './merged-logs.ts';
import { chartSeries, linePath, niceMax } from './metric-chart.ts';

const secret = (over) => ({ name: 'db', namespace: 'shop', state: 'synced', target: 'db', creationPolicy: 'Owner', storeName: 'vault', storeState: 'ready', storeMessage: '', provider: 'vault', message: '', reason: '', refreshInterval: '1h', keys: [], users: [], ...over });

test('times read naturally in both directions', () => {
  const now = Date.parse('2026-01-01T00:00:00Z');
  assert.equal(relativeTime('2025-12-31T23:55:00Z', now), '5m ago');
  assert.equal(relativeTime('2026-01-01T00:12:00Z', now), 'in 12m');
  assert.equal(relativeTime('2025-12-31T23:59:50Z', now), 'just now');
  assert.equal(relativeTime('2025-12-31T23:00:20Z', now), '1h ago');
  assert.equal(relativeTime(null, now), '—');
  assert.equal(byteSize(1_500_000), '1.5 MB');
});

test('a broken store is named as the cause instead of the secret', () => {
  const overview = { secrets: [secret({ state: 'failed', storeState: 'failed', storeMessage: 'permission denied' }), secret({ name: 'x', state: 'late' }), secret({ name: 'ok' })] };
  const problems = esoProblems(overview);
  assert.deepEqual(problems.map((problem) => problem.fix), ['store', 'sync']);
  assert.equal(problems[0].detail, 'permission denied');
});

test('secrets filter by trouble and by where their value comes from', () => {
  const list = [secret({ users: [{ outdatedPods: 2 }] }), secret({ name: 'b', state: 'failed', keys: [{ remoteKey: 'prod/stripe' }] })];
  assert.equal(filterSecrets(list, 'outdated', '').length, 1);
  assert.equal(filterSecrets(list, 'attention', '')[0].name, 'b');
  assert.equal(filterSecrets(list, 'all', 'stripe').length, 1);
  assert.equal(syncedFrom({ secrets: [secret({ creationPolicy: 'None' })] }, 'shop', 'db'), null);
  assert.equal(syncedFrom({ secrets: list }, 'shop', 'db').name, 'db');
  assert.equal(syncedFrom({ secrets: list }, 'other', 'db'), null);
});

test('actions follow the state of the object and your access', () => {
  const all = { canPatch: true, canDelete: true };
  const ids = (...args) => objectActions(...args).map((action) => action.id);
  assert.deepEqual(ids('Deployment', 'apps', 'a', {}, all), ['restart', 'scale']);
  assert.deepEqual(ids('CronJob', 'batch', 'a', { spec: { suspend: true } }, all), ['run-now', 'resume']);
  assert.deepEqual(ids('Job', 'batch', 'a', { status: { completionTime: 'x' } }, all), []);
  assert.deepEqual(ids('Node', '', 'a', { spec: { unschedulable: true } }, all), ['uncordon']);
  assert.deepEqual(ids('Pod', '', 'a', {}, all), ['force-delete']);
  assert.deepEqual(ids('Deployment', 'apps', 'a', {}, { canPatch: false, canDelete: false }), []);
});

test('charts total many Pods, leave gaps open, and use round axis tops', () => {
  const many = Array.from({ length: 5 }, (_, index) => ({ name: `p${index}`, points: [[0, 1], [15, 2]] }));
  assert.deepEqual(chartSeries(many)[0].points, [[0, 5], [15, 10]]);
  assert.equal(chartSeries(many.slice(0, 4)).length, 4);
  assert.equal(linePath([[0, 0], [15, 0], [30, 0], [300, 0]], (x) => x, (y) => y), 'M0.0 0.0L15.0 0.0L30.0 0.0M300.0 0.0');
  assert.equal(niceMax(0.33), 0.5);
  assert.equal(niceMax(300 * 1024 ** 2, true), 500 * 1024 ** 2);
  assert.equal(niceMax(0), 1);
});

test('logs of several Pods become one list in time order with traces kept whole', () => {
  const source = (id, lines) => ({ id, pod: id, container: 'api', slot: 0, lines });
  const merged = mergeLogs([
    source('a', ['2026-01-01T00:00:01.5Z start', '2026-01-01T00:00:01.6Z   at line 1', '2026-01-01T00:00:03Z end']),
    source('b', ['2026-01-01T00:00:01.25Z first', '2026-01-01T00:00:02Z middle']),
  ], 10);
  assert.deepEqual(merged.map((entry) => entry.text.split('\n')[0]), ['first', 'start', 'middle', 'end']);
  assert.equal(merged[1].lines, 2);
  assert.equal(mergeLogs([source('a', ['2026-01-01T00:00:01Z x', '2026-01-01T00:00:02Z y'])], 1)[0].text, 'y');
  assert.deepEqual([...shortPodNames(['api-7d9f-abc', 'api-7d9f-xyz']).values()], ['abc', 'xyz']);
});
