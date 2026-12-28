<script lang="ts">
  /** Creates or updates objects from YAML, checked by the cluster before anything changes. */
  import { onMount } from 'svelte';
  import { ArrowRight, Check, CircleAlert, FileText } from '@lucide/svelte';
  import CodeEditor from './CodeEditor.svelte';
  import { plainError, type ClusterBase, type ClusterCall } from './cluster-call';

  type Result = { kind: string; group: string; name: string; namespace: string | null; exists: boolean; conflict?: boolean; error: string | null };

  export let call: ClusterCall;
  export let base: ClusterBase;
  export let namespace: string;
  export let onClose: () => void;
  export let onApplied: () => void;
  export let onOpen: (result: Result) => void;

  const templates: Record<string, string> = {
    Deployment: `apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: my-app\nspec:\n  replicas: 1\n  selector:\n    matchLabels:\n      app: my-app\n  template:\n    metadata:\n      labels:\n        app: my-app\n    spec:\n      containers:\n        - name: my-app\n          image: nginx:1.29\n          ports:\n            - containerPort: 80\n`,
    Service: `apiVersion: v1\nkind: Service\nmetadata:\n  name: my-app\nspec:\n  selector:\n    app: my-app\n  ports:\n    - port: 80\n      targetPort: 80\n`,
    ConfigMap: `apiVersion: v1\nkind: ConfigMap\nmetadata:\n  name: my-config\ndata:\n  key: value\n`,
    CronJob: `apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: my-job\nspec:\n  schedule: "0 3 * * *"\n  jobTemplate:\n    spec:\n      template:\n        spec:\n          restartPolicy: Never\n          containers:\n            - name: my-job\n              image: busybox:1.37\n              command: ["sh", "-c", "date"]\n`,
    ExternalSecret: `apiVersion: external-secrets.io/v1\nkind: ExternalSecret\nmetadata:\n  name: my-secret\nspec:\n  refreshInterval: 1h\n  secretStoreRef:\n    kind: ClusterSecretStore\n    name: my-store\n  target:\n    name: my-secret\n  data:\n    - secretKey: password\n      remoteRef:\n        key: path/in/store\n        property: password\n`,
  };

  let yaml = '';
  /** The exact text the cluster accepted; any edit needs a new check. */
  let checked = '';
  let results: Result[] = [];
  let applied = false;
  /** Set after a person agrees to change fields another tool manages. */
  let force = false;
  let working = false;
  let error = '';
  let dialog: HTMLElement;

  $: ready = Boolean(yaml.trim()) && checked === yaml && results.length > 0 && results.every((result) => !result.error);
  $: if (yaml !== checked && !working) { results = []; applied = false; force = false; error = ''; }

  $: conflicts = results.filter((result) => result.conflict);
  $: canOverwrite = conflicts.length > 0 && results.every((result) => !result.error || result.conflict);

  onMount(() => dialog.querySelector('textarea')?.focus());

  async function run(dryRun: boolean) {
    if (working || !yaml.trim()) return;
    working = true;
    error = '';
    const text = yaml;
    try {
      const response = await call<Result[]>('apply_manifests', { request: { ...base, namespace, yaml: text, dryRun, force } });
      results = response;
      checked = text;
      applied = !dryRun;
      if (applied) onApplied();
    } catch (failure) {
      results = [];
      checked = text;
      error = plainError(failure);
    } finally {
      working = false;
    }
  }

  function overwrite() {
    force = true;
    void run(true);
  }

  async function openFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (file) yaml = await file.text();
    input.value = '';
  }

  function onKeydown(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.key === 'Escape' && !working) onClose();
    else if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') void run(!ready);
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events a11y_no_noninteractive_element_interactions -->
<div class="modal-backdrop create-yaml-backdrop" role="presentation">
  <div bind:this={dialog} class="deletion-modal create-yaml" role="dialog" aria-modal="true" aria-labelledby="create-yaml-title" tabindex="-1" on:keydown={onKeydown}>
    <header>
      <div><h2 id="create-yaml-title">Create from YAML</h2><p>In {base.context} · {namespace} unless the YAML names another namespace</p></div>
      <button type="button" class="x-icon" aria-label="Close" title="Close · Esc" disabled={working} on:click={onClose}>×</button>
    </header>
    <div class="create-yaml-start"><span>Start with</span>{#each Object.keys(templates) as name}<button type="button" class="log-tool-button" on:click={() => (yaml = templates[name])}>{name}</button>{/each}<label class="log-tool-button"><FileText size={13} />Open file<input type="file" accept=".yaml,.yml,.json" on:change={openFile} /></label></div>
    <div class="create-yaml-editor"><CodeEditor bind:value={yaml} label="YAML to create" /></div>
    {#if error}<p class="eso-message">{error}</p>{/if}
    {#if results.length}
      <ul class="create-yaml-results" aria-live="polite">
        {#each results as result}<li class:create-yaml-bad={result.error}>{#if result.error}<CircleAlert size={14} />{:else}<Check size={14} />{/if}<span><strong>{result.kind} {result.name}</strong>{#if result.namespace}<small>{result.namespace}</small>{/if}{#if result.error}<em>{result.error}</em>{/if}</span>{#if applied && !result.error}<button type="button" class="ref-link" on:click={() => onOpen(result)}>Open<ArrowRight size={12} /></button>{:else if !result.error}<b>{result.exists ? 'Will be updated' : 'Will be created'}</b>{/if}</li>{/each}
      </ul>
    {/if}
    {#if canOverwrite}<p class="create-yaml-conflict">Another tool, such as kubectl or Helm, set these fields. If you overwrite them, it may change them back later.</p>{/if}
    <footer>
      <button type="button" class="secondary" disabled={working} on:click={onClose}>{applied ? 'Done' : 'Cancel'}</button>
      {#if canOverwrite}<button type="button" class="primary" disabled={working} on:click={overwrite}>Overwrite fields</button>{:else if !applied}<button type="button" class="primary" disabled={working || !yaml.trim()} title="⌘↩" on:click={() => run(!ready)}>{working ? (ready ? 'Applying…' : 'Checking…') : !ready ? 'Check' : results.every((result) => !result.exists) ? 'Create' : 'Apply'}</button>{/if}
    </footer>
  </div>
</div>
