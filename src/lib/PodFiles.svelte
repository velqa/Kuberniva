<script lang="ts">
  /** Files inside a running container: look around, download, and upload. */
  import { onDestroy, onMount } from 'svelte';
  import { ArrowUp, Download, File, Folder, Link, RefreshCw, Upload } from '@lucide/svelte';
  import { inDesktopApp, plainError, type ClusterBase, type ClusterCall } from './cluster-call';
  import { byteSize } from './time-ago';

  type Entry = { name: string; kind: 'folder' | 'file' | 'link' | 'other'; size: number; modified: string; mode: string; linkTarget: string | null };
  type Transfer = { id: string; label: string; bytes: number; total: number };

  export let call: ClusterCall;
  export let base: ClusterBase;
  export let namespace: string;
  export let pods: string[];
  export let containers: string[];
  export let notify: (message: string) => void;

  let pod = '';
  let container = '';
  let path = '/';
  let typed = '/';
  let entries: Entry[] = [];
  let loading = false;
  let error = '';
  let ticket = 0;
  let transfers: Transfer[] = [];
  let serial = 0;
  let unlisten: (() => void) | undefined;
  let gone = false;

  $: if (!pods.includes(pod)) pod = pods[0] || '';
  $: if (!containers.includes(container)) container = containers[0] || '';
  $: place = `${base.context}|${namespace}|${pod}|${container}`;
  $: if (pod) void open('/', place);
  $: crumbs = path.split('/').filter(Boolean);

  onMount(async () => {
    if (!inDesktopApp()) return;
    const { listen } = await import('@tauri-apps/api/event');
    const stop = await listen<{ transferId: string; bytes: number }>('kuberniva://file-transfer', ({ payload }) => {
      transfers = transfers.map((transfer) => (transfer.id === payload.transferId ? { ...transfer, bytes: payload.bytes } : transfer));
    });
    if (gone) stop(); else unlisten = stop;
  });
  onDestroy(() => { gone = true; ticket += 1; unlisten?.(); });

  const join = (folder: string, name: string) => `${folder === '/' ? '' : folder}/${name}`;
  const request = (at: string) => ({ ...base, namespace, pod, container: container || null, path: at });

  async function open(next: string, _place = '') {
    const current = ++ticket;
    const target = `/${next.split('/').filter(Boolean).join('/')}`;
    loading = true;
    try {
      const found = await call<Entry[]>('list_pod_files', { request: request(target) });
      if (current !== ticket) return;
      entries = found;
      path = target;
      typed = target;
      error = '';
    } catch (failure) {
      if (current !== ticket) return;
      error = plainError(failure);
      typed = target;
    } finally {
      if (current === ticket) loading = false;
    }
  }

  async function transfer(label: string, total: number, run: (id: string) => Promise<string>) {
    const id = `${Date.now().toString(36)}-${++serial}`;
    transfers = [...transfers, { id, label, bytes: 0, total }];
    try {
      notify(await run(id));
    } catch (failure) {
      notify(`${label} failed: ${plainError(failure)}`);
    } finally {
      transfers = transfers.filter((item) => item.id !== id);
    }
  }

  async function download(entry: Entry) {
    if (!inDesktopApp()) { notify('Downloads are available in the desktop app'); return; }
    const folder = entry.kind === 'folder';
    const { save } = await import('@tauri-apps/plugin-dialog');
    const destination = await save({ defaultPath: folder ? `${entry.name}.tar` : entry.name, title: `Save ${entry.name}` });
    if (!destination) return;
    const from = request(join(path, entry.name));
    await transfer(`Download of ${entry.name}`, folder ? 0 : entry.size, async (transferId) => {
      const { bytes, incomplete } = await call<{ bytes: number; incomplete: string | null }>('download_pod_path', { request: from, folder, destination, transferId });
      return `Saved ${entry.name} · ${byteSize(bytes)}${incomplete ? `. Some of it could not be read: ${incomplete}` : ''}`;
    });
  }

  async function upload() {
    if (!inDesktopApp()) { notify('Uploads are available in the desktop app'); return; }
    const { open: choose, ask } = await import('@tauri-apps/plugin-dialog');
    const chosen = await choose({ multiple: true, title: `Upload to ${path}` });
    const into = request(path);
    for (const source of chosen || []) {
      const name = source.split('/').pop() || source;
      if (entries.some((entry) => entry.name === name) && !await ask(`${name} already exists in ${path}. Replace it?`, { title: 'Replace file', kind: 'warning', okLabel: 'Replace', cancelLabel: 'Skip' })) continue;
      await transfer(`Upload of ${name}`, 0, async (transferId) => {
        const bytes = await call<number>('upload_pod_file', { request: into, source, transferId });
        return `Uploaded ${name} · ${byteSize(bytes)}`;
      });
    }
    if (chosen?.length && path === into.path) await open(path);
  }
</script>

<section class="pod-files" aria-label="Files">
  <div class="pod-files-bar">
    {#if pods.length > 1}<select bind:value={pod} aria-label="Pod">{#each pods as name}<option value={name}>{name}</option>{/each}</select>{/if}
    {#if containers.length > 1}<select bind:value={container} aria-label="Container">{#each containers as name}<option value={name}>{name}</option>{/each}</select>{/if}
    <button type="button" class="log-tool-button" aria-label="Parent folder" title="Parent folder" disabled={path === '/' || loading} on:click={() => open(`/${crumbs.slice(0, -1).join('/')}`)}><ArrowUp size={14} /></button>
    <form on:submit|preventDefault={() => open(typed)}><input bind:value={typed} aria-label="Folder path" spellcheck="false" /></form>
    <button type="button" class="log-tool-button" aria-label="Reload folder" title="Reload" disabled={loading} on:click={() => open(path)}><RefreshCw size={13} class={loading ? 'animate-spin' : ''} /></button>
    <button type="button" class="log-tool-button" disabled={Boolean(error) || !pod} on:click={upload}><Upload size={13} />Upload</button>
  </div>
  {#each transfers as item (item.id)}<div class="pod-files-transfer" role="status"><span>{item.label}</span><b>{byteSize(item.bytes)}{item.total ? ` of ${byteSize(item.total)}` : ''}</b></div>{/each}
  {#if !pod}<p class="pod-files-note">No running Pod to look into.</p>
  {:else if error}<div class="pod-files-note"><p>{error}</p>{#if path !== typed}<button type="button" class="secondary" on:click={() => { typed = path; error = ''; }}>Back to {path}</button>{/if}</div>
  {:else}
    <div class="x-table-scroll pod-files-list">
      <table class="x-table">
        <thead><tr><th>Name</th><th>Size</th><th>Changed</th><th><span class="x-hidden">Actions</span></th></tr></thead>
        <tbody>
          {#each entries as entry (entry.name)}
            <tr>
              <td>{#if entry.kind === 'folder' || entry.kind === 'link'}<button type="button" class="x-cell-link" title={entry.linkTarget ? `Link to ${entry.linkTarget}` : entry.mode} on:click={() => open(join(path, entry.name))}>{#if entry.kind === 'folder'}<Folder size={14} />{:else}<Link size={14} />{/if}{entry.name}</button>{:else}<span class="pod-file-name" title={entry.mode}><File size={14} />{entry.name}</span>{/if}</td>
              <td>{entry.kind === 'file' ? byteSize(entry.size) : ''}</td><td>{entry.modified}</td>
              <td>{#if entry.kind !== 'other'}<button type="button" class="x-icon" aria-label={`Download ${entry.name}`} title={entry.kind === 'folder' ? 'Download as .tar' : 'Download'} on:click={() => download(entry)}><Download size={14} /></button>{/if}</td>
            </tr>
          {:else}<tr><td colspan="4">{loading ? 'Reading…' : 'This folder is empty'}</td></tr>{/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>
