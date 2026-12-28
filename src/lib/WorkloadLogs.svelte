<script lang="ts">
  /** Logs of every Pod of a workload in one stream, in time order. */
  import { onDestroy, onMount, tick } from 'svelte';
  import { Copy, Search } from '@lucide/svelte';
  import { inDesktopApp, plainError, type ClusterBase, type ClusterCall } from './cluster-call';
  import { mergeLogs, shortPodNames, type LogSource, type MergedEntry } from './merged-logs';
  import { splitTimestamp } from './log-format';

  export let call: ClusterCall;
  export let base: ClusterBase;
  export let pods: { name: string; namespace: string }[];
  export let onOnePod: () => void;
  export let onCopy: (text: string) => void;

  const MAX_STREAMS = 40;
  const prefix = `merged-${Math.random().toString(36).slice(2)}`;
  const slots = 8;

  /** '' is each Pod's main container, '*' is all of them. */
  let container = '';
  let containers: string[] = [];
  let sources: LogSource[] = [];
  let entries: MergedEntry[] = [];
  let hidden = new Set<string>();
  let search = '';
  let loading = true;
  let failures: string[] = [];
  let viewport: HTMLElement | undefined;
  let generation = 0;
  let unlisten: (() => void) | undefined;
  let gone = false;
  let flushTimer: number | undefined;
  let started: string[] = [];
  let skipped = 0;

  $: names = shortPodNames(pods.map((pod) => pod.name));
  $: perSource = Math.max(200, Math.floor(8000 / Math.max(1, sources.length)));
  $: query = search.trim().toLowerCase();
  $: shown = entries.filter((entry) => !hidden.has(entry.source.pod) && (!query || entry.text.toLowerCase().includes(query)));

  onMount(async () => {
    if (inDesktopApp()) {
      const { listen } = await import('@tauri-apps/api/event');
      const stop = await listen<{ streamId: string; lines: string[] }>('kuberniva://log-stream', ({ payload }) => receive(payload.streamId, payload.lines));
      if (gone) { stop(); return; }
      unlisten = stop;
    }
    await start();
  });
  onDestroy(() => { gone = true; generation += 1; window.clearTimeout(flushTimer); unlisten?.(); stopStreams(); });

  function stopStreams() {
    if (inDesktopApp()) for (const streamId of started) void call('stop_log_stream', { streamId }).catch(() => undefined);
    started = [];
  }

  const read = (pod: { name: string; namespace: string }, name: string | null) =>
    call<{ lines: string[]; containers: string[]; selectedContainer: string }>('read_pod_logs', { request: { ...base, namespace: pod.namespace, pod: pod.name, container: name, sinceTime: null, tailLines: 200 } });

  async function start() {
    stopStreams();
    const current = ++generation;
    loading = true;
    failures = [];
    sources = [];
    entries = [];
    const found: LogSource[] = [];
    const known = new Set<string>();
    const queue = pods.map((pod, slot) => ({ pod, slot }));
    skipped = 0;
    const work = async () => {
      for (let next = queue.shift(); next; next = queue.shift()) {
        const { pod, slot } = next;
        try {
          const add = (name: string, lines: string[]) => {
            if (found.length >= MAX_STREAMS) { skipped += 1; return; }
            found.push({ id: `${prefix}-${current}-${pod.name}/${name}`, pod: pod.name, container: name, slot: slot % slots, lines });
          };
          const first = await read(pod, container && container !== '*' ? container : null);
          first.containers.forEach((name) => known.add(name));
          add(first.selectedContainer, first.lines);
          if (container === '*') for (const name of first.containers) if (name !== first.selectedContainer) add(name, (await read(pod, name)).lines);
        } catch (error) {
          failures = [...failures, `${pod.name}: ${plainError(error)}`];
        }
        if (current !== generation) return;
      }
    };
    await Promise.all(Array.from({ length: 6 }, work));
    if (current !== generation) return;
    containers = [...known];
    sources = found;
    loading = false;
    await render(true);
    if (!inDesktopApp()) return;
    for (const source of found) {
      const last = [...source.lines].reverse().map((line) => splitTimestamp(line).stamp).find(Boolean);
      const pod = pods.find((item) => item.name === source.pod);
      started.push(source.id);
      void call('start_log_stream', { request: { streamId: source.id, ...base, namespace: pod?.namespace, pod: source.pod, container: source.container, sinceTime: last || new Date().toISOString() } })
        .catch((error) => { if (current === generation) failures = [...failures, `${source.pod}: ${plainError(error)}`]; });
    }
  }

  function receive(streamId: string, lines: string[]) {
    const source = sources.find((item) => item.id === streamId);
    if (!source || !lines.length) return;
    source.lines = [...source.lines, ...lines].slice(-perSource);
    // Busy workloads send many batches a second; merge them at a readable pace.
    flushTimer ??= window.setTimeout(() => { flushTimer = undefined; void render(); }, 250);
  }

  async function render(toEnd = false) {
    const following = toEnd || !viewport || viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight < 24;
    entries = mergeLogs(sources, 5000);
    await tick();
    if (following && viewport) viewport.scrollTop = viewport.scrollHeight;
  }

  function toggle(name: string) {
    const next = new Set(hidden);
    if (!next.delete(name)) next.add(name);
    hidden = next;
  }
</script>

<div class="workload-log-body merged-logs">
  <section class="workload-log-toolbar">
    <div class="log-search" role="search"><Search size={13} /><input bind:value={search} placeholder="Show only lines with…" aria-label="Filter log lines" spellcheck="false" />{#if search}<span>{shown.length}</span><button type="button" aria-label="Clear filter" on:click={() => (search = '')}>×</button>{/if}</div>
    <div class="workload-log-toolbar-actions">
      <select class="log-pod-select" aria-label="Pod" on:change={onOnePod}><option selected>All {pods.length} Pods</option><option>One Pod…</option></select>
      {#if containers.length > 1}<label>Container <select bind:value={container} on:change={start}><option value="">Main</option><option value="*">All</option>{#each containers as name}<option value={name}>{name}</option>{/each}</select></label>{/if}
      <button type="button" class="log-tool-button" disabled={!shown.length} on:click={() => onCopy(shown.map((entry) => `${entry.stamp} ${entry.source.pod} ${entry.source.container} ${entry.text}`).join('\n'))}><Copy size={13} /><span>Copy</span></button>
    </div>
    <div class="merged-log-pods" role="group" aria-label="Pods shown">{#each pods as pod, index}<button type="button" aria-pressed={!hidden.has(pod.name)} title={`${hidden.has(pod.name) ? 'Show' : 'Hide'} ${pod.name}`} on:click={() => toggle(pod.name)}><i class="merged-slot-{index % slots}"></i>{names.get(pod.name)}</button>{/each}</div>
  </section>
  {#if failures.length || skipped}<p class="merged-log-note" title={failures.join('\n')}>{#if failures.length}{failures.length} {failures.length === 1 ? 'Pod' : 'Pods'} could not be read: {failures[0]}{/if}{#if skipped} Showing the first {MAX_STREAMS} containers; {skipped} more are left out.{/if}</p>{/if}
  <pre bind:this={viewport} class="workload-log-output" aria-label="Logs of all Pods">{#if loading}Reading logs of {pods.length} Pods…{:else if !shown.length}{entries.length ? 'No line matches.' : 'No log lines yet.'}{:else}{#each shown as entry (entry.key)}<span class="log-line log-level-{entry.level}" class:log-line-multi={entry.lines > 1}><span class="log-time" title={entry.stamp}>{entry.time}</span><span class="merged-log-source merged-text-{entry.source.slot}" title={`${entry.source.pod} · ${entry.source.container}`}>{names.get(entry.source.pod)}{container === '*' ? `/${entry.source.container}` : ''}</span><span class="log-text">{entry.text}</span></span>{/each}{/if}</pre>
</div>
