<script lang="ts">
  /** One ExternalSecret, or one store, in the details pane. */
  import { ArrowRight, RefreshCw, RotateCw } from '@lucide/svelte';
  import { canRestart, nextRefresh, outdatedPods, providerLabel, stateLabel, stateTone, type EsoOverview, type EsoSecret, type EsoUser } from './external-secrets';
  import { relativeTime } from './time-ago';

  export let overview: EsoOverview;
  export let kind: string;
  export let name: string;
  export let namespace = '';
  export let now = Date.now();
  export let busy: Set<string> = new Set();
  export let canSync = false;
  export let onOpen: (kind: string, name: string, namespace: string) => void;
  export let onSync: (secret: EsoSecret) => void;
  export let onRestart: (user: EsoUser, namespace: string) => void;

  $: secret = kind === 'ExternalSecret' ? overview.secrets.find((item) => item.name === name && item.namespace === namespace) : undefined;
  $: store = kind.endsWith('SecretStore') ? overview.stores.find((item) => item.kind === kind && item.name === name && item.namespace === namespace) : undefined;
  $: stored = store ? overview.secrets.filter((item) => item.storeKind === kind && item.storeName === name && (!store?.namespace || item.namespace === store.namespace)) : [];
  const refreshText = (interval: string) => (/^\d/.test(interval) ? `every ${interval.replace(/(?<=\D)0[ms]/g, '')}` : interval);
  $: old = secret ? outdatedPods(secret) : 0;
</script>

{#if secret}
  <section class="workload-detail-card eso-detail" aria-label="Sync">
    <div class="workload-detail-card-heading">
      <strong><b class="ov-status ov-status-{stateTone(secret.state)}">{stateLabel(secret.state)}</b></strong>
      {#if canSync}<button type="button" class="secondary" disabled={busy.has(`sync ${secret.namespace}/${secret.name}`)} on:click={() => secret && onSync(secret)}><RefreshCw size={13} />Sync now</button>{/if}
    </div>
    {#if secret.state !== 'synced' && (secret.message || secret.storeMessage)}<p class="eso-message">{secret.storeState === 'failed' ? `The store is not working: ${secret.storeMessage}` : secret.message}</p>{/if}
    <dl class="x-facts">
      <div><dt>Writes Secret</dt><dd><button type="button" class="ref-link" on:click={() => secret && onOpen('Secret', secret.target, secret.namespace)}><span>{secret.target}</span><ArrowRight size={12} /></button></dd></div>
      <div><dt>From</dt><dd>{#if secret.storeName}<button type="button" class="ref-link" on:click={() => secret && onOpen(secret.storeKind, secret.storeName, secret.storeKind === 'SecretStore' ? secret.namespace : '')}><i class="ov-dot ov-dot-{secret.storeState === 'ready' ? 'ok' : secret.storeState === 'failed' ? 'bad' : 'none'}"></i><span>{secret.storeName}</span><ArrowRight size={12} /></button> <small>{providerLabel(secret.provider)}</small>{:else}{providerLabel(secret.provider) || 'Several sources'}{/if}</dd></div>
      <div><dt>Refreshed</dt><dd>{relativeTime(secret.refreshedAt, now)}</dd></div>
      <div><dt>Next refresh</dt><dd>{secret.nextRefreshAt ? nextRefresh(secret, now) : ''} <small>{refreshText(secret.refreshInterval)}</small></dd></div>
      <div><dt>Value last changed</dt><dd>{relativeTime(secret.changedAt, now)}</dd></div>
      <div><dt>If this is deleted</dt><dd>{secret.creationPolicy === 'Owner' ? 'The Secret is deleted too' : 'The Secret stays'}</dd></div>
    </dl>
  </section>

  <section class="workload-detail-card eso-detail" aria-label="Keys">
    <div class="workload-detail-card-heading"><strong>Keys</strong><b>{secret.keys.length}</b></div>
    <table class="x-table x-table-plain"><thead><tr><th>In the Secret</th><th>From</th></tr></thead><tbody>
      {#each secret.keys as key}<tr><td><code>{key.secretKey || 'all of its keys'}</code></td><td><code>{key.remoteKey}{key.property ? ` · ${key.property}` : ''}</code></td></tr>{/each}
    </tbody></table>
  </section>

  <section class="workload-detail-card eso-detail" aria-label="Used by">
    <div class="workload-detail-card-heading"><strong>Used by</strong><b>{secret.users.length}</b></div>
    {#if old}<p class="eso-message eso-message-warn">{old} {old === 1 ? 'Pod' : 'Pods'} started before the value changed and still {old === 1 ? 'uses' : 'use'} the old one.</p>{/if}
    {#each secret.users as user}
      <div class="eso-user"><div><button type="button" class="ref-link" on:click={() => secret && onOpen(user.kind, user.name, secret.namespace)}><span>{user.name}</span><ArrowRight size={12} /></button><small>{user.kind} · {user.pods} {user.pods === 1 ? 'Pod' : 'Pods'} · {user.uses.join(' and ')}</small></div>{#if user.outdatedPods && canRestart(user.kind)}<button type="button" class="secondary" disabled={busy.has(`restart ${secret.namespace}/${user.name}`)} on:click={() => secret && onRestart(user, secret.namespace)}><RotateCw size={13} />Restart</button>{/if}</div>
    {:else}<p>No running Pod uses this Secret.</p>{/each}
  </section>
{:else if store}
  <section class="workload-detail-card eso-detail" aria-label="Store">
    <div class="workload-detail-card-heading"><strong><b class="ov-status ov-status-{store.state === 'ready' ? 'ok' : store.state === 'failed' ? 'bad' : 'none'}">{store.state === 'ready' ? 'Working' : store.state === 'failed' ? 'Not working' : 'Not checked yet'}</b></strong><small>{providerLabel(store.provider)}</small></div>
    {#if store.state === 'failed'}<p class="eso-message">{store.message || store.reason}</p>{/if}
  </section>
  <section class="workload-detail-card eso-detail" aria-label="Secrets from this store">
    <div class="workload-detail-card-heading"><strong>Secrets from this store</strong><b>{stored.length}</b></div>
    {#each stored as item (`${item.namespace}/${item.name}`)}<div class="eso-user"><div><button type="button" class="ref-link" on:click={() => onOpen('ExternalSecret', item.name, item.namespace)}><span>{item.name}</span><ArrowRight size={12} /></button><small>{item.namespace}</small></div><b class="ov-status ov-status-{stateTone(item.state)}">{stateLabel(item.state)}</b></div>{:else}<p>No ExternalSecret uses this store.</p>{/each}
  </section>
{/if}
