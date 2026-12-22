<script lang="ts">
  /**
   * The YAML view of one object, shown inside its details pane. Text is editable straight
   * away; problems are pointed out while typing, changes can be reviewed, and ⌘S saves.
   */
  import { ChevronDown, ChevronUp, CircleAlert, Copy, LoaderCircle, Search } from '@lucide/svelte';
  import CodeEditor from './CodeEditor.svelte';
  import { checkYaml, diffLines, diffRows, yamlSections, type YamlIdentity } from './yaml-doc';

  export let value = '';
  export let original = '';
  export let identity: YamlIdentity;
  export let loading = false;
  export let saving = false;
  export let canUpdate = false;
  /** Why the last save failed; shown until the next attempt. */
  export let error = '';
  /** The edits were restored from an earlier visit to this object. */
  export let restored = false;
  export let hasManaged = false;
  export let showManaged = false;
  export let onSave: () => void;
  export let onReload: () => void;
  export let onToggleManaged: () => void;
  export let onCopy: () => void;

  let editor: CodeEditor | undefined;
  let searchInput: HTMLInputElement | undefined;
  let search = '';
  let hits = 0;
  let hit = 0;
  let reviewing = false;

  $: dirty = !loading && value !== original;
  $: problem = dirty ? checkYaml(value, identity) : null;
  $: diff = dirty ? diffLines(original, value) : [];
  $: added = diff.filter((line) => line.type === 'add').length;
  $: removed = diff.filter((line) => line.type === 'del').length;
  $: changedLines = new Set(diff.flatMap((line) => (line.type === 'add' && line.after !== undefined ? [line.after] : [])));
  $: sections = yamlSections(value);
  $: if (!dirty) reviewing = false;
  $: conflict = /conflict|has been modified|\b409\b/i.test(error);
  $: canSave = dirty && canUpdate && !saving && !problem;

  function save() {
    if (canSave) onSave();
  }

  function goTo(line: number) {
    reviewing = false;
    setTimeout(() => editor?.goToLine(line));
  }

  function onKeydown(event: KeyboardEvent) {
    if (!(event.metaKey || event.ctrlKey) || event.altKey) return;
    const key = event.key.toLowerCase();
    if (key === 's') {
      event.preventDefault();
      save();
    } else if (key === 'f') {
      event.preventDefault();
      reviewing = false;
      searchInput?.focus();
      searchInput?.select();
    }
  }

  function onSearchKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter') {
      event.preventDefault();
      editor?.stepMatch(event.shiftKey ? -1 : 1);
    } else if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      search = '';
      editor?.focusEditor();
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="yaml-panel" on:keydown={onKeydown}>
  {#if loading}
    <div class="drawer-state"><i></i>Loading YAML…</div>
  {:else}
    <div class="yaml-bar">
      <div class="yaml-search" role="search">
        <Search size={14} />
        <input bind:this={searchInput} bind:value={search} placeholder="Find in YAML" aria-label="Find in YAML" title="Find · ⌘F" spellcheck="false" on:keydown={onSearchKeydown} />
        {#if search.trim()}
          <span>{hits ? `${hit + 1}/${hits}` : 'None'}</span>
          <button type="button" aria-label="Previous match" title="Previous · ⇧↩" disabled={!hits} on:click={() => editor?.stepMatch(-1)}><ChevronUp size={14} /></button>
          <button type="button" aria-label="Next match" title="Next · ↩" disabled={!hits} on:click={() => editor?.stepMatch(1)}><ChevronDown size={14} /></button>
        {/if}
      </div>
      {#if hasManaged}<label class="yaml-managed" title={dirty ? 'Save or discard your changes first' : 'Bookkeeping the API server keeps about who set each field'}><input type="checkbox" checked={showManaged} disabled={dirty || saving} on:change={onToggleManaged} />Managed fields</label>{/if}
      <button type="button" class="yaml-tool" on:click={onCopy}><Copy size={14} />Copy</button>
    </div>
    {#if !reviewing && sections.length > 1}
      <nav class="yaml-sections" aria-label="Jump to section">{#each sections as section (section.line)}<button type="button" on:click={() => goTo(section.line)}>{section.name}</button>{/each}</nav>
    {/if}
    {#if error}
      <div class="yaml-notice yaml-notice-bad" role="alert"><CircleAlert size={15} /><span>{conflict ? 'This object changed on the cluster after you opened it. Reload to get the latest version; copy your edits first if you need them.' : `Not saved: ${error}`}</span>{#if conflict}<button type="button" on:click={onReload}>Reload</button>{/if}</div>
    {:else if restored && dirty}
      <div class="yaml-notice" role="status"><CircleAlert size={15} /><span>Your unsaved edits are still here.</span></div>
    {/if}
    {#if reviewing}
      <div class="yaml-diff" role="region" aria-label="Your changes">
        {#each diffRows(diff) as row}
          {#if row.type === 'gap'}<div class="yaml-diff-gap">{row.count} unchanged {row.count === 1 ? 'line' : 'lines'}</div>
          {:else}<div class="yaml-diff-row yaml-diff-{row.type}"><i>{(row.after ?? row.before ?? 0) + 1}</i><b>{row.type === 'add' ? '+' : row.type === 'del' ? '−' : ''}</b><code>{row.text || ' '}</code></div>{/if}
        {/each}
      </div>
    {:else}
      <CodeEditor bind:this={editor} bind:value bind:hits bind:hit readonly={!canUpdate || saving} {search} {changedLines} problemLine={problem?.line ?? -1} label={`${identity.name} YAML`} status={false} />
    {/if}
    <footer class="yaml-foot">
      {#if problem}
        <button type="button" class="yaml-problem" title="Go to the problem" on:click={() => problem && goTo(problem.line)}><CircleAlert size={14} /><b>Line {problem.line + 1}</b><span>{problem.message}</span></button>
      {:else if dirty}
        <span class="yaml-counts"><b class="yaml-added">+{added}</b><b class="yaml-removed">−{removed}</b></span>
      {:else}
        <span class="yaml-hint">{canUpdate ? 'Click anywhere to edit' : 'Read only: your identity cannot update this object'}</span>
      {/if}
      <div>
        {#if dirty}
          <button type="button" class="secondary" aria-pressed={reviewing} on:click={() => (reviewing = !reviewing)}>{reviewing ? 'Back to editor' : 'Review changes'}</button>
          <button type="button" class="secondary" disabled={saving} on:click={() => (value = original)}>Discard</button>
          <button type="button" class="primary" title="Save · ⌘S" disabled={!canSave} on:click={save}>{#if saving}<LoaderCircle size={14} class="workspace-loading-spinner" />Saving…{:else}Save{/if}</button>
        {/if}
      </div>
    </footer>
  {/if}
</div>
