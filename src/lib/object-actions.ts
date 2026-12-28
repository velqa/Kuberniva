export type ObjectAction = {
  id: 'restart' | 'scale' | 'run-now' | 'suspend' | 'resume' | 'cordon' | 'uncordon' | 'sync' | 'force-delete';
  label: string;
  title: string;
  detail: string;
  /** Shown in red and asked about with a red button. */
  danger?: boolean;
  /** Harmless and reversible, so it runs without asking. */
  instant?: boolean;
  done: string;
};
type Permissions = { canPatch: boolean; canDelete: boolean };
type Manifest = Record<string, unknown> | null;

const spec = (manifest: Manifest) => (manifest?.spec || {}) as Record<string, unknown>;

/** What can be done to this object right now, given its state and the person's access. */
export function objectActions(kind: string, group: string, name: string, manifest: Manifest, permissions: Permissions): ObjectAction[] {
  const actions: ObjectAction[] = [];
  if (permissions.canPatch) {
    if (group === 'apps' && ['Deployment', 'StatefulSet', 'DaemonSet'].includes(kind)) {
      actions.push({ id: 'restart', label: 'Restart', title: `Restart ${name}?`, detail: 'Pods are replaced step by step, following the rollout settings.', done: `Restarting ${name}` });
    }
    if (['Deployment', 'StatefulSet', 'ReplicaSet'].includes(kind) && group === 'apps') {
      actions.push({ id: 'scale', label: 'Scale…', title: `Scale ${name}`, detail: 'How many Pods should run?', done: `Scaling ${name}` });
    }
    if (kind === 'CronJob') {
      actions.push({ id: 'run-now', label: 'Run now', title: `Run ${name} now?`, detail: 'A Job starts right away from its template. The schedule does not change.', done: `Started ${name}` });
    }
    if ((kind === 'CronJob' || kind === 'Job') && group === 'batch') {
      const suspended = spec(manifest).suspend === true;
      const finished = kind === 'Job' && Boolean((manifest?.status as Record<string, unknown> | undefined)?.completionTime);
      if (suspended) actions.push({ id: 'resume', label: 'Resume', title: '', detail: '', instant: true, done: `Resumed ${name}` });
      else if (!finished) actions.push({ id: 'suspend', label: 'Suspend', title: `Suspend ${name}?`, detail: kind === 'CronJob' ? 'No new Jobs start until you resume it. A running Job keeps going.' : 'Its running Pods are stopped until you resume it.', done: `Suspended ${name}` });
    }
    if (kind === 'Node' && !group) {
      if (spec(manifest).unschedulable === true) actions.push({ id: 'uncordon', label: 'Allow new Pods', title: '', detail: '', instant: true, done: `${name} accepts new Pods` });
      else actions.push({ id: 'cordon', label: 'Stop new Pods (cordon)', title: `Stop new Pods on ${name}?`, detail: 'Pods already on this node keep running.', done: `${name} takes no new Pods` });
    }
    if (group === 'external-secrets.io' && ['ExternalSecret', 'PushSecret', 'ClusterExternalSecret'].includes(kind)) {
      actions.push({ id: 'sync', label: 'Sync now', title: '', detail: '', instant: true, done: `Syncing ${name}` });
    }
  }
  if (kind === 'Pod' && !group && permissions.canDelete) {
    actions.push({ id: 'force-delete', label: 'Force delete…', title: `Force delete ${name}?`, detail: 'The Pod is removed without waiting for it to stop. Its containers may keep running on an unreachable node, which can corrupt data if a StatefulSet starts a replacement.', danger: true, done: `Force deleted ${name}` });
  }
  return actions;
}
