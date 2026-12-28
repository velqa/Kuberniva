<script lang="ts">
  /** EKS, AKS, and GKE clusters read live from the cloud account, without a kubeconfig file. */
  import { onDestroy, onMount } from 'svelte';
  import { Cloud, Copy, LoaderCircle, Plus, RefreshCw } from '@lucide/svelte';
  import { inDesktopApp, plainError, type ClusterCall } from './cluster-call';

  type Provider = 'eks' | 'aks' | 'gke';
  type Account = { id: string; provider: Provider; method: string; label: string };
  type CloudCluster = { name: string; scope: string; scopeId: string; location: string; version: string; status: string; running: boolean; resourceId: string; role: string; roles: string[] };
  type Listing = { clusters: CloudCluster[]; notes: string[]; error: string; loading: boolean; at: number };
  type AwsProfile = { name: string; region: string; kind: string; ssoStartUrl: string; ssoRegion: string };
  type Local = { awsProfiles: AwsProfile[]; awsCli: boolean; azureCli: boolean; googleCli: boolean; googleDefault: boolean };
  type Method = { id: string; label: string };

  export let call: ClusterCall;
  export let notify: (message: string) => void;
  /** Receives the summary of a cluster that was just connected. */
  export let onConnected: (summary: unknown) => Promise<void>;
  export let onCopy: (text: string) => void;

  const PROVIDERS: { id: Provider; name: string; short: string; scope: string }[] = [
    { id: 'eks', name: 'Amazon EKS', short: 'EKS', scope: 'Account' },
    { id: 'aks', name: 'Azure AKS', short: 'AKS', scope: 'Subscription' },
    { id: 'gke', name: 'Google GKE', short: 'GKE', scope: 'Project' },
  ];
  const info = (id: Provider) => PROVIDERS.find((provider) => provider.id === id) || PROVIDERS[0];

  let accounts: Account[] = [];
  let listings: Record<string, Listing> = {};
  let local: Local = { awsProfiles: [], awsCli: false, azureCli: false, googleCli: false, googleDefault: false };
  let search = '';
  let connecting = '';
  let removing = '';
  let timer: number | undefined;
  let gone = false;

  let adding: Provider | null = null;
  let method = '';
  let settings: Record<string, string> = {};
  let working = false;
  let failure = '';
  let prompt: { signInId: string; url: string; code: string } | null = null;
  let attempt = 0;

  $: methods = adding ? methodsFor(adding, local) : [];
  $: total = Object.values(listings).reduce((sum, listing) => sum + listing.clusters.length, 0);
  $: query = search.trim().toLowerCase();

  onMount(async () => {
    try {
      accounts = await call<Account[]>('cloud_accounts', {});
    } catch (error) {
      if (inDesktopApp()) notify(`Could not read cloud accounts: ${plainError(error)}`);
      return;
    }
    accounts.forEach((account) => void load(account));
    timer = window.setInterval(() => { if (!document.hidden) accounts.forEach((account) => void load(account)); }, 60_000);
  });
  onDestroy(() => { gone = true; window.clearInterval(timer); void cancel(); });

  /** Profiles with keys work on their own; the rest are resolved by the AWS CLI. */
  const usableProfiles = (found: Local) => found.awsProfiles.filter((profile) => profile.kind === 'keys' || found.awsCli);

  function methodsFor(provider: Provider, found: Local): Method[] {
    if (provider === 'eks') return [{ id: 'sso', label: 'IAM Identity Center' }, ...(usableProfiles(found).length ? [{ id: 'profile', label: 'AWS profile' }] : [])];
    if (provider === 'aks') return [{ id: 'device', label: 'Microsoft sign-in' }, ...(found.azureCli ? [{ id: 'cli', label: 'Azure CLI' }] : [])];
    return [{ id: 'browser', label: 'Google sign-in' }, ...(found.googleCli ? [{ id: 'cli', label: 'gcloud' }] : []), ...(found.googleDefault ? [{ id: 'default', label: 'Default credentials' }] : [])];
  }

  async function load(account: Account) {
    const before = listings[account.id];
    if (before?.loading) return;
    listings = { ...listings, [account.id]: { ...(before || { clusters: [], notes: [], error: '', at: 0 }), loading: true } };
    try {
      const response = await call<{ clusters: CloudCluster[]; notes: string[] }>('cloud_clusters', { accountId: account.id });
      if (!gone) listings = { ...listings, [account.id]: { ...response, error: '', loading: false, at: Date.now() } };
    } catch (error) {
      if (!gone) listings = { ...listings, [account.id]: { ...(before || { clusters: [], notes: [], at: 0 }), error: plainError(error), loading: false } };
    }
  }

  async function add(provider: Provider) {
    adding = provider;
    settings = provider === 'eks' ? { ssoRegion: 'us-east-1' } : {};
    failure = '';
    prompt = null;
    local = await call<Local>('cloud_local_sources', {}).catch(() => local);
    // Something already set up on this Mac is the shortest way in.
    const ready = methodsFor(provider, local);
    method = (ready[1] || ready[0]).id;
    if (provider !== 'eks') return;
    const signIn = local.awsProfiles.find((profile) => profile.ssoStartUrl);
    if (signIn) settings = { ...settings, startUrl: signIn.ssoStartUrl, ssoRegion: signIn.ssoRegion || 'us-east-1' };
    if (signIn && !local.awsProfiles.some((profile) => profile.kind === 'keys')) method = 'sso';
    settings = { ...settings, profile: usableProfiles(local)[0]?.name || '' };
  }

  async function cancel() {
    attempt += 1;
    const waiting = prompt;
    prompt = null;
    working = false;
    adding = null;
    if (waiting) await call('cloud_cancel_sign_in', { signInId: waiting.signInId }).catch(() => undefined);
  }

  async function connectAccount() {
    if (!adding || working) return;
    const provider = adding;
    const current = ++attempt;
    working = true;
    failure = '';
    const wanted: Record<string, string[]> = { sso: ['startUrl', 'ssoRegion', 'regions'], profile: ['profile', 'regions'], device: ['tenant', 'clientId'], browser: ['clientFile'] };
    const values = Object.fromEntries((wanted[method] || []).map((key) => [key, (settings[key] || '').trim()]).filter(([, value]) => value));
    try {
      let account: Account;
      if (['sso', 'device', 'browser'].includes(method)) {
        const started = await call<{ signInId: string; url: string; code: string }>('cloud_start_sign_in', { provider, settings: values });
        if (current !== attempt) { void call('cloud_cancel_sign_in', { signInId: started.signInId }).catch(() => undefined); return; }
        prompt = started;
        account = await call<Account>('cloud_finish_sign_in', { signInId: started.signInId });
      } else {
        account = await call<Account>('cloud_use_local_sign_in', { provider, method, settings: values });
      }
      if (gone || current !== attempt) return;
      accounts = [...accounts.filter((item) => item.id !== account.id), account];
      adding = null;
      prompt = null;
      void load(account);
    } catch (error) {
      if (current === attempt) { failure = plainError(error); prompt = null; }
    } finally {
      if (current === attempt) working = false;
    }
  }

  async function open(account: Account, cluster: CloudCluster) {
    connecting = `${account.id}|${cluster.resourceId}`;
    try {
      await onConnected(await call('cloud_connect', { accountId: account.id, cluster }));
    } catch (error) {
      notify(`Could not connect to ${cluster.name}: ${plainError(error)}`);
    } finally {
      connecting = '';
    }
  }

  async function remove(account: Account) {
    if (removing !== account.id) { removing = account.id; return; }
    removing = '';
    try {
      await call('cloud_remove_account', { accountId: account.id });
      accounts = accounts.filter((item) => item.id !== account.id);
      const { [account.id]: _removed, ...rest } = listings;
      listings = rest;
    } catch (error) {
      notify(`Could not sign out: ${plainError(error)}`);
    }
  }

  async function chooseClientFile() {
    if (!inDesktopApp()) { notify('The file picker is available in the desktop app'); return; }
    const { open: choose } = await import('@tauri-apps/plugin-dialog');
    const file = await choose({ multiple: false, filters: [{ name: 'OAuth client', extensions: ['json'] }], title: 'Choose the OAuth client file' });
    if (typeof file === 'string') settings = { ...settings, clientFile: file };
  }

  function setRole(account: Account, cluster: CloudCluster, role: string) {
    const listing = listings[account.id];
    listings = { ...listings, [account.id]: { ...listing, clusters: listing.clusters.map((item) => (item === cluster ? { ...item, role } : item)) } };
  }

  /** "CREATE_FAILED" and "Succeeded" both read as words. */
  const statusText = (status: string) => (/^[A-Z_]+$/.test(status) ? status[0] + status.slice(1).toLowerCase().replaceAll('_', ' ') : status);
  const shown = (listing: Listing | undefined, text: string) => (listing?.clusters || []).filter((cluster) => !text || [cluster.name, cluster.scope, cluster.location, cluster.version].some((value) => value.toLowerCase().includes(text)));
</script>

<section class="cloud" aria-label="Cloud clusters">
  <header class="cloud-head">
    <h2>Cloud</h2>
    {#if total > 8}<label class="resource-object-search"><input bind:value={search} placeholder="Filter cloud clusters" aria-label="Filter cloud clusters" spellcheck="false" /></label>{/if}
    <div>{#each PROVIDERS as provider}<button type="button" class="secondary" on:click={() => add(provider.id)}><Plus size={14} />{provider.name}</button>{/each}</div>
  </header>

  {#if !accounts.length}<p class="cloud-empty">Sign in to a cloud account to see its clusters here and open them without a kubeconfig.</p>{/if}

  {#each accounts as account (account.id)}
    {@const listing = listings[account.id]}
    {@const rows = shown(listing, query)}
    <article class="cloud-account">
      <header>
        <b class="cloud-badge">{info(account.provider).short}</b><strong title={account.label}>{account.label}</strong>
        <small>{listing?.loading && !listing.at ? 'Reading clusters…' : listing?.at ? `${listing.clusters.length} ${listing.clusters.length === 1 ? 'cluster' : 'clusters'}` : ''}</small>
        <button type="button" class="x-icon" aria-label={`Refresh ${account.label}`} title="Refresh" disabled={listing?.loading} on:click={() => load(account)}><RefreshCw size={14} class={listing?.loading ? 'animate-spin' : ''} /></button>
        <button type="button" class="x-inline" on:click={() => remove(account)} on:blur={() => (removing = '')}>{removing === account.id ? 'Click again to sign out' : 'Sign out'}</button>
      </header>
      {#if listing?.error}<p class="eso-message">{listing.error} <button type="button" class="x-inline" on:click={() => add(account.provider)}>Sign in again</button></p>{/if}
      {#if rows.length}
        <div class="x-table-scroll"><table class="x-table">
          <thead><tr><th>Cluster</th><th>{info(account.provider).scope}</th><th>Location</th><th>Version</th><th>Status</th><th><span class="x-hidden">Open</span></th></tr></thead>
          <tbody>{#each rows as cluster (`${cluster.resourceId}|${cluster.scopeId}`)}
            <tr>
              <td><strong>{cluster.name}</strong></td>
              <td title={cluster.scopeId}>{cluster.scope || cluster.scopeId}{#if cluster.roles.length > 1}<select class="cloud-role" aria-label={`Role for ${cluster.name}`} value={cluster.role} on:change={(event) => setRole(account, cluster, event.currentTarget.value)}>{#each cluster.roles as role}<option value={role}>{role}</option>{/each}</select>{/if}</td>
              <td>{cluster.location}</td><td>{cluster.version}</td>
              <td><b class="ov-status ov-status-{cluster.running ? 'ok' : 'warn'}">{statusText(cluster.status)}</b></td>
              <td><button type="button" class="secondary" disabled={!cluster.running || Boolean(connecting)} on:click={() => open(account, cluster)}>{connecting === `${account.id}|${cluster.resourceId}` ? 'Opening…' : 'Open'}</button></td>
            </tr>
          {/each}</tbody>
        </table></div>
      {:else if listing?.at && !listing.error}<p class="cloud-empty">{query ? 'No cluster matches.' : 'No clusters in this account.'}</p>{/if}
      {#if listing?.notes.length}<details class="cloud-notes"><summary>{listing.notes.length} {listing.notes.length === 1 ? 'place' : 'places'} could not be read</summary>{#each listing.notes as note}<p>{note}</p>{/each}</details>{/if}
    </article>
  {/each}
</section>

{#if adding}
  <div class="modal-backdrop deletion-backdrop" role="presentation">
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <form class="deletion-modal cloud-dialog" aria-labelledby="cloud-dialog-title" on:submit|preventDefault={connectAccount} on:keydown={(event) => { event.stopPropagation(); if (event.key === 'Escape') void cancel(); }}>
      <h2 id="cloud-dialog-title"><Cloud size={18} />Connect {info(adding).name}</h2>
      {#if prompt}
        <div class="cloud-code" aria-live="polite">
          {#if prompt.code}<p>Enter or confirm this code in your browser, then approve.</p><strong>{prompt.code}</strong>{:else}<p>Finish signing in in your browser.</p>{/if}
          <span><LoaderCircle size={14} class="workspace-loading-spinner" />Waiting for your browser</span>
          <div>{#if prompt.code}<button type="button" class="log-tool-button" on:click={() => onCopy(prompt?.code || '')}><Copy size={13} />Copy code</button>{/if}<button type="button" class="log-tool-button" on:click={() => onCopy(prompt?.url || '')}><Copy size={13} />Copy link</button></div>
        </div>
      {:else}
        {#if methods.length > 1}<div class="segmented-control" role="group" aria-label="How to sign in">{#each methods as item}<button type="button" class:segmented-active={method === item.id} aria-pressed={method === item.id} on:click={() => { method = item.id; failure = ''; }}>{item.label}</button>{/each}</div>{/if}
        {#if method === 'sso'}
          <label>Start URL<input bind:value={settings.startUrl} placeholder="https://my-company.awsapps.com/start" required spellcheck="false" /></label>
          <label>Identity Center region<input bind:value={settings.ssoRegion} placeholder="us-east-1" required spellcheck="false" /></label>
        {:else if method === 'profile'}
          <label>Profile<select bind:value={settings.profile}>{#each usableProfiles(local) as profile}<option value={profile.name}>{profile.name}</option>{/each}</select></label>
        {/if}
        {#if adding === 'eks'}<label>Cluster regions<input bind:value={settings.regions} placeholder="Common regions" spellcheck="false" /><small>Separate several with commas, such as us-east-1, eu-west-1.</small></label>{/if}
        {#if method === 'device'}
          <label>Tenant<input bind:value={settings.tenant} placeholder="Your default tenant" spellcheck="false" /></label>
          <label>App client ID<input bind:value={settings.clientId} placeholder="Azure CLI" spellcheck="false" /><small>Without your own Entra app, Microsoft shows this sign-in as Azure CLI. Some companies block that.</small></label>
        {:else if method === 'browser'}
          <label>OAuth client file<span class="cloud-file"><input bind:value={settings.clientFile} placeholder="client_secret.json" required spellcheck="false" /><button type="button" class="secondary" on:click={chooseClientFile}>Choose</button></span><small>Create a “Desktop app” OAuth client in Google Cloud under APIs &amp; Services → Credentials, then download its JSON.</small></label>
        {:else if method === 'cli' || method === 'default'}<p class="cloud-empty">Uses the sign-in {method === 'cli' ? `${adding === 'aks' ? 'az' : 'gcloud'} already has` : 'saved by gcloud'} on this Mac.</p>{/if}
      {/if}
      {#if failure}<p class="eso-message">{failure}</p>{/if}
      <footer><button type="button" class="secondary" on:click={cancel}>Cancel</button>{#if !prompt}<button type="submit" class="primary" disabled={working}>{working ? 'Connecting…' : ['sso', 'device', 'browser'].includes(method) ? 'Sign in' : 'Connect'}</button>{/if}</footer>
    </form>
  </div>
{/if}
