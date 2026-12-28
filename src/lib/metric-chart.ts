export type MetricPoint = [number, number];
export type MetricSeries = { name: string; points: MetricPoint[] };

/** Up to four Pods are drawn on their own; more become one total, which stays readable. */
export function chartSeries(series: MetricSeries[]): MetricSeries[] {
  if (series.length <= 4) return series;
  const totals = new Map<number, number>();
  for (const { points } of series) for (const [time, value] of points) totals.set(time, (totals.get(time) || 0) + value);
  return [{ name: `All ${series.length} Pods together`, points: [...totals].sort((left, right) => left[0] - right[0]) }];
}

/** A round axis top just above the data. */
export function niceMax(value: number, binary = false) {
  if (!(value > 0)) return 1;
  const base = binary ? 1024 ** Math.floor(Math.log(value) / Math.log(1024)) : 1;
  const scaled = value / base;
  const power = 10 ** Math.floor(Math.log10(scaled));
  const step = [1, 2, 2.5, 5, 10].find((candidate) => candidate * power >= scaled) || 10;
  return step * power * base;
}

/** Line segments; a gap longer than three steps is left open instead of drawn across. */
export function linePath(points: MetricPoint[], x: (time: number) => number, y: (value: number) => number) {
  const gaps = points.slice(1).map((point, index) => point[0] - points[index][0]).sort((left, right) => left - right);
  const step = gaps[Math.floor(gaps.length / 2)] || 0;
  return points.map(([time, value], index) => `${index === 0 || time - points[index - 1][0] > step * 3 ? 'M' : 'L'}${x(time).toFixed(1)} ${y(value).toFixed(1)}`).join('');
}

export function nearest(points: MetricPoint[], time: number): MetricPoint | null {
  let best: MetricPoint | null = null;
  for (const point of points) if (!best || Math.abs(point[0] - time) < Math.abs(best[0] - time)) best = point;
  return best;
}
