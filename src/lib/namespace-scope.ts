/**
 * The namespaces a cluster view covers, kept as one string so it can key caches and be saved:
 * "all namespaces", one name, or several names sorted and joined with commas.
 */
export const ALL_NAMESPACES = 'all namespaces';

/** The chosen names; empty when the whole cluster is shown. */
export function namespaceNames(scope: string): string[] {
  return scope === ALL_NAMESPACES ? [] : scope.split(',').filter(Boolean);
}

export function namespaceScope(names: string[]): string {
  return [...new Set(names)].sort().join(',') || ALL_NAMESPACES;
}

/** Adds or removes one namespace. Removing the last one shows the whole cluster again. */
export function toggleNamespace(scope: string, name: string): string {
  const names = namespaceNames(scope);
  return namespaceScope(names.includes(name) ? names.filter((entry) => entry !== name) : [...names, name]);
}

/** The namespace when exactly one is chosen, otherwise ''. */
export function singleNamespace(scope: string): string {
  const names = namespaceNames(scope);
  return names.length === 1 ? names[0] : '';
}

export function inNamespaceScope(scope: string, name: string | undefined): boolean {
  return scope === ALL_NAMESPACES || !name || namespaceNames(scope).includes(name);
}

export function namespaceLabel(scope: string): string {
  const names = namespaceNames(scope);
  if (!names.length) return 'All namespaces';
  return names.length < 3 ? names.join(', ') : `${names.length} namespaces`;
}

type Decision = { key: string; allowed: boolean; denied: boolean; reason?: string; evaluationError?: string };

/** One answer for a list that spans namespaces: allowed only when every one of them allows it. */
export function combineAccess(key: string, parts: { namespace: string; decision?: Decision }[]): Decision {
  const failed = parts.find(({ decision }) => !decision || decision.evaluationError);
  if (failed) return { key, allowed: false, denied: false, evaluationError: failed.decision?.evaluationError || 'Access could not be checked' };
  const refused = parts.filter(({ decision }) => !decision?.allowed).map(({ namespace }) => namespace);
  return { key, allowed: !refused.length, denied: refused.length > 0, reason: refused.length ? `Not allowed in ${refused.join(', ')}` : undefined };
}
