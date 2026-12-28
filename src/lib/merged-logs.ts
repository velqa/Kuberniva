import { groupLogLines, type LogEntry } from './log-format.ts';

export type LogSource = { id: string; pod: string; container: string; slot: number; lines: string[] };
export type MergedEntry = LogEntry & { source: LogSource; key: string };

/** One list in time order from many containers. Lines of one entry stay together. */
export function mergeLogs(sources: readonly LogSource[], limit: number): MergedEntry[] {
  const merged = sources.flatMap((source) => groupLogLines(source.lines).map((entry, index) => ({ ...entry, source, key: `${source.id}|${entry.stamp}|${index}` })));
  // RFC 3339 stamps can differ in precision, so compare to the second as text, then in full.
  merged.sort((left, right) => left.stamp.slice(0, 19).localeCompare(right.stamp.slice(0, 19)) || fraction(left.stamp) - fraction(right.stamp));
  return merged.slice(-limit);
}

function fraction(stamp: string) {
  const match = /\.(\d+)/.exec(stamp);
  return match ? Number(`0.${match[1]}`) : 0;
}

/** Pod names without the part they all share, so the difference is what you read. */
export function shortPodNames(names: readonly string[]) {
  if (names.length < 2) return new Map(names.map((name) => [name, name]));
  let shared = names[0].length;
  for (const name of names) {
    let index = 0;
    while (index < shared && name[index] === names[0][index]) index += 1;
    shared = index;
  }
  const cut = names[0].lastIndexOf('-', shared - 1) + 1;
  return new Map(names.map((name) => [name, name.slice(cut) || name]));
}
