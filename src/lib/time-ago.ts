/** "just now", "5m ago", "in 12m": how far a moment is from now. */
export function relativeTime(value: string | null | undefined, now = Date.now()) {
  const time = value ? Date.parse(value) : NaN;
  if (!Number.isFinite(time)) return '—';
  const seconds = Math.round((time - now) / 1000);
  const size = Math.abs(seconds);
  if (size < 45) return seconds > 5 ? 'in a moment' : 'just now';
  const text = size < 3570 ? `${Math.max(1, Math.round(size / 60))}m`
    : size < 86_400 ? `${Math.round(size / 3600)}h`
      : `${Math.round(size / 86_400)}d`;
  return seconds > 0 ? `in ${text}` : `${text} ago`;
}

export function byteSize(bytes: number) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) { value /= 1000; unit += 1; }
  return `${unit === 0 || value >= 100 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`;
}
