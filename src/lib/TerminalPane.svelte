<script lang="ts">
  import { cliTabLabel, type CliTab } from './cli-tabs';

  let { tab, history, starters, onDraft, onRun, onStop, onClear }: {
    tab: CliTab; history: string[]; starters: string[];
    onDraft: (value: string) => void; onRun: (command: string) => void; onStop: () => void; onClear: () => void;
  } = $props();

  // Strict comparison here keeps other terminals still while one of them prints.
  const lines = $derived(tab.lines);
  const running = $derived(Boolean(tab.runId));
  const draft = $derived(tab.draft);
  let viewport: HTMLPreElement | undefined = $state();
  let input: HTMLTextAreaElement | undefined = $state();
  let historyIndex = -1;
  let historyDraft = '';
  let followOutput = true;

  $effect(() => {
    void lines;
    if (followOutput && viewport) viewport.scrollTop = viewport.scrollHeight;
  });

  $effect(() => {
    void draft;
    if (!input) return;
    input.style.height = 'auto';
    const height = Math.max(29, input.scrollHeight);
    input.style.height = `${Math.min(height, 104)}px`;
    input.style.overflowY = height > 104 ? 'auto' : 'hidden';
  });

  function run(command: string) {
    historyIndex = -1;
    followOutput = true;
    onRun(command);
    input?.focus();
  }

  function recall(direction: 1 | -1) {
    if (!history.length) return;
    if (historyIndex === -1) historyDraft = draft;
    historyIndex = Math.min(history.length - 1, Math.max(-1, historyIndex + direction));
    const value = historyIndex === -1 ? historyDraft : history[historyIndex];
    onDraft(value);
    requestAnimationFrame(() => input?.setSelectionRange(value.length, value.length));
  }

  function keydown(event: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) {
    const { value, selectionStart, selectionEnd } = event.currentTarget;
    const key = event.key.toLowerCase();
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      run(draft);
    } else if (event.ctrlKey && key === 'c' && running && selectionStart === selectionEnd) {
      event.preventDefault();
      onStop();
    } else if ((event.ctrlKey || event.metaKey) && key === 'l') {
      event.preventDefault();
      onClear();
    } else if (event.key === 'ArrowUp' && !value.slice(0, selectionStart).includes('\n')) {
      event.preventDefault();
      recall(1);
    } else if (event.key === 'ArrowDown' && historyIndex !== -1 && !value.slice(selectionEnd).includes('\n')) {
      event.preventDefault();
      recall(-1);
    }
  }
</script>

<div class="cli-pane">
  <pre bind:this={viewport} class="cli-drawer-output" aria-live="polite" aria-label={`${cliTabLabel(tab)} output`} onscroll={() => { if (viewport) followOutput = viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight < 48; }}>{#each lines as line}<span class="cli-line cli-line-{line.stream}">{line.text}{'\n'}</span>{/each}</pre>
  {#if !lines.length}<div class="cli-starters" aria-label="Suggested commands">{#each starters as starter}<button type="button" onclick={() => run(starter)}>{starter}</button>{/each}</div>{/if}
  <form class="cli-drawer-command" onsubmit={(event) => { event.preventDefault(); run(draft); }}>
    <span>$</span>
    <textarea bind:this={input} data-cli-input={tab.id} value={draft} oninput={(event) => onDraft(event.currentTarget.value)} onkeydown={keydown} rows="1" aria-label={`Command for ${cliTabLabel(tab)}`} placeholder={running ? 'Running… Ctrl+C to stop' : 'kubectl get pods'} spellcheck="false" autocapitalize="off" autocomplete="off"></textarea>
    {#if running}<button type="button" class="cli-stop" aria-label="Stop command" title="Stop · Ctrl+C" onclick={onStop}>■</button>{:else}<button type="submit" aria-label="Run command" title="Run · Shift+Enter adds a line">↵</button>{/if}
  </form>
</div>
