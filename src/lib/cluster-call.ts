/** Runs one backend command. Components take this, so previews can answer from fixtures. */
export type ClusterCall = <T>(command: string, args: Record<string, unknown>) => Promise<T>;
export type ClusterBase = { kubeconfigPath: string | null; context: string };

export const plainError = (error: unknown) => String(error).replace(/^(\w*Error:\s*)+/, '');

export const inDesktopApp = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
