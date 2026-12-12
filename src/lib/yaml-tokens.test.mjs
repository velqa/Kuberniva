import assert from 'node:assert/strict';
import test from 'node:test';
import { highlightYamlLine, nextLineIndent, tokenizeYamlLine } from './yaml-tokens.ts';

const kinds = (line) => tokenizeYamlLine(line).filter((token) => token.text.trim()).map((token) => `${token.kind}:${token.text.trim()}`);

test('keys, scalars, and comments get their own colors', () => {
  assert.deepEqual(kinds('  replicas: 3'), ['key:replicas', 'punct::', 'number:3']);
  assert.deepEqual(kinds('    - name: api # main container'), ['dash:-', 'key:name', 'punct::', 'string:api', 'comment:# main container']);
  assert.deepEqual(kinds('enabled: true'), ['key:enabled', 'punct::', 'bool:true']);
  assert.deepEqual(kinds('value: null'), ['key:value', 'punct::', 'null:null']);
  assert.deepEqual(kinds('image: "nginx:1.27"'), ['key:image', 'punct::', 'string:"nginx:1.27"']);
  assert.deepEqual(kinds('script: |'), ['key:script', 'punct::', 'block:|']);
  assert.deepEqual(kinds('---'), ['doc:---']);
});

test('a URL or a # inside quotes is not a key or a comment', () => {
  assert.deepEqual(kinds('url: https://example.com/a#b'), ['key:url', 'punct::', 'string:https://example.com/a#b']);
  assert.deepEqual(kinds('label: "a # b"'), ['key:label', 'punct::', 'string:"a # b"']);
});

test('tokens reassemble to the exact line, so the overlay lines up with the text', () => {
  for (const line of ['  - name: api   # x', 'a:', '   ', "k: 'v'", '  - - nested']) {
    assert.equal(tokenizeYamlLine(line).map((token) => token.text).join(''), line);
  }
});

test('search matches are split out of tokens; new lines keep or deepen the indent', () => {
  const pieces = highlightYamlLine('image: nginx', 'gin');
  assert.deepEqual(pieces.filter((piece) => piece.match).map((piece) => piece.text), ['gin']);
  assert.equal(pieces.map((piece) => piece.text).join(''), 'image: nginx');
  assert.equal(nextLineIndent('spec:'), '  ');
  assert.equal(nextLineIndent('  containers:'), '    ');
  assert.equal(nextLineIndent('    - name: api'), '      ');
  assert.equal(nextLineIndent('    image: nginx'), '    ');
});
