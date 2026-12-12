<script lang="ts">
  /**
   * A YAML code editor: a line-number gutter, syntax colors, the current line highlighted,
   * search matches marked, Tab to indent, and Enter that keeps (or deepens) indentation.
   * A transparent textarea sits exactly over the highlighted text, so editing is native
   * (undo, selection, copy and paste) while the colors stay in step.
   */
  import { tick } from 'svelte';
  import { highlightYamlLine, nextLineIndent } from './yaml-tokens';

  export let value = '';
  export let readonly = false;
  export let search = '';
  export let label = 'YAML';
  /** Called with the new text after every edit (for parents that do not bind value). */
  export let onChange: ((value: string) => void) | undefined = undefined;
  /** Hide the status bar (for small, embedded editors). */
  export let status = true;

  let textarea: HTMLTextAreaElement;
  let scrollTop = 0;
  let scrollLeft = 0;
  let caretLine = -1;

  $: lines = value.split('\n');
  $: needle = search.trim().toLowerCase();
  $: hitLines = needle ? lines.reduce((count, line) => count + (line.toLowerCase().includes(needle) ? 1 : 0), 0) : 0;
  $: gutterWidth = `${Math.max(3, String(lines.length).length) + 2}ch`;

  function syncScroll() {
    scrollTop = textarea.scrollTop;
    scrollLeft = textarea.scrollLeft;
  }

  function trackCaret() {
    if (!textarea || document.activeElement !== textarea) return;
    caretLine = value.slice(0, textarea.selectionStart).split('\n').length - 1;
  }

  async function replaceSelection(text: string, caretOffset = text.length) {
    const start = textarea.selectionStart;
    const end = textarea.selectionEnd;
    // execCommand keeps the browser's undo history; fall back to a direct edit.
    textarea.focus();
    if (!document.execCommand('insertText', false, text)) {
      value = value.slice(0, start) + text + value.slice(end);
      onChange?.(value);
      await tick();
    }
    textarea.selectionStart = textarea.selectionEnd = start + caretOffset;
    trackCaret();
  }

  function onKeydown(event: KeyboardEvent) {
    if (readonly) return;
    if (event.key === 'Tab') {
      event.preventDefault();
      const start = textarea.selectionStart;
      const end = textarea.selectionEnd;
      const lineStart = value.lastIndexOf('\n', start - 1) + 1;
      if (start === end && !event.shiftKey) {
        void replaceSelection('  ');
        return;
      }
      // Indent or outdent every selected line by two spaces.
      const block = value.slice(lineStart, end);
      const changed = event.shiftKey ? block.replace(/^ {1,2}/gm, '') : block.replace(/^/gm, '  ');
      textarea.selectionStart = lineStart;
      textarea.selectionEnd = end;
      document.execCommand('insertText', false, changed);
      textarea.selectionStart = lineStart;
      textarea.selectionEnd = lineStart + changed.length;
    } else if (event.key === 'Enter' && !event.metaKey && !event.ctrlKey) {
      event.preventDefault();
      const start = textarea.selectionStart;
      const lineStart = value.lastIndexOf('\n', start - 1) + 1;
      void replaceSelection(`\n${nextLineIndent(value.slice(lineStart, start))}`);
    }
  }

  /** Scrolls the first search match into view. */
  export function revealMatch() {
    if (!needle || !textarea) return;
    const index = lines.findIndex((line) => line.toLowerCase().includes(needle));
    if (index < 0) return;
    const lineHeight = parseFloat(getComputedStyle(textarea).lineHeight) || 20;
    textarea.scrollTop = Math.max(0, index * lineHeight - textarea.clientHeight / 3);
    syncScroll();
  }
</script>

<div class:code-editor-readonly={readonly} class="code-editor" style:--code-gutter={gutterWidth}>
  <div class="code-gutter" aria-hidden="true">
    <div style:transform={`translateY(${-scrollTop}px)`}>
      {#each lines as _, index}<span class:code-gutter-current={index === caretLine}>{index + 1}</span>{/each}
    </div>
  </div>
  <div class="code-body">
    <pre class="code-highlight" aria-hidden="true" style:transform={`translate(${-scrollLeft}px, ${-scrollTop}px)`}>{#each lines as line, index}<span class:code-line-current={index === caretLine} class:code-line-hit={Boolean(needle) && line.toLowerCase().includes(needle)} class="code-line">{#each highlightYamlLine(line, search) as piece}{#if piece.match}<mark class="yaml-{piece.kind}">{piece.text}</mark>{:else}<span class="yaml-{piece.kind}">{piece.text}</span>{/if}{/each}{'\n'}</span>{/each}</pre>
    <textarea
      bind:this={textarea}
      bind:value
      {readonly}
      aria-label={label}
      spellcheck="false"
      autocapitalize="off"
      autocomplete="off"
      wrap="off"
      on:scroll={syncScroll}
      on:input={() => onChange?.(value)}
      on:keydown={onKeydown}
      on:keyup={trackCaret}
      on:click={trackCaret}
      on:focus={trackCaret}
      on:select={trackCaret}
      on:blur={() => (caretLine = -1)}
    ></textarea>
  </div>
  {#if status}<div class="code-status" aria-live="polite">
    <span>{lines.length} {lines.length === 1 ? 'line' : 'lines'}</span>
    {#if caretLine >= 0}<span>Ln {caretLine + 1}</span>{/if}
    {#if needle}<span class:code-status-none={!hitLines}>{hitLines} matching {hitLines === 1 ? 'line' : 'lines'}</span>{/if}
    <span class="code-status-mode">{readonly ? 'Read only' : 'Editing · Tab indents, ⇧Tab outdents'}</span>
  </div>{/if}
</div>

<style>
  .code-editor {
    --code-font: "JetBrains Mono Variable", ui-monospace, SFMono-Regular, monospace;
    --code-size: 12.5px;
    --code-line: 20px;
    --code-pad: 14px;
    position: relative;
    display: grid;
    grid-template-columns: var(--code-gutter) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr) auto;
    min-height: 0;
    flex: 1 1 auto;
    overflow: hidden;
    border: 1px solid var(--ui-border, #333);
    border-radius: 10px;
    background: var(--code-bg, #16181b);
    color: #e6e8eb;
    font-family: var(--code-font);
    font-size: var(--code-size);
  }
  .code-gutter {
    overflow: hidden;
    padding: var(--code-pad) 0;
    border-right: 1px solid rgba(255, 255, 255, .07);
    background: rgba(255, 255, 255, .02);
    color: #6d737c;
    text-align: right;
    user-select: none;
  }
  .code-gutter span { display: block; height: var(--code-line); padding-right: 12px; line-height: var(--code-line); font-variant-numeric: tabular-nums; }
  .code-gutter span.code-gutter-current { color: #e6e8eb; }
  .code-body { position: relative; min-width: 0; overflow: hidden; }
  .code-highlight, textarea {
    margin: 0;
    padding: var(--code-pad) 18px var(--code-pad) 14px;
    border: 0;
    font: inherit;
    font-size: var(--code-size);
    line-height: var(--code-line);
    letter-spacing: 0;
    tab-size: 2;
    white-space: pre;
    font-variant-ligatures: none;
  }
  .code-highlight { position: absolute; inset: 0 auto auto 0; min-width: 100%; pointer-events: none; }
  .code-line { display: block; height: var(--code-line); margin: 0 -18px 0 -14px; padding: 0 18px 0 14px; }
  .code-line-current { background: rgba(255, 255, 255, .05); }
  .code-line-hit { background: rgba(250, 199, 117, .09); }
  mark { border-radius: 3px; color: inherit; background: rgba(250, 199, 117, .45); }
  textarea {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: auto;
    resize: none;
    outline: none;
    color: transparent;
    background: transparent;
    caret-color: #ffffff;
  }
  textarea::selection { color: transparent; background: rgba(120, 160, 255, .35); }
  .code-editor-readonly textarea { cursor: text; }
  .code-status { grid-column: 1 / -1; display: flex; gap: 16px; padding: 6px 12px; border-top: 1px solid rgba(255, 255, 255, .07); color: #8f959e; font-family: "Inter Variable", system-ui, sans-serif; font-size: 11.5px; }
  .code-status-mode { margin-left: auto; }
  .code-status-none { color: #ff8a7e; }
  :global(.yaml-key) { color: #7cc4fa; }
  :global(.yaml-string) { color: #b9e28c; }
  :global(.yaml-number) { color: #f4b860; }
  :global(.yaml-bool), :global(.yaml-null) { color: #e88bd7; }
  :global(.yaml-comment) { color: #6d737c; font-style: italic; }
  :global(.yaml-anchor), :global(.yaml-block) { color: #c9a8ff; }
  :global(.yaml-dash), :global(.yaml-punct), :global(.yaml-doc) { color: #8f959e; }
</style>
