<script lang="ts">
  /** CPU and memory over time, from a Prometheus-compatible server found in the cluster. */
  import { onDestroy } from 'svelte';
  import type { ClusterBase, ClusterCall } from './cluster-call';
  import { plainError } from './cluster-call';
  import { chartSeries, linePath, nearest, niceMax, type MetricSeries } from './metric-chart';
  import { memoryLabel } from './quantity';

  export let call: ClusterCall;
  export let base: ClusterBase;
  export let namespace: string;
  export let pods: string[];

  type History = { source: string; cpu: MetricSeries[]; memory: MetricSeries[] };
  const RANGES: [number, string][] = [[60, '1h'], [360, '6h'], [1440, '24h'], [10080, '7d']];
  const WIDTH = 520;
  const HEIGHT = 96;

  let minutes = 60;
  let history: History | null = null;
  let error = '';
  let loading = false;
  let source = '';
  let draft = '';
  let editing = false;
  let hover: number | null = null;
  let ticket = 0;
  let loadedKey = '';
  let refresh: number | undefined;

  $: storageKey = `kuberniva.metrics-source.v1:${base.context}`;
  $: source = readSource(storageKey);
  $: key = [base.kubeconfigPath, base.context, namespace, [...pods].sort().join(','), minutes, source].join('|');
  $: if (key !== loadedKey && pods.length) void load(key);
  $: charts = history ? [
    { id: 'cpu', title: 'CPU', series: chartSeries(history.cpu), format: cpu, binary: false },
    { id: 'memory', title: 'Memory', series: chartSeries(history.memory), format: (value: number) => memoryLabel(`${Math.round(value / 1024)}Ki`), binary: true },
  ] : [];
  $: times = charts.flatMap((chart) => chart.series.flatMap((line) => line.points.map((point) => point[0])));
  $: start = times.length ? times.reduce((low, time) => Math.min(low, time), Infinity) : 0;
  $: end = times.length ? times.reduce((high, time) => Math.max(high, time), 0) : 1;

  onDestroy(() => { ticket += 1; window.clearTimeout(refresh); });

  function readSource(storage: string) {
    try { return window.localStorage.getItem(storage) || ''; } catch { return ''; }
  }

  function cpu(value: number) {
    return value >= 1 ? `${value.toFixed(2)} cores` : `${value * 1000 < 10 ? (value * 1000).toFixed(1) : Math.round(value * 1000)}m`;
  }

  async function load(nextKey: string) {
    const keep = loadedKey.split('|').slice(0, 4).join('|') === nextKey.split('|').slice(0, 4).join('|');
    loadedKey = nextKey;
    const current = ++ticket;
    if (!keep) history = null;
    loading = true;
    window.clearTimeout(refresh);
    try {
      const response = await call<History>('read_metric_history', { request: { ...base, namespace, pods: pods.slice(0, 200), minutes, source } });
      if (current !== ticket) return;
      history = response;
      error = '';
    } catch (failure) {
      if (current !== ticket) return;
      history = null;
      error = plainError(failure);
    } finally {
      if (current === ticket) {
        loading = false;
        if (!error) refresh = window.setTimeout(() => void load(loadedKey), 60_000);
      }
    }
  }

  function saveSource() {
    try { window.localStorage.setItem(storageKey, draft.trim()); } catch { /* Kept for this session. */ }
    source = draft.trim();
    editing = false;
    loadedKey = '';
  }

  const x = (time: number) => ((time - start) / Math.max(1, end - start)) * WIDTH;

  function move(event: PointerEvent) {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    hover = start + Math.min(1, Math.max(0, (event.clientX - box.left) / box.width)) * (end - start);
  }

  function clock(time: number) {
    const date = new Date(time * 1000);
    return minutes > 1440 ? date.toLocaleDateString([], { weekday: 'short', hour: '2-digit', minute: '2-digit' }) : date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  }
</script>

<section class="workload-detail-card metrics-card" aria-label="Usage over time">
  <div class="workload-detail-card-heading">
    <strong>Usage over time</strong>
    {#if !error}<div class="segmented-control" role="group" aria-label="Time range">{#each RANGES as [value, label]}<button type="button" class:segmented-active={minutes === value} aria-pressed={minutes === value} on:click={() => (minutes = value)}>{label}</button>{/each}</div>{/if}
  </div>
  {#if editing}
    <form class="metrics-source" on:submit|preventDefault={saveSource}>
      <label>Metrics Service<input bind:value={draft} placeholder="monitoring/prometheus:9090" spellcheck="false" /></label>
      <button type="submit" class="secondary">Use</button><button type="button" class="secondary" on:click={() => (editing = false)}>Cancel</button>
    </form>
  {:else if error}
    <p>{error === 'no-source' ? 'No Prometheus or VictoriaMetrics was found in this cluster.' : error} <button type="button" class="x-inline" on:click={() => { draft = source; editing = true; }}>Choose the Service</button></p>
  {:else if !history}
    <p>{loading ? 'Reading history…' : 'No running Pods to measure.'}</p>
  {:else if !times.length}
    <p>{history.source} has no measurements for {pods.length === 1 ? 'this Pod' : 'these Pods'} yet. <button type="button" class="x-inline" on:click={() => { draft = source || history?.source || ''; editing = true; }}>Change the Service</button></p>
  {:else}
    <div class:metrics-loading={loading} class="metrics-charts">
      {#each charts as chart (chart.id)}
        {@const top = niceMax(chart.series.reduce((high, line) => line.points.reduce((peak, point) => Math.max(peak, point[1]), high), 0), chart.binary)}
        {@const y = (value: number) => HEIGHT - (value / top) * HEIGHT}
        <figure>
          <figcaption><strong>{chart.title}</strong><span>{chart.format(top)}</span></figcaption>
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="metrics-plot" on:pointermove={move} on:pointerleave={() => (hover = null)}>
            <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" role="img" aria-label={`${chart.title}: ${chart.series.map((line) => `${line.name} is at ${chart.format(line.points.at(-1)?.[1] || 0)}`).join(', ')}`}>
              <line x1="0" x2={WIDTH} y1="0" y2="0" class="metrics-grid" /><line x1="0" x2={WIDTH} y1={HEIGHT / 2} y2={HEIGHT / 2} class="metrics-grid" /><line x1="0" x2={WIDTH} y1={HEIGHT} y2={HEIGHT} class="metrics-grid" />
              {#each chart.series as line, index}<path d={linePath(line.points, x, y)} class="metrics-line metrics-line-{index}" />{/each}
              {#if hover !== null}<line x1={x(hover)} x2={x(hover)} y1="0" y2={HEIGHT} class="metrics-cursor" />{/if}
            </svg>
          </div>
          <ul>{#each chart.series as line, index}{@const point = hover === null ? line.points.at(-1) : nearest(line.points, hover)}<li><i class="metrics-key metrics-line-{index}"></i><span title={line.name}>{line.name || 'Pod'}</span><b>{point ? chart.format(point[1]) : '—'}</b></li>{/each}</ul>
        </figure>
      {/each}
    </div>
    <footer><span>{hover === null ? `${clock(start)} to ${clock(end)}` : clock(hover)}</span><button type="button" class="x-inline" title="Change where measurements come from" on:click={() => { draft = source || history?.source || ''; editing = true; }}>{history.source}</button></footer>
  {/if}
</section>
