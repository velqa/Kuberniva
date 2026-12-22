import assert from 'node:assert/strict';
import test from 'node:test';
import { emptyHistory, move, placeAt, visit } from './nav-history.ts';

test('goes back and forward, and a new visit drops what was ahead', () => {
  let history = emptyHistory();
  for (const key of ['pods', 'api', 'api', 'config']) history = visit(history, key, key);
  assert.equal(history.entries.length, 3);
  assert.equal(placeAt(history, 1), null);
  history = move(history, -1);
  assert.equal(placeAt(history, 0), 'api');
  assert.equal(placeAt(history, 1), 'config');
  history = visit(history, 'secret', 'secret');
  assert.deepEqual(history.entries.map((entry) => entry.key), ['pods', 'api', 'secret']);
  assert.equal(move(history, 1), history);
});

test('keeps a bounded history', () => {
  let history = emptyHistory();
  for (let index = 0; index < 10; index += 1) history = visit(history, String(index), index, 4);
  assert.deepEqual(history.entries.map((entry) => entry.place), [6, 7, 8, 9]);
  assert.equal(history.index, 3);
});
