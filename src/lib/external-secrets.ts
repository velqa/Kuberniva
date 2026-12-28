import { relativeTime } from './time-ago.ts';

export type EsoUser = { kind: string; name: string; pod: string; pods: number; uses: string[]; outdatedPods: number };
export type EsoSecret = {
  name: string; namespace: string; state: 'synced' | 'failed' | 'late' | 'pending'; reason: string; message: string; target: string; creationPolicy: string;
  storeKind: string; storeName: string; storeState: '' | 'ready' | 'failed'; storeMessage: string; provider: string;
  refreshInterval: string; refreshedAt: string | null; nextRefreshAt: string | null; changedAt: string | null;
  keys: { secretKey: string; remoteKey: string; property: string }[]; users: EsoUser[];
};
export type EsoStore = { kind: string; name: string; namespace: string; state: '' | 'ready' | 'failed'; reason: string; message: string; provider: string; usedBy: number };
export type EsoOverview = {
  operator: { name: string; namespace: string; ready: number; desired: number; version: string } | null;
  secrets: EsoSecret[]; stores: EsoStore[];
  others: { kind: string; name: string; namespace: string; state: '' | 'ready' | 'failed'; message: string }[];
  notes: string[];
};
export type EsoFilter = 'all' | 'attention' | 'outdated';
export type EsoProblem = { secret: EsoSecret; title: string; detail: string; fix: 'sync' | 'store' };

export const ESO_GROUP = 'external-secrets.io';
export const ESO_AREA = 'External Secrets';

const PROVIDERS: Record<string, string> = {
  aws: 'AWS', azurekv: 'Azure Key Vault', gcpsm: 'Google Secret Manager', vault: 'HashiCorp Vault', kubernetes: 'Kubernetes', onepassword: '1Password', onepasswordSDK: '1Password',
  doppler: 'Doppler', gitlab: 'GitLab', github: 'GitHub', akeyless: 'Akeyless', infisical: 'Infisical', bitwardensecretsmanager: 'Bitwarden', conjur: 'CyberArk Conjur',
  ibm: 'IBM Cloud', oracle: 'Oracle Vault', webhook: 'Webhook', fake: 'Test values', keepersecurity: 'Keeper', delinea: 'Delinea', scaleway: 'Scaleway', pulumi: 'Pulumi ESC', generator: 'Generated',
};

export const providerLabel = (provider: string) => PROVIDERS[provider] || provider;
export const stateLabel = (state: EsoSecret['state']) => ({ synced: 'Synced', failed: 'Failing', late: 'Not refreshing', pending: 'Waiting' })[state];
export const stateTone = (state: EsoSecret['state']) => ({ synced: 'ok', failed: 'bad', late: 'warn', pending: 'none' })[state];
export const outdatedPods = (secret: EsoSecret) => secret.users.reduce((sum, user) => sum + user.outdatedPods, 0);
export const canRestart = (kind: string) => ['Deployment', 'StatefulSet', 'DaemonSet'].includes(kind);

/** What is wrong and where to fix it: a broken store explains every secret that uses it. */
export function esoProblems(overview: EsoOverview): EsoProblem[] {
  return overview.secrets.flatMap((secret): EsoProblem[] => {
    if (secret.state !== 'failed' && secret.state !== 'late') return [];
    if (secret.storeState === 'failed') {
      return [{ secret, title: `Its store ${secret.storeName} is not working`, detail: secret.storeMessage || secret.message, fix: 'store' }];
    }
    if (secret.state === 'late') return [{ secret, title: 'It stopped refreshing', detail: `It should refresh every ${secret.refreshInterval}.`, fix: 'sync' }];
    return [{ secret, title: 'It could not sync', detail: secret.message || secret.reason, fix: 'sync' }];
  });
}

export function filterSecrets(secrets: EsoSecret[], filter: EsoFilter, search: string) {
  const query = search.trim().toLowerCase();
  return secrets.filter((secret) => {
    if (filter === 'attention' && secret.state !== 'failed' && secret.state !== 'late') return false;
    if (filter === 'outdated' && !outdatedPods(secret)) return false;
    return !query || [secret.name, secret.namespace, secret.target, secret.storeName, providerLabel(secret.provider), ...secret.keys.map((key) => key.remoteKey)].some((value) => value.toLowerCase().includes(query));
  });
}

/** The ExternalSecret that writes a Secret, if one does. */
export const syncedFrom = (overview: EsoOverview | null, namespace: string, name: string) =>
  overview?.secrets.find((secret) => secret.target === name && secret.namespace === namespace && secret.creationPolicy !== 'None') || null;

export function nextRefresh(secret: EsoSecret, now = Date.now()) {
  if (!secret.nextRefreshAt) return secret.state === 'failed' ? 'retrying' : secret.refreshInterval;
  return Date.parse(secret.nextRefreshAt) < now - 60_000 ? 'overdue' : relativeTime(secret.nextRefreshAt, now);
}
