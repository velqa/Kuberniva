/**
 * A small, line-based YAML highlighter for the resource editor: keys, strings, numbers,
 * booleans and null, comments, anchors and aliases, block-scalar markers, list dashes, and
 * document separators. Each line is tokenized on its own, which is all Kubernetes manifests
 * need and stays fast on every keystroke.
 */
export type YamlTokenKind = 'key' | 'string' | 'number' | 'bool' | 'null' | 'comment' | 'anchor' | 'block' | 'dash' | 'punct' | 'doc' | 'text';
export type YamlToken = { kind: YamlTokenKind; text: string };

/** Index of a `#` that starts a comment (outside quotes, at line start or after a space). */
function commentStart(line: string) {
  let quote = '';
  for (let index = 0; index < line.length; index += 1) {
    const char = line[index];
    if (quote) {
      if (char === '\\' && quote === '"') index += 1;
      else if (char === quote) quote = '';
    } else if (char === '"' || char === "'") quote = char;
    else if (char === '#' && (index === 0 || /\s/.test(line[index - 1]))) return index;
  }
  return -1;
}

function scalar(text: string): YamlToken[] {
  if (!text) return [];
  const trimmed = text.trim();
  const lead = text.slice(0, text.length - text.trimStart().length);
  const tail = text.slice(lead.length + trimmed.length);
  const tokens: YamlToken[] = lead ? [{ kind: 'text', text: lead }] : [];
  let kind: YamlTokenKind = 'text';
  if (/^(["']).*\1$/.test(trimmed)) kind = 'string';
  else if (/^[|>][+-]?\d*$/.test(trimmed)) kind = 'block';
  else if (/^[&*][^\s]+/.test(trimmed)) kind = 'anchor';
  else if (/^-?(0|[1-9][\d_]*)(\.\d+)?([eE][+-]?\d+)?$/.test(trimmed) || /^0x[\da-fA-F]+$/.test(trimmed)) kind = 'number';
  else if (/^(true|false|yes|no|on|off)$/i.test(trimmed)) kind = 'bool';
  else if (/^(null|~)$/i.test(trimmed)) kind = 'null';
  else if (/^[[{]/.test(trimmed)) kind = 'punct';
  else if (trimmed) kind = 'string';
  if (trimmed) tokens.push({ kind, text: trimmed });
  if (tail) tokens.push({ kind: 'text', text: tail });
  return tokens;
}

export function tokenizeYamlLine(line: string): YamlToken[] {
  if (/^(---|\.\.\.)\s*$/.test(line)) return [{ kind: 'doc', text: line }];
  const hash = commentStart(line);
  const code = hash >= 0 ? line.slice(0, hash) : line;
  const comment = hash >= 0 ? line.slice(hash) : '';
  const tokens: YamlToken[] = [];
  const match = /^(\s*)((?:-\s+)*)/.exec(code)!;
  if (match[1]) tokens.push({ kind: 'text', text: match[1] });
  if (match[2]) tokens.push({ kind: 'dash', text: match[2] });
  const rest = code.slice(match[0].length);
  const key = /^("[^"]*"|'[^']*'|[^\s:#][^:#]*?)(\s*):(?=\s|$)/.exec(rest);
  if (key) {
    tokens.push({ kind: 'key', text: key[1] });
    tokens.push({ kind: 'punct', text: `${key[2]}:` });
    tokens.push(...scalar(rest.slice(key[0].length)));
  } else {
    tokens.push(...scalar(rest));
  }
  if (comment) tokens.push({ kind: 'comment', text: comment });
  return tokens;
}

export type YamlPiece = YamlToken & { match?: boolean };

/** Tokens of a line, with case-insensitive search matches split out so they can be marked. */
export function highlightYamlLine(line: string, search = ''): YamlPiece[] {
  const tokens = tokenizeYamlLine(line);
  const needle = search.trim().toLowerCase();
  if (!needle) return tokens;
  const pieces: YamlPiece[] = [];
  for (const token of tokens) {
    const lower = token.text.toLowerCase();
    let from = 0;
    let at = lower.indexOf(needle);
    while (at >= 0) {
      if (at > from) pieces.push({ ...token, text: token.text.slice(from, at) });
      pieces.push({ ...token, text: token.text.slice(at, at + needle.length), match: true });
      from = at + needle.length;
      at = lower.indexOf(needle, from);
    }
    if (from < token.text.length) pieces.push({ ...token, text: token.text.slice(from) });
  }
  return pieces;
}

/** Indentation to carry onto a new line: the current indent, plus two after `key:` or `- `. */
export function nextLineIndent(line: string) {
  const indent = /^\s*/.exec(line)![0];
  const code = line.slice(0, commentStart(line) >= 0 ? commentStart(line) : line.length).trimEnd();
  if (/:$/.test(code) || /:\s*[|>][+-]?$/.test(code)) return `${indent}  `;
  const dash = /^(\s*)-\s+/.exec(line);
  if (dash && !/:$/.test(code)) return `${dash[1]}  `;
  return indent;
}
