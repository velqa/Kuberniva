<script lang="ts">
  /** The External Secrets page: what is failing and why, and which Pods still run with old values. */
  import { CircleCheck, RefreshCw, RotateCw, Search } from '@lucide/svelte';
  import { canRestart, esoProblems, filterSecrets, nextRefresh, outdatedPods, providerLabel, stateLabel, stateTone, type EsoFilter, type EsoOverview, type EsoSecret, type EsoUser } from './external-secrets';
  import { relativeTime } from './time-ago';

  export let overview: EsoOverview | null = null;
  export let loading = false;
  export let error = '';
  export let now = Date.now();
  /** Keys of actions that are running, such as "sync shop/db". */
  export let busy: Set<string> = new Set();
  export let showNamespace = true;
  export let onOpen: (kind: string, name: string, namespace: string) => void;
  export let onSync: (secret: EsoSecret) => void;
  export let onRestart: (user: EsoUser, namespace: string) => void;
  export let onReload: () => void;

  let filter: EsoFilter = 'all';
  let search = '';

  $: problems = overview ? esoProblems(overview) : [];
  $: outdated = overview ? overview.secrets.filter((secret) => outdatedPods(secret) > 0) : [];
  $: brokenStores = overview ? overview.stores.filter((store) => store.state === 'failed') : [];
  $: visible = overview ? filterSecrets(overview.secrets, filter, search) : [];
  $: operator = overview?.operator;
  $: healthy = overview !== null && overview.secrets.length > 0 && !problems.length && !outdated.length;
</script>

<div class="eso-page">
  {#if error && !overview}
    <div class="eso-empty"><strong>External Secrets could not be read</strong><p>{error}</p><button type="button" class="secondary" on:click={onReload}>Try again</button></div>
  {:else if !overview}
    <div class="eso-empty"><p>Reading External Secrets…</p></div>
  {:else}
    <header class="eso-head">
      <div>
        <h2>External Secrets</h2>
        <p>
          {#if operator}<i class="ov-dot ov-dot-{operator.ready >= operator.desired ? 'ok' : 'bad'}"></i>Operator {operator.ready >= operator.desired ? 'running' : `not ready, ${operator.ready} of ${operator.desired} Pods`}{operator.version ? ` · ${operator.version}` : ''}{:else}Operator status is not visible to your identity{/if}
        </p>
      </div>
      <button type="button" class="secondary" disabled={loading} on:click={onReload}><RefreshCw size={14} class={loading ? 'animate-spin' : ''} />Refresh</button>
    </header>

    {#if error}<p class="eso-note eso-note-bad">Showing the last result. {error}</p>{/if}
    {#each overview.notes as note}<p class="eso-note">{note}</p>{/each}
    {#if healthy}<p class="eso-all-good"><CircleCheck size={16} />Every secret is in sync and in use with its current value.</p>{/if}

    {#if problems.length}
      <section class="eso-section" aria-label="Failing secrets">
        <h3>Failing<b>{problems.length}</b></h3>
        <div class="eso-list">
          {#each problems as { secret, title, detail, fix } (`${secret.namespace}/${secret.name}`)}
            <article class="eso-problem eso-problem-{stateTone(secret.state)}">
              <div>
                <button type="button" class="ref-link" on:click={() => onOpen('ExternalSecret', secret.name, secret.namespace)}><strong>{secret.name}</strong></button>
                <small>{secret.namespace}{secret.refreshedAt ? ` · last refresh ${relativeTime(secret.refreshedAt, now)}` : ''}</small>
                <p><b>{title}.</b> {detail}</p>
              </div>
              {#if fix === 'store'}<button type="button" class="secondary" on:click={() => onOpen(secret.storeKind, secret.storeName, secret.namespace)}>Open store</button>
              {:else}<button type="button" class="secondary" disabled={busy.has(`sync ${secret.namespace}/${secret.name}`)} on:click={() => onSync(secret)}><RefreshCw size={13} />Sync now</button>{/if}
            </article>
          {/each}
        </div>
      </section>
    {/if}

    {#if outdated.length}
      <section class="eso-section" aria-label="Pods using old values">
        <h3>Running with an old value<b>{outdated.length}</b></h3>
        <p class="eso-section-note">These Pods started before the secret changed and only read it at startup. Restart them to pick up the new value.</p>
        <div class="eso-list">
          {#each outdated as secret (`${secret.namespace}/${secret.name}`)}
            {#each secret.users.filter((user) => user.outdatedPods) as user}
              <article class="eso-problem eso-problem-warn">
                <div>
                  <button type="button" class="ref-link" on:click={() => onOpen(user.kind, user.name, secret.namespace)}><strong>{user.name}</strong></button>
                  <small>{user.kind} · {secret.namespace}</small>
                  <p>{user.outdatedPods} of {user.pods} {user.pods === 1 ? 'Pod' : 'Pods'} still {user.outdatedPods === 1 ? 'uses' : 'use'} the old <b>{secret.target}</b>, changed {relativeTime(secret.changedAt, now)}.</p>
                </div>
                {#if canRestart(user.kind)}<button type="button" class="secondary" disabled={busy.has(`restart ${secret.namespace}/${user.name}`)} on:click={() => onRestart(user, secret.namespace)}><RotateCw size={13} />Restart</button>{/if}
              </article>
            {/each}
          {/each}
        </div>
      </section>
    {/if}

    <section class="eso-section" aria-label="All external secrets">
      <div class="eso-table-tools">
        <h3>Secrets<b>{overview.secrets.length}</b></h3>
        <div class="segmented-control" role="group" aria-label="Show">
          {#each [['all', 'All'], ['attention', 'Failing'], ['outdated', 'Old values']] as [id, label]}<button type="button" class:segmented-active={filter === id} aria-pressed={filter === id} on:click={() => (filter = id as EsoFilter)}>{label}</button>{/each}
        </div>
        <label class="resource-object-search"><Search size={13} /><input bind:value={search} placeholder="Filter by name or source" aria-label="Filter external secrets" spellcheck="false" /></label>
      </div>
      {#if visible.length}
        <div class="x-table-scroll">
          <table class="x-table">
            <thead><tr><th>Status</th><th>Secret</th>{#if showNamespace}<th>Namespace</th>{/if}<th>From</th><th>Refreshed</th><th>Next</th><th>Used by</th></tr></thead>
            <tbody>
              {#each visible as secret (`${secret.namespace}/${secret.name}`)}
                <tr on:click={() => onOpen('ExternalSecret', secret.name, secret.namespace)}>
                  <td><b class="ov-status ov-status-{stateTone(secret.state)}">{stateLabel(secret.state)}</b></td>
                  <td><button type="button" class="x-cell-link" on:click|stopPropagation={() => onOpen('ExternalSecret', secret.name, secret.namespace)}>{secret.target}</button></td>
                  {#if showNamespace}<td>{secret.namespace}</td>{/if}
                  <td title={secret.storeName}>{providerLabel(secret.provider) || secret.storeName || '—'}</td>
                  <td>{relativeTime(secret.refreshedAt, now)}</td>
                  <td>{nextRefresh(secret, now)}</td>
                  <td title={secret.users.map((user) => `${user.kind} ${user.name}`).join('\n')}>{secret.users.length ? secret.users.slice(0, 2).map((user) => user.name).join(', ') + (secret.users.length > 2 ? ` +${secret.users.length - 2}` : '') : 'Nothing running'}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {:else}<p class="eso-section-note">{overview.secrets.length ? 'No secret matches.' : 'There are no ExternalSecrets here yet.'}</p>{/if}
    </section>

    {#if overview.stores.length}
      <section class="eso-section" aria-label="Stores">
        <h3>Stores<b>{overview.stores.length}</b>{#if brokenStores.length}<em>{brokenStores.length} not working</em>{/if}</h3>
        <div class="eso-stores">
          {#each overview.stores as store (`${store.kind}/${store.namespace}/${store.name}`)}
            <button type="button" title={store.message} on:click={() => onOpen(store.kind, store.name, store.namespace)}>
              <span><i class="ov-dot ov-dot-{store.state === 'ready' ? 'ok' : store.state === 'failed' ? 'bad' : 'none'}"></i><strong>{store.name}</strong></span>
              <small>{providerLabel(store.provider)} · {store.namespace || 'whole cluster'}</small>
              <small>{store.state === 'failed' ? 'Not working' : `${store.usedBy} ${store.usedBy === 1 ? 'secret' : 'secrets'}`}</small>
            </button>
          {/each}
        </div>
      </section>
    {/if}

    {#if overview.others.length}
      <section class="eso-section" aria-label="Push and cluster secrets">
        <h3>Pushed and cluster-wide<b>{overview.others.length}</b></h3>
        <div class="eso-stores">
          {#each overview.others as other (`${other.kind}/${other.namespace}/${other.name}`)}
            <button type="button" title={other.message} on:click={() => onOpen(other.kind, other.name, other.namespace)}>
              <span><i class="ov-dot ov-dot-{other.state === 'ready' ? 'ok' : other.state === 'failed' ? 'bad' : 'none'}"></i><strong>{other.name}</strong></span>
              <small>{other.kind}{other.namespace ? ` · ${other.namespace}` : ''}</small>
              {#if other.state === 'failed'}<small>{other.message}</small>{/if}
            </button>
          {/each}
        </div>
      </section>
    {/if}
  {/if}
</div>
