/** Terminals of the built-in CLI. Each belongs to a cluster and runs its own command. */
export type CliLine = { stream: 'stdout' | 'stderr' | 'prompt' | 'meta'; text: string };
export type CliTab = {
  id: string; clusterId: string; number: number; lines: CliLine[];
  runId: string | null; startedAt: number; draft: string; lastCommand: string;
};
export type CliDrawer = { open: boolean; expanded: boolean; split: boolean; activeId: string };

export const closedDrawer: CliDrawer = { open: false, expanded: false, split: false, activeId: '' };
const MAX_LINES = 5000;

export function newCliTab(tabs: CliTab[], clusterId: string, id: string): CliTab {
  const used = new Set(tabs.filter((tab) => tab.clusterId === clusterId).map((tab) => tab.number));
  let number = 1;
  while (used.has(number)) number += 1;
  return { id, clusterId, number, lines: [], runId: null, startedAt: 0, draft: '', lastCommand: '' };
}

export const cliTabLabel = (tab: CliTab) => tab.lastCommand || `Terminal ${tab.number}`;

export function updateCliTab(tabs: CliTab[], id: string, changes: Partial<CliTab>): CliTab[] {
  return tabs.map((tab) => tab.id === id ? { ...tab, ...changes } : tab);
}

/** Adds output to the terminal that started this run; output of closed terminals is dropped. */
export function appendRunOutput(tabs: CliTab[], runId: string, lines: CliLine[], ended = false): CliTab[] {
  return tabs.map((tab) => tab.runId === runId
    ? { ...tab, lines: tab.lines.concat(lines).slice(-MAX_LINES), runId: ended ? null : runId }
    : tab);
}

/** The terminal to show after closing `id`: its right neighbour, else the left one. */
export function neighbourTab(tabs: CliTab[], id: string): string {
  const index = tabs.findIndex((tab) => tab.id === id);
  return (tabs[index + 1] ?? tabs[index - 1])?.id ?? '';
}
