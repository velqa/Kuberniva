/** Back and forward through visited places, the way a browser does it. */
export type NavHistory<T> = { entries: { key: string; place: T }[]; index: number };

export function emptyHistory<T>(): NavHistory<T> {
  return { entries: [], index: -1 };
}

/** Adds a place after the current one, dropping what was ahead. The same place twice is one entry. */
export function visit<T>(history: NavHistory<T>, key: string, place: T, limit = 60): NavHistory<T> {
  if (history.entries[history.index]?.key === key) return history;
  const entries = [...history.entries.slice(0, history.index + 1), { key, place }].slice(-limit);
  return { entries, index: entries.length - 1 };
}

export function placeAt<T>(history: NavHistory<T>, delta: number): T | null {
  return history.entries[history.index + delta]?.place ?? null;
}

export function move<T>(history: NavHistory<T>, delta: number): NavHistory<T> {
  return history.entries[history.index + delta] ? { ...history, index: history.index + delta } : history;
}
