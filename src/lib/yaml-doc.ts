import { isMap, LineCounter, parseDocument } from 'yaml';

/** What the edited YAML must still describe: saving replaces exactly this object. */
export type YamlIdentity = { apiVersion?: string; kind: string; name: string; namespace?: string };
export type YamlProblem = { line: number; message: string };
export type DiffLine = { type: 'same' | 'add' | 'del'; text: string; before?: number; after?: number };
export type DiffRow = DiffLine | { type: 'gap'; count: number };

/** `[start, end)` lines of `metadata.managedFields`, the server's field bookkeeping. */
function managedFieldsRange(lines: string[]): [number, number] | null {
  let inMetadata = false;
  for (let index = 0; index < lines.length; index += 1) {
    if (/^\S/.test(lines[index])) inMetadata = /^metadata:\s*$/.test(lines[index]);
    if (!inMetadata || !/^ {2}managedFields:/.test(lines[index])) continue;
    let end = index + 1;
    while (end < lines.length && (/^ {3,}\S/.test(lines[end]) || /^ {2}- /.test(lines[end]))) end += 1;
    return [index, end];
  }
  return null;
}

export function hasManagedFields(yaml: string) {
  return managedFieldsRange(yaml.split('\n')) !== null;
}

/**
 * Removes `metadata.managedFields`. Saving without it is safe: the API server keeps its own
 * record when an update leaves the field out (`kubectl edit` hides it the same way).
 */
export function hideManagedFields(yaml: string) {
  const lines = yaml.split('\n');
  const range = managedFieldsRange(lines);
  if (!range) return yaml;
  lines.splice(range[0], range[1] - range[0]);
  return lines.join('\n');
}

/** Top-level keys and their zero-based lines, for jumping around a long manifest. */
export function yamlSections(yaml: string) {
  const sections: { name: string; line: number }[] = [];
  yaml.split('\n').forEach((text, line) => {
    const match = /^([A-Za-z][\w.-]*):/.exec(text);
    if (match) sections.push({ name: match[1], line });
  });
  return sections;
}

/** The first problem that would make a save fail, with its zero-based line; null when it is fine. */
export function checkYaml(yaml: string, identity: YamlIdentity): YamlProblem | null {
  if (!yaml.trim()) return { line: 0, message: 'The document is empty' };
  const counter = new LineCounter();
  const doc = parseDocument(yaml, { lineCounter: counter, prettyErrors: false });
  const lineAt = (offset: number) => Math.max(0, counter.linePos(offset).line - 1);
  const error = doc.errors[0];
  if (error) return { line: lineAt(error.pos[0]), message: error.message.split('\n')[0] };
  if (!isMap(doc.contents)) return { line: 0, message: 'Expected a Kubernetes object with apiVersion, kind, and metadata' };
  const expected: [string[], string | undefined][] = [
    [['apiVersion'], identity.apiVersion],
    [['kind'], identity.kind],
    [['metadata', 'name'], identity.name],
    [['metadata', 'namespace'], identity.namespace],
  ];
  for (const [path, want] of expected) {
    if (!want) continue;
    const node = doc.getIn(path, true) as { value?: unknown; range?: [number, number, number] | null } | undefined;
    if (String(node?.value ?? '') === want) continue;
    return { line: node?.range ? lineAt(node.range[0]) : 0, message: `${path.join('.')} must stay “${want}”; saving updates this object` };
  }
  return null;
}

/** Line-by-line difference between two texts. */
export function diffLines(before: string, after: string): DiffLine[] {
  const a = before.split('\n');
  const b = after.split('\n');
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start += 1;
  let endA = a.length;
  let endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) { endA -= 1; endB -= 1; }
  const out: DiffLine[] = [];
  for (let index = 0; index < start; index += 1) out.push({ type: 'same', text: a[index], before: index, after: index });
  const rows = endA - start;
  const cols = endB - start;
  // A rewrite of thousands of lines is shown as one replaced block instead of an exact diff.
  const exact = rows * cols <= 4_000_000;
  const width = cols + 1;
  const table = exact ? new Uint32Array((rows + 1) * width) : null;
  if (table) {
    for (let i = rows - 1; i >= 0; i -= 1) {
      for (let j = cols - 1; j >= 0; j -= 1) {
        table[i * width + j] = a[start + i] === b[start + j]
          ? table[(i + 1) * width + j + 1] + 1
          : Math.max(table[(i + 1) * width + j], table[i * width + j + 1]);
      }
    }
  }
  let i = 0;
  let j = 0;
  while (i < rows || j < cols) {
    if (table && i < rows && j < cols && a[start + i] === b[start + j]) {
      out.push({ type: 'same', text: a[start + i], before: start + i, after: start + j });
      i += 1; j += 1;
    } else if (i < rows && (j >= cols || !table || table[(i + 1) * width + j] >= table[i * width + j + 1])) {
      out.push({ type: 'del', text: a[start + i], before: start + i });
      i += 1;
    } else {
      out.push({ type: 'add', text: b[start + j], after: start + j });
      j += 1;
    }
  }
  for (let index = 0; endA + index < a.length; index += 1) out.push({ type: 'same', text: a[endA + index], before: endA + index, after: endB + index });
  return out;
}

/** The changed lines with a little context; long unchanged stretches become one gap row. */
export function diffRows(diff: DiffLine[], context = 3): DiffRow[] {
  const keep = new Uint8Array(diff.length);
  diff.forEach((line, index) => {
    if (line.type === 'same') return;
    for (let at = Math.max(0, index - context); at <= Math.min(diff.length - 1, index + context); at += 1) keep[at] = 1;
  });
  const rows: DiffRow[] = [];
  let gap = 0;
  diff.forEach((line, index) => {
    if (!keep[index]) { gap += 1; return; }
    if (gap) rows.push({ type: 'gap', count: gap });
    gap = 0;
    rows.push(line);
  });
  if (gap && rows.length) rows.push({ type: 'gap', count: gap });
  return rows;
}
