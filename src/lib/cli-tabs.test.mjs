import assert from 'node:assert/strict';
import test from 'node:test';
import { appendRunOutput, cliTabLabel, neighbourTab, newCliTab, updateCliTab } from './cli-tabs.ts';

const line = (text) => ({ stream: 'stdout', text });

test('commands running at once keep their output in their own terminal', () => {
  let tabs = [newCliTab([], 'c1', 'a')];
  tabs = [...tabs, newCliTab(tabs, 'c1', 'b')];
  tabs = updateCliTab(updateCliTab(tabs, 'a', { runId: 'r1' }), 'b', { runId: 'r2' });
  tabs = appendRunOutput(tabs, 'r2', [line('two')]);
  tabs = appendRunOutput(tabs, 'r1', [line('one')], true);
  assert.deepEqual(tabs.map((tab) => [tab.lines.map((entry) => entry.text), tab.runId]), [[['one'], null], [['two'], 'r2']]);
  assert.deepEqual(appendRunOutput(tabs, 'closed', [line('late')]), tabs);
});

test('new terminals reuse the lowest free number of their cluster', () => {
  const tabs = [1, 3].map((number) => ({ ...newCliTab([], 'c1', `t${number}`), number }));
  assert.equal(newCliTab(tabs, 'c1', 'x').number, 2);
  assert.equal(newCliTab(tabs, 'c2', 'y').number, 1);
  assert.equal(cliTabLabel(tabs[1]), 'Terminal 3');
});

test('closing a terminal moves to a neighbour', () => {
  const tabs = ['a', 'b', 'c'].map((id) => newCliTab([], 'c1', id));
  assert.deepEqual(['a', 'b', 'c'].map((id) => neighbourTab(tabs, id)), ['b', 'c', 'b']);
  assert.equal(neighbourTab([tabs[0]], 'a'), '');
});

test('long output is capped to the newest lines', () => {
  const tabs = updateCliTab([newCliTab([], 'c1', 'a')], 'a', { runId: 'r' });
  const [tab] = appendRunOutput(tabs, 'r', Array.from({ length: 5200 }, (_, index) => line(String(index))));
  assert.deepEqual([tab.lines.length, tab.lines.at(-1).text], [5000, '5199']);
});
