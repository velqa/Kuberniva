<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import { tweened } from 'svelte/motion';
  import { cubicOut } from 'svelte/easing';
  import { LiveResourceStore, panePercent, type RowChange } from './lib/live-resources';
  import { KeyedFeedStore, newestEvents, type FeedChange } from './lib/live-feed';
  import { layoutGraph, type GraphInput } from './lib/argo-graph';
  import { analyzeGraph, healthRank, isProblem, matchesFilter } from './lib/argo-health';
  import { layoutTopology, PROBLEM_HEALTH, type Topology, type TopologyNode } from './lib/topology';
  import { redactSecret, summarizeObject } from './lib/object-summary';
  import { columnTracks, columnsRightOf, measureColumns, trackMinimum } from './lib/column-tracks';
  import { groupLogLines, highlightMatches, prettyJson } from './lib/log-format';
  import CodeEditor from './lib/CodeEditor.svelte';
  import { clusterSet as ocmClusterSet, managedCluster, manifestWork as ocmManifestWork, ocmTone, placement as ocmPlacement, policy as ocmPolicy, type OcmCluster } from './lib/ocm';
  import { columnFromDrag, dragResize, leftColumnWidths, percentOfContainer, widthFromDrag } from './lib/drag-resize';
  import { admissionPolicyView, isAdmissionPolicyKind, tokenizeCel, type CelEntry } from './lib/admission-policy';
  import { argoApplication, argoApplicationSet, argoProject, argoTone, isForbidden, resourcesByKind, summarizeArgo, type ArgoApp, type ArgoAppSet, type ArgoProject, type ArgoResource } from './lib/argocd';
  import { conditions as gatewayConditions, gatewayAddresses, gatewayListeners, routeHostnames, routeParents, routeRules, routesAttachedToGateway, routesTargetingService, type RouteSummary } from './lib/gateway-api';
  import { cpuLabel, memoryLabel, percentLabel, resourceQuantityLabel } from './lib/quantity';
  import { matchesSearch, searchTokens } from './lib/object-search';
  import { parseReleaseNotes, type Inline } from './lib/release-notes';
  import { readDeadlineMs, resumeAction, usesInteractiveAuth, withRequestDeadline } from './lib/request-recovery';
  import { Bell, Blocks, Boxes, Check, ChevronDown, ChevronRight, Command, Container, Copy, Database, Download, FileText, GitBranch, Ghost, HardDrive, Heart, HeartCrack, Pause, CircleCheck, CircleArrowUp, CircleQuestionMark, Undo2, Ban, Clock, ArrowLeft, Zap, Package, Network as NetworkIcon, Globe, KeyRound, LayoutDashboard, LoaderCircle, Moon, Network, RefreshCw, Search, ScrollText, Server, Settings2, Shield, ShieldCheck, Star, Sun, Terminal, WifiOff, Workflow, Waypoints, ArrowLeftRight, Plus, Trash2, Maximize2, Minimize2, LayoutGrid, Folder, ClipboardPaste, SlidersHorizontal, ArrowRight, ChevronUp, X, PanelLeftClose, PanelLeftOpen, Columns2 } from '@lucide/svelte';
  import { kindInfo } from './lib/kind-info';
  import YamlPanel from './lib/YamlPanel.svelte';
  import CloudClusters from './lib/CloudClusters.svelte';
  import CreateYaml from './lib/CreateYaml.svelte';
  import ExternalSecretDetail from './lib/ExternalSecretDetail.svelte';
  import ExternalSecrets from './lib/ExternalSecrets.svelte';
  import MetricsHistory from './lib/MetricsHistory.svelte';
  import PodFiles from './lib/PodFiles.svelte';
  import WorkloadLogs from './lib/WorkloadLogs.svelte';
  import TerminalPane from './lib/TerminalPane.svelte';
  import { plainError } from './lib/cluster-call';
  import { appendRunOutput, cliTabLabel, closedDrawer, neighbourTab, newCliTab, updateCliTab, type CliDrawer, type CliLine, type CliTab } from './lib/cli-tabs';
  import { combineAccess, inNamespaceScope, namespaceLabel, namespaceNames, namespaceScope, singleNamespace, toggleNamespace } from './lib/namespace-scope';
  import { ESO_AREA, ESO_GROUP, syncedFrom, type EsoOverview, type EsoSecret, type EsoUser } from './lib/external-secrets';
  import { objectActions, type ObjectAction } from './lib/object-actions';
  import { hasManagedFields, hideManagedFields } from './lib/yaml-doc';
  import { objectReferences, type ObjectReference } from './lib/references';
  import { emptyHistory, move as moveHistory, placeAt, visit, type NavHistory } from './lib/nav-history';

  type View = 'Clusters' | 'Favorites' | 'Overview' | 'Topology' | 'Events' | 'Argo CD' | 'Helm' | 'OCM' | 'Resources' | 'Workloads' | 'Explore' | 'Logs' | 'Settings';
  type ThemeMode = 'light' | 'dark';
  type NodeDetailTab = 'Overview' | 'Allocation' | 'Network' | 'Health' | 'Metadata';
  type ResourceCategory = 'Workloads' | 'Configuration' | 'Access Control' | 'Network' | 'Gateway APIs' | 'Admission Policies' | 'Storage' | 'Cluster' | 'Custom Resources';
  type ResourceDescriptor = { group: string; version: string; apiVersion: string; kind: string; plural: string; namespaced: boolean; category: ResourceCategory; custom: boolean; crd: boolean };
  type AccessReviewCheck = { key: string; group: string; version: string; resource: string; verb: string; namespace?: string; name?: string; subresource?: string };
  type AccessReviewDecision = { key: string; allowed: boolean; denied: boolean; reason?: string; evaluationError?: string };
  type ResourcePermissionSet = { resolved: boolean; canList: boolean; canWatch: boolean; canGet: boolean; canCreate: boolean; canUpdate: boolean; canPatch: boolean; canDelete: boolean; canViewLogs: boolean; canExec: boolean };
  type ClusterCatalog = { context: string; namespaces: string[]; resources: ResourceDescriptor[] };
  type ResourceObject = {
    name: string;
    namespace?: string;
    uid?: string;
    resourceVersion?: string;
    createdAt?: string;
    status?: string;
    readyContainers?: number;
    totalContainers?: number;
    restarts?: number;
    cpuUsage?: string;
    memoryUsage?: string;
    nodeName?: string;
    /** Server-printed column values, aligned with the list's TableColumn definitions. */
    cells?: string[];
  };
  type PodPort = { container: string; name?: string; port: number; protocol: string };
  type PodLogResponse = { lines: string[]; containers: string[]; selectedContainer?: string; ports: PodPort[] };
  type PodRuntime = { containers: string[]; ports: PodPort[] };
  type PodExecResponse = { stdout: string; stderr: string; exitCode?: number | null };
  type TerminalAccess = 'shell' | 'direct' | 'debug';
  type DebugContainerInfo = { name: string; image: string; target?: string | null; running: boolean; waitingReason?: string | null };
  type ContainerShellInfo = { shell?: string | null; debugContainers: DebugContainerInfo[] };
  type OpeningLogsTarget = { key: string; label: string };
  type LogTarget = { pod: string; namespace: string };
  type CertificateInfo = { expiresAt: string; daysRemaining: number; expired: boolean };
  type ResourceDetail = { manifest: Record<string, unknown>; yaml: string; certificate?: CertificateInfo };
  type EditorEntry = { key: string; value: string };
  type NodeProperty = { key: string; value: string };
  type NodeAddress = { type: string; address: string };
  type NodeCondition = { type: string; status: string; reason?: string; message?: string; lastHeartbeatTime?: string; lastTransitionTime?: string };
  type NodeTaint = { key: string; value?: string; effect: string; timeAdded?: string };
  type NodeOverview = { name: string; ready: boolean; roles: string[]; labels: NodeProperty[]; annotations: NodeProperty[]; addresses: NodeAddress[]; conditions: NodeCondition[]; taints: NodeTaint[]; architecture?: string; operatingSystem?: string; osImage?: string; kernelVersion?: string; kubeletVersion?: string; containerRuntimeVersion?: string; podCidrs: string[]; providerId?: string; unschedulable: boolean; uid?: string; creationTimestamp?: string; capacity: NodeProperty[]; allocatable: NodeProperty[]; cpuCapacity?: string; memoryCapacity?: string; cpuUsage?: string; memoryUsage?: string; cpuUsagePercent?: number; memoryUsagePercent?: number };
  type ClusterTotals = { cpuCapacity?: string; memoryCapacity?: string; storageCapacity?: string; cpuUsage?: string; memoryUsage?: string; cpuUsagePercent?: number; memoryUsagePercent?: number; metricNodes: number };
  type NetworkFact = { label: string; value: string; tone: 'neutral' | 'primary' | 'external' };
  type ClusterOverview = { nodes: NodeOverview[]; totals: ClusterTotals; metricsAvailable: boolean; observedAt: string; metricsSampledAt?: string; metricsWindowSeconds?: number; metricsIntervalSeconds?: number };
  type ClusterEvent = { name: string; namespace?: string; eventType: string; reason?: string; message?: string; involvedKind?: string; involvedName?: string; action?: string; count?: number; source?: string; firstObserved?: string; lastObserved?: string };
  type KubeContext = { name: string; cluster: string; namespace: string; authMethod: string; current: boolean; sourcePath?: string };
  type KubeconfigSummary = { contexts: KubeContext[]; currentContext?: string };
  type KubeconfigInputMode = 'file' | 'folder' | 'paste';
  type Cluster = { id: string; name: string; provider: string; status: string; tone: string; authMethod?: string; namespace?: string; kubeconfigPath?: string; sourceId?: string };
  type GlobalSearchResult = { type: 'resource' | 'object'; resource: ResourceDescriptor; object?: ResourceObject; title: string; detail: string };
  type UpdateState = 'idle' | 'checking' | 'current' | 'available' | 'downloading' | 'ready' | 'error';
  type PendingUpdate = { version: string; body?: string; date?: string; downloadAndInstall: (onEvent?: (event: { event: string; data?: { contentLength?: number; chunkLength?: number } }) => void) => Promise<void> };
  type CliOutputEvent = { runId: string; chunks: { stream: 'stdout' | 'stderr'; text: string }[] };
  type CliExitEvent = { runId: string; exitCode?: number | null; success: boolean; cancelled: boolean; error?: string | null };
  type TableColumn = { name: string; type: string; priority: number };
  type ResourceSnapshot = { items: ResourceObject[]; resourceVersion: string; columns?: TableColumn[] };
  type ResourceWatchSignal = { watchId: string; sequence: number; action: string; changes?: RowChange<ResourceObject>[]; items?: ResourceObject[]; resourceVersion?: string; error?: string; columns?: TableColumn[] };
  type ResourceWatchStatus = 'idle' | 'connecting' | 'connected' | 'reconnecting' | 'error';
  type LiveDataStatus = 'loading' | 'live' | 'loaded' | 'stale' | 'paused' | 'unavailable';
  type LiveRefreshContext = { clusterId: string; view: View; dataKey: string };
  type ClusterSession = { namespace: string; selectedCategory: ResourceCategory | 'All resources'; resourceSearch: string; workloadResource: ResourceDescriptor | null; workloadObjects: ResourceObject[]; workloadSearch: string; clusterOverview: ClusterOverview | null };
  type PersistedWorkspace = { version: 7; sourceConfigured: boolean; kubeconfigPath: string; kubeconfigPaths: string[]; clusters: Cluster[]; sidebarWidth?: number; sidebarHidden?: boolean; clusterNamespaces?: Record<string, string>; favoriteClusterIds?: string[]; favoriteClusterNames?: Record<string, string>; theme?: ThemeMode };
  type DeletionTarget =
    | { type: 'resource'; resource: ResourceDescriptor; object: ResourceObject; clusterId: string; cluster: string; kubeconfigPath?: string; namespaceScope: string; view: 'Resources' | 'Workloads' }
    | { type: 'bulk-resource'; resource: ResourceDescriptor; objects: ResourceObject[]; namespaceScope: string; clusterId: string; cluster: string; kubeconfigPath?: string; view: 'Resources' | 'Workloads' }
    | { type: 'cluster'; cluster: Cluster };

  let activeView: View = 'Overview';
  let activeCluster = 'No cluster connected';
  let search = '';
  let namespace = 'all namespaces';
  let namespaceOpen = false;
  /** What the open menu shows checked; applied shortly after the last click. */
  let namespaceDraft = namespace;
  let namespaceApplyTimer: ReturnType<typeof window.setTimeout> | undefined;
  $: namespaceDraft = namespace;
  $: namespaceChoices = [...new Set([...catalog.namespaces, ...namespaceNames(namespace)])].sort();
  $: severalNamespaces = !singleNamespace(namespace);
  let clusterPickerOpen = false;
  let commandOpen = false;
  let commandQuery = '';
  let globalSearchResults: GlobalSearchResult[] = [];
  let kubeconfigOpen = false;
  let kubeconfigInputMode: KubeconfigInputMode = 'file';
  let kubeconfigPath = '';
  let pastedKubeconfig = '';
  let kubeconfigSources: string[] = [];
  let sourceConfigured = false;
  let restoringWorkspace = true;
  let resourceSearch = '';
  let selectedCategory: ResourceCategory | 'All resources' = 'All resources';
  let sidebarWorkloadMenuOpen = false;
  let sidebarResourceMenuOpen = false;
  let sidebarTypeActivePanel: 'workload' | 'resource' = 'workload';
  let sidebarResourceSearch = '';
  let resourceDirectorySearch = '';
  // The sidebar tree is the primary way to reach API kinds, as in Lens.
  // The one sidebar area whose types are listed under it.
  let sidebarOpenArea = '';
  let esoNavOpen = false;
  let sidebarFollowKey = '';
  /** The sidebar area that was opened without choosing one of its types yet. */
  let areaHome = '';
  let recentResourceKeys: string[] = [];
  let sidebarResourceCategory: ResourceCategory | 'All resources' = 'All resources';
  let theme: ThemeMode = 'light';
  let uiScale = 1;
  let loadingCatalog = false;
  let selectedResource: ResourceDescriptor | null = null;
  let resourceObjects: ResourceObject[] = [];
  let selectedResourceObjectKeys: string[] = [];
  let selectedResourceObjects: ResourceObject[] = [];
  let allResourceObjectsSelected = false;
  let resourceObjectsSelectionPartial = false;
  let selectedWorkloadObjectKeys: string[] = [];
  let selectedWorkloadObjects: ResourceObject[] = [];
  let allWorkloadObjectsSelected = false;
  let workloadObjectsSelectionPartial = false;
  let loadingObjects = false;
  let resourceRequestGeneration = 0;
  let relatedPods: ResourceObject[] | null = null;
  let loadingRelatedPods = false;
  let logTarget: LogTarget | null = null;
  let logPods: ResourceObject[] = [];
  let logPorts: PodPort[] = [];
  let logScopeLabel = '';
  /** The Pods of the workload whose logs are open, for reading them all together. */
  let logWorkloadPods: ResourceObject[] = [];
  let logAllPods = false;
  let logPrevious = false;
  let createYamlOpen = false;
  let actionTarget: { action: ObjectAction; resource: ResourceDescriptor; object: ResourceObject; replicas: string; error: string; running: boolean } | null = null;
  let esoOverview: EsoOverview | null = null;
  let esoScope = '';
  let esoLoading = false;
  let esoError = '';
  let esoTicket = 0;
  let esoTimer: number | undefined;
  let esoBusy = new Set<string>();
  let logLines: string[] = [];
  let logSearch = '';
  let logSinceTime = '';
  let logContainers: string[] = [];
  let selectedLogContainer: string | undefined;
  let loadingLogs = false;
  let openingLogsTarget: OpeningLogsTarget | null = null;
  let logViewport: HTMLPreElement | undefined;
  let logRefreshTimer: ReturnType<typeof window.setInterval> | undefined;
  type LogStreamStatus = 'off' | 'live' | 'reconnecting' | 'ended';
  type LogStreamSignal = { streamId: string; lines: string[]; status: 'live' | 'reconnecting' | 'ended'; message?: string };
  let logStreamId = '';
  let logStreamSerial = 0;
  let logStreamStatus: LogStreamStatus = 'off';
  let logStreamUnlisten: (() => void) | undefined;
  let logCopyResetTimer: ReturnType<typeof window.setTimeout> | undefined;
  let logsCopied = false;
  let downloadingLogs = false;
  let logRequestGeneration = 0;
  let logWorkspaceGeneration = 0;
  let workloadDetailMode: 'overview' | 'terminal' | 'logs' | 'files' = 'overview';
  let terminalPods: ResourceObject[] = [];
  let terminalTarget: LogTarget | null = null;
  let terminalContainers: string[] = [];
  let terminalPorts: PodPort[] = [];
  let selectedTerminalContainer = '';
  let terminalCommand = 'id && uname -a';
  let terminalOutput = '';
  let loadingTerminalPods = false;
  let loadingTerminalRuntime = false;
  let runningTerminalCommand = false;
  // Distroless and air-gapped images often ship no shell: detect one, or run the
  // binary directly, or attach an ephemeral debug container from a trusted image.
  const debugImageStorageKey = 'kuberniva.debugImage';
  let terminalAccess: TerminalAccess = 'shell';
  let terminalShell: string | null = null;
  let inspectingShell = false;
  let terminalShellChecked = false;
  let terminalDebugContainers: DebugContainerInfo[] = [];
  let activeDebugContainer: DebugContainerInfo | null = null;
  let debugShell: string | null = null;
  let startingDebugContainer = false;
  let debugImage = loadDebugImage();
  let shellInspectGeneration = 0;
  let appVersion = '';
  let updateState: UpdateState = 'idle';
  let updateError = '';
  let updateProgress: number | null = null;
  let pendingUpdate: PendingUpdate | null = null;
  let updateCheckedAt = '';
  let updateCheckTimer: ReturnType<typeof window.setTimeout> | undefined;
  // The terminal docks under the page; its height is dragged from the top edge and remembered.
  const cliHeightKey = 'kuberniva.cli-height.v1';
  let cliHeight = (() => { try { return Number(window.localStorage.getItem(cliHeightKey)) || 300; } catch { return 300; } })();

  function resizeCli(event: PointerEvent) {
    const drawer = (event.currentTarget as HTMLElement).closest('.cli-drawer') as HTMLElement | null;
    const shell = drawer?.parentElement;
    if (!drawer || !shell || event.button !== 0) return;
    event.preventDefault();
    setCliDrawer({ expanded: false });
    const scale = drawer.getBoundingClientRect().height / drawer.offsetHeight || 1;
    const start = { y: event.clientY, height: drawer.offsetHeight };
    const max = shell.clientHeight - 56 - 32 - 90;
    const move = (next: PointerEvent) => { cliHeight = Math.round(Math.max(150, Math.min(max, start.height - (next.clientY - start.y) / scale))); };
    const stop = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', stop);
      document.body.classList.remove('is-resizing');
      try { window.localStorage.setItem(cliHeightKey, String(cliHeight)); } catch { /* Optional layout preference. */ }
    };
    document.body.classList.add('is-resizing');
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', stop);
  }
  let cliHistory: string[] = [];
  let cliListenersReady: Promise<void> | null = null;
  const cliHistoryStorageKey = 'kuberniva.cli-history.v1';
  // Terminals of every cluster; commands keep running while another cluster is shown.
  let cliTabs: CliTab[] = [];
  let cliDrawers: Record<string, CliDrawer> = {};
  const cliStarterCommands = ['kubectl get pods', 'kubectl get deploy', 'kubectl get events --sort-by=.lastTimestamp', 'kubectl top pods', 'helm list'];
  let editorResource: ResourceDescriptor | null = null;
  let editorObject: ResourceObject | null = null;
  let editorManifest: Record<string, unknown> | null = null;
  let editorEntries: EditorEntry[] = [];
  let expandedEditorEntryIndex = 0;
  let editorEntrySearch = '';
  let editorCertificate: CertificateInfo | undefined;
  let loadingEditor = false;
  let savingEditor = false;
  let revealSecret = false;
  let configDiscardPrompt = false;
  let connectedKubeconfig = false;
  let toast = '';
  // Toasts are transient feedback. The bell is reserved for actionable items,
  // so it stays out of the header unless something genuinely needs attention.
  let notifications: string[] = [];
  let activeKubeconfigPath: string | undefined;
  let activeClusterId = '';
  let catalogError = '';
  let sidebarWidth = 236;
  let resourceNavigatorWidth = 272;
  let resourceObjectPaneWidth = 300;
  let workloadListPercent = 38;
  // Overview metrics glide to each new sample instead of jumping.
  const cpuPercentTween = tweened(0, { duration: 700, easing: cubicOut });
  const memoryPercentTween = tweened(0, { duration: 700, easing: cubicOut });
  $: void cpuPercentTween.set(clusterOverview?.totals.cpuUsagePercent ?? 0);
  $: void memoryPercentTween.set(clusterOverview?.totals.memoryUsagePercent ?? 0);
  let overviewClock = Date.now();
  let overviewClockTimer: ReturnType<typeof window.setInterval> | undefined;
  $: syncOverviewClock(activeView === 'Overview');
  $: metricsAgeSeconds = clusterOverview?.metricsSampledAt ? Math.max(0, Math.round((overviewClock - Date.parse(clusterOverview.metricsSampledAt)) / 1000)) : null;
  // metrics-server's real cadence, learned from successive samples (falls back to its window).
  $: metricsCadenceSeconds = clusterOverview?.metricsIntervalSeconds || clusterOverview?.metricsWindowSeconds || null;
  $: metricsLate = metricsAgeSeconds !== null && metricsAgeSeconds > Math.max(30, (metricsCadenceSeconds || 15) * 2) + 5;
  // Draggable layout: Logs page split, Argo CD list/details, and Name columns (0 = automatic).
  let logSidebarWidth = 258;
  let argoListPercent = 60;
  const layoutStorageKeys = { logSidebar: 'kuberniva.log-sidebar-width.v1', argoList: 'kuberniva.argo-list-percent.v1', columns: 'kuberniva.column-widths.v1' };
  // Column widths a person dragged, per resource kind and column (missing = automatic).
  let columnWidths: Record<string, Record<string, number>> = {};
  $: workloadColumnScope = workloadResource ? `workload:${workloadResource.group}/${workloadResource.kind}` : 'workload';
  $: resourceColumnScope = selectedResource ? `resource:${selectedResource.group}/${selectedResource.kind}` : 'resource';
  let stopWorkloadPaneResize: (() => void) | undefined;
  let accessDecisions: Record<string, AccessReviewDecision> = {};
  let catalogPermissionsReady = false;
  let loadingPermissions = false;
  let permissionError = '';
  let permissionRequestsInFlight = 0;
  let workloadObjects: ResourceObject[] = [];
  let workloadResource: ResourceDescriptor | null = null;
  let loadingWorkloads = false;
  let workloadRequestGeneration = 0;
  let workloadSearch = '';
  let resourceObjectSearch = '';
  let sidebarHidden = false;
  let persistedClusterNamespaces: Record<string, string> = {};
  let favoriteClusterIds: string[] = [];
  let favoriteClusterNames: Record<string, string> = {};
  let favoriteContextMenu: { clusterId: string; x: number; y: number } | null = null;
  let favoriteRenameId = '';
  // The ⋯ menu on an open object's details, which holds destructive actions like Delete.
  let objectMenuOpen = false;
  $: editorObject, (objectMenuOpen = false);
  let favoriteRenameValue = '';
  let selectedNodeName = '';
  let nodeDetailTab: NodeDetailTab = 'Overview';
  let clusterEvents: ClusterEvent[] = [];
  let loadingEvents = false;
  let eventsError = '';
  let eventsObservedAt = '';
  let eventsClusterId = '';
  let eventSearch = '';
  let eventTypeFilter: 'All' | 'Warning' | 'Normal' = 'All';
  let clusterOverview: ClusterOverview | null = null;
  let overviewError = '';
  let loadingOverview = false;
  let overviewRequestGeneration = 0;
  let eventsRequestGeneration = 0;
  let refreshingCluster = false;
  let connectionRequestGeneration = 0;
  let refreshViewGeneration = 0;
  let lastConnectionVerifiedAt = 0;
  let overviewRefreshTimer: ReturnType<typeof window.setInterval> | undefined;
  let resourceWatchId = '';
  let resourceWatchKey = '';
  let resourceWatchClusterId = '';
  let resourceWatchView: 'Resources' | 'Workloads' | '' = '';
  let resourceWatchDataKey = '';
  let resourceWatchGeneration = 0;
  let resourceWatchRefreshTimer: ReturnType<typeof window.setTimeout> | undefined;
  let resourceWatchRefreshPending = false;
  let resourceWatchUnlisten: (() => void) | undefined;
  let resourceWatchListenerReady: Promise<void> | null = null;
  let resourceWatchErrorNotified = false;
  let liveResourceStore = new LiveResourceStore<ResourceObject>();
  let resourceWatchSequence = 0;
  let liveListPublishTimer: ReturnType<typeof window.setTimeout> | undefined;
  let liveDetailTimer: ReturnType<typeof window.setTimeout> | undefined;
  let liveDetailReading = false;
  let liveMetricsTimer: ReturnType<typeof window.setInterval> | undefined;
  // Without watch permission the list still refreshes, from periodic snapshots.
  let liveSnapshotPollTimer: ReturnType<typeof window.setInterval> | undefined;
  let liveStoreVersion = '';
  // Live feeds for Overview, Events, and Argo CD: one snapshot, then 50 ms batches from the backend.
  type LiveFeedKind = 'overview' | 'events' | 'manifests';
  type LiveFeedStatus = 'idle' | 'connecting' | 'live' | 'reconnecting' | 'unavailable';
  type LiveFeedSignal = { feedId: string; sequence: number; action: string; overview?: ClusterOverview; items?: { key: string; item: unknown }[]; changes?: FeedChange<unknown>[]; error?: string };
  let liveFeedId = '';
  let liveFeedKind: LiveFeedKind | '' = '';
  let liveFeedClusterId = '';
  let liveFeedSequence = 0;
  let liveFeedStatus: LiveFeedStatus = 'idle';
  let liveFeedUnlisten: (() => void) | undefined;
  let keyedFeed = new KeyedFeedStore<unknown>();
  const visualQaRecoveryScenario = import.meta.env.DEV ? new URLSearchParams(window.location.search).get('visual-qa') || '' : '';
  const visualQaRecoveryEnabled = import.meta.env.DEV && ['recovery-workloads', 'recovery-editing', 'recovery-timeout', 'browse'].includes(visualQaRecoveryScenario);
  let removeVisualQaRecoveryControl: (() => void) | undefined;
  let resourceWatchStatus: ResourceWatchStatus = 'idle';
  let liveDataStatus: LiveDataStatus = 'unavailable';
  let liveDataStatusMessage = '';
  let liveDataStatusText = 'Unavailable';
  let liveDataStatusTooltip = 'Live data is unavailable';
  let pageContextCopy = '';
  let resumeRecoveryPending = false;
  let resumeRecoveryContext: LiveRefreshContext | null = null;
  let lastHiddenAt = 0;
  let lastBackendResumeAt = 0;
  /** Away at least this long and the backend reconnects every live view on return. */
  const BACKEND_RESUME_AFTER_MS = 60_000;
  let resumeRecoveryTimer: ReturnType<typeof window.setTimeout> | undefined;
  let stopWindowFocusListening: (() => void) | undefined;
  let relatedObject: ResourceObject | null = null;
  let yamlResource: ResourceDescriptor | null = null;
  let yamlObject: ResourceObject | null = null;
  let yamlText = '';
  let yamlOriginal = '';
  /** The YAML as the API returned it; the editor hides managedFields unless asked. */
  let yamlRaw = '';
  let yamlShowManaged = false;
  let yamlError = '';
  let yamlRestored = false;
  let yamlDraftKey = '';
  let yamlTicket = 0;
  /** Unsaved YAML edits, kept in memory when you move to another object. */
  const yamlDrafts = new Map<string, { text: string; raw: string; showManaged: boolean }>();
  type DetailTab = 'overview' | 'logs' | 'terminal' | 'files' | 'yaml';
  type Place = { view: View; resource: ResourceDescriptor | null; object: ResourceObject | null; tab: DetailTab; argoKey: string; custom: boolean; area: string; label: string };
  let navHistory: NavHistory<Place> = emptyHistory();
  let navBusy = 0;
  let navTicket = 0;
  let navTimer: number | undefined;
  let editorTicket = 0;
  let editorLoad = 0;
  /** The row the arrow keys are on, before its details open. */
  let rowCursor = '';
  let rowOpenTimer: number | undefined;
  let detailPods: ResourceObject[] = [];
  let detailPodsKey = '';
  let detailPodsLoadedKey = '';
  let detailPodsState: 'loading' | 'ready' | 'error' = 'ready';
  let commandIndex = 0;
  let yamlMode: 'view' | 'edit' = 'view';
  let loadingYaml = false;
  let savingYaml = false;
  let deletionTarget: DeletionTarget | null = null;
  let deletionStep: 1 | 2 = 1;
  let deletingResource = false;
  let bulkDeleteProgress: { completed: number; total: number; failed: number } | null = null;
  let deletionDialog: HTMLDivElement | undefined;
  let deletionConfirmButton: HTMLButtonElement | undefined;
  let deletionReturnFocus: HTMLElement | null = null;
  const catalogCache = new Map<string, ClusterCatalog>();
  // API catalogs from earlier launches let a cluster open instantly while discovery
  // revalidates in the background. Only the most recently used clusters are kept.
  const catalogStorageKey = 'kuberniva.catalog-cache.v1';
  const storedCatalogLimit = 8;
  const clusterSessionCache = new Map<string, ClusterSession>();
  const resourceObjectCache = new Map<string, ResourceObject[]>();
  const resourceSnapshotVersions = new Map<string, string>();
  // Column definitions from the server's Table rendering, per list.
  let tableColumns: Record<string, TableColumn[]> = {};
  const liveDataUpdatedAt = new Map<string, number>();
  const liveDataStaleAfterMs = 120_000;
  const workspaceStorageKey = 'kuberniva.workspace.v1';
  const themeStorageKey = 'kuberniva.theme.v1';
  // The favorites rail sits on either edge of the window, or is hidden.
  type RailSide = 'left' | 'right' | 'off';
  const railStorageKey = 'kuberniva.favorites-rail.v1';
  let railSide: RailSide = loadRailSide();
  let railFlipping = false;
  // On macOS the window's title bar is merged into the app: the window buttons float over the
  // top-left corner and the top bar is the draggable window header.
  const nativeTitlebar = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window && /Mac/i.test(navigator.platform || navigator.userAgent);

  function loadRailSide(): RailSide {
    try {
      const saved = window.localStorage.getItem(railStorageKey);
      return saved === 'right' || saved === 'off' ? saved : 'left';
    } catch {
      return 'left';
    }
  }

  /** Moves the rail to the other edge; the window animates the swap where the engine supports it. */
  function setRailSide(next: RailSide) {
    if (next === railSide) return;
    try { window.localStorage.setItem(railStorageKey, next); } catch { /* Optional layout preference. */ }
    const apply = () => { railSide = next; return tick(); };
    const transition = (document as Document & { startViewTransition?: (update: () => Promise<void>) => { finished: Promise<void> } }).startViewTransition;
    if (!transition || window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      void apply();
      return;
    }
    railFlipping = true;
    transition.call(document, apply).finished.finally(() => (railFlipping = false));
  }
  // v2: 100% is the default; 90% rendered text at fractional pixel sizes and looked soft.
  const uiScaleStorageKey = 'kuberniva.ui-scale.v2';
  const resourceNavigatorWidthStorageKey = 'kuberniva.resource-navigator-width.v1';
  const resourceObjectPaneWidthStorageKey = 'kuberniva.resource-object-width.v1';
  const workloadPaneStorageKey = 'kuberniva.workload-list-percent.v1';

  const resourceCategories: ResourceCategory[] = ['Configuration', 'Access Control', 'Network', 'Gateway APIs', 'Admission Policies', 'Storage', 'Cluster'];
  // Gateway APIs and Admission Policies get their own groups, shown only when the cluster serves them.
  const resourceTreeCategories: ResourceCategory[] = ['Configuration', 'Network', 'Gateway APIs', 'Storage', 'Access Control', 'Admission Policies', 'Cluster'];
  const nodeDetailTabs: NodeDetailTab[] = ['Overview', 'Allocation', 'Network', 'Health', 'Metadata'];
  let clusters: Cluster[] = [];
  let catalog: ClusterCatalog = { context: '', namespaces: [], resources: [] };

  $: favoriteClusters = favoriteClusterIds
    .map((id) => clusters.find((cluster) => cluster.id === id))
    .filter((cluster): cluster is Cluster => Boolean(cluster))
    .slice(0, 10);
  $: favoriteContextCluster = favoriteContextMenu ? clusters.find((cluster) => cluster.id === favoriteContextMenu?.clusterId) : null;
  $: selectedNode = clusterOverview?.nodes.find((node) => node.name === selectedNodeName) || clusterOverview?.nodes[0] || null;
  $: namespaceClusterEvents = clusterEvents.filter((event) =>
    inNamespaceScope(namespace, event.namespace),
  );
  $: groupedClusterEvents = groupEventsByObject(visibleClusterEvents);
  $: visibleClusterEvents = namespaceClusterEvents.filter((event) =>
    (eventTypeFilter === 'All' || event.eventType === eventTypeFilter) &&
    matchesSearch(searchTokens(eventSearch), [event.eventType, event.reason, event.message, event.involvedKind, event.involvedName, event.namespace]),
  );
  $: accessibleCatalogResources = catalog.resources.filter((resource) => resourceVisibleForCurrentScope(resource, accessDecisions, catalogPermissionsReady));
  $: resourceWorkspaceResources = accessibleCatalogResources.filter((resource) => resource.category !== 'Workloads' && resource.category !== 'Custom Resources');
  $: customApiResources = accessibleCatalogResources.filter((resource) => resource.category === 'Custom Resources');
  $: activeResourceCatalog = selectedCategory === 'Custom Resources' ? customApiResources : resourceWorkspaceResources;
  $: sidebarVisibleResources = activeResourceCatalog.filter((resource) =>
    resourceSearchText(resource).includes(sidebarResourceSearch.toLowerCase()),
  ).sort((left, right) => left.category.localeCompare(right.category) || left.kind.localeCompare(right.kind));
  $: globalSearchResults = buildGlobalSearchResults(commandQuery, [...resourceWorkspaceResources, ...customApiResources], selectedResource, resourceObjects, workloadResource, workloadObjects);
  // Sets keep selection checks O(1) per row; thousands of rows made array lookups quadratic.
  $: selectedResourceKeySet = new Set(selectedResourceObjectKeys);
  $: selectedWorkloadKeySet = new Set(selectedWorkloadObjectKeys);
  // Selection and bulk actions apply only to rows the current search shows.
  $: selectedResourceObjects = visibleResourceObjects.filter((object) => selectedResourceKeySet.has(resourceObjectSelectionKey(object)));
  $: allResourceObjectsSelected = visibleResourceObjects.length > 0 && selectedResourceObjects.length === visibleResourceObjects.length;
  $: resourceObjectsSelectionPartial = selectedResourceObjects.length > 0 && !allResourceObjectsSelected;
  $: selectedWorkloadObjects = visibleWorkloadObjects.filter((object) => selectedWorkloadKeySet.has(resourceObjectSelectionKey(object)));
  $: allWorkloadObjectsSelected = visibleWorkloadObjects.length > 0 && selectedWorkloadObjects.length === visibleWorkloadObjects.length;
  $: workloadObjectsSelectionPartial = selectedWorkloadObjects.length > 0 && !allWorkloadObjectsSelected;
  $: liveDataStatusText = liveDataStatus === 'loading' ? 'Loading'
    : liveDataStatus === 'paused' ? 'Paused'
      : liveDataStatus === 'stale' ? 'Stale'
        : liveDataStatus === 'loaded' ? 'Loaded'
          : liveDataStatus === 'unavailable' ? 'Unavailable' : 'Live';
  $: pageLive = ['Workloads', 'Resources'].includes(activeView)
    ? { state: liveDataStatus === 'live' ? 'live' : liveDataStatus === 'loading' ? 'loading' : liveDataStatus === 'unavailable' ? 'error' : ['stale', 'paused'].includes(liveDataStatus) ? 'warn' : 'idle', text: liveDataStatusText, tooltip: liveDataStatusTooltip }
    : ['Overview', 'Events', 'Argo CD', 'OCM'].includes(activeView)
      ? { state: liveFeedStatus === 'live' ? 'live' : liveFeedStatus === 'connecting' ? 'loading' : liveFeedStatus === 'reconnecting' ? 'warn' : liveFeedStatus === 'unavailable' ? 'idle' : 'idle', text: liveFeedStatus === 'live' ? 'Live' : liveFeedStatus === 'connecting' ? 'Connecting' : liveFeedStatus === 'reconnecting' ? 'Reconnecting' : liveFeedStatus === 'unavailable' ? 'Snapshot' : 'Loaded', tooltip: liveFeedStatus === 'live' ? 'Streaming changes from the cluster' : liveFeedStatus === 'reconnecting' ? 'Reconnecting in the background; showing the last data' : liveFeedStatus === 'unavailable' ? 'Live updates are not available here; data refreshes periodically' : 'Connecting to live updates' }
      : null;
  $: liveDataStatusTooltip = liveDataStatusMessage
    || (liveDataStatus === 'live' ? 'Live updates are current'
      : liveDataStatus === 'loading' ? 'Loading the current Kubernetes API snapshot'
        : liveDataStatus === 'loaded' ? 'The current API snapshot is loaded; live updates are not connected.'
          : 'Live updates will resume when data is available and no active workflow is open');
  $: pageContextCopy = !activeClusterId ? (connectedKubeconfig ? 'Choose a cluster from the sidebar to connect.' : '')
    : !['Workloads', 'Resources'].includes(activeView) ? ''
      : liveDataStatus === 'paused' ? 'Live refresh is paused while your current workflow stays open.'
        : liveDataStatus === 'stale' ? 'Live data is stale. Refresh when you are ready.'
          : liveDataStatus === 'loaded' ? 'Current API snapshot loaded; live updates are unavailable. Refresh when needed.'
            : liveDataStatus === 'unavailable' ? 'Live data is unavailable. This view is kept until it can refresh safely.' : '';
  $: categoryCounts = Object.fromEntries(resourceCategories.map((category) => [category, resourceWorkspaceResources.filter((resource) => resource.category === category).length]));
  $: customApiWorkspace = activeView === 'Resources' && selectedCategory === 'Custom Resources';
  $: resourceTreeSections = buildResourceDirectory(resourceWorkspaceResources, '', false);
  $: customTreeSections = buildResourceDirectory(customApiResources, '', true);
  $: resourceDirectorySections = buildResourceDirectory(activeResourceCatalog, resourceDirectorySearch, customApiWorkspace)
    // Installed by an operator, so shown after the built-in types and not among them.
    .flatMap((section) => section.title !== 'Configuration' ? [section] : [
      { title: section.title, resources: section.resources.filter((resource) => resource.group !== ESO_GROUP) },
      { title: ESO_AREA, resources: section.resources.filter((resource) => resource.group === ESO_GROUP) },
    ].filter((part) => part.resources.length));
  $: sidebarCurrentType = currentSidebarType(activeView, selectedResource, workloadResource);
  $: followSidebarArea(sidebarCurrentType);
  // With the sidebar hidden there is nothing to choose from, so the page lists the types instead.
  $: areaPage = activeView === 'Resources' && !selectedResource && (!sidebarHidden || areaHome === ESO_AREA) ? areaHome : '';
  // Types next to the open one: the same area, or the same API group for custom resources.
  $: siblingResources = selectedResource && activeView === 'Resources'
    ? sortResourcesForBrowsing(activeResourceCatalog.filter((resource) => (customApiWorkspace ? resource.group === selectedResource?.group : resource.category === selectedResource?.category)))
    : [];
  $: recentDirectoryResources = resourceDirectorySearch.trim()
    ? []
    : recentResourceKeys.map((key) => activeResourceCatalog.find((resource) => resourceKey(resource) === key)).filter((resource): resource is ResourceDescriptor => Boolean(resource)).slice(0, 6);
  $: activeViewTitle = customApiWorkspace ? 'Custom Resources' : activeView;
  $: resourceNavigatorLabel = customApiWorkspace ? 'Custom Resources' : 'Resources';
  $: showClusterWorkspaceControls = Boolean(activeClusterId) && ['Overview', 'Topology', 'Events', 'Argo CD', 'Helm', 'OCM', 'Resources', 'Workloads', 'Logs'].includes(activeView);
  $: refreshingCurrentView = refreshingCluster || loadingCatalog || (activeView === 'Overview'
    ? loadingOverview
    : activeView === 'Helm'
      ? loadingHelm
    : activeView === 'Topology'
      ? loadingTopology
    : activeView === 'OCM'
      ? loadingOcm
    : activeView === 'Argo CD'
      ? loadingArgo
    : activeView === 'Events'
      ? loadingEvents
      : activeView === 'Resources'
        ? loadingObjects
        : activeView === 'Workloads'
          ? loadingWorkloads
          : activeView === 'Logs'
            ? loadingLogs
            : false);
  $: workspaceActivity = refreshingCluster ? 'Reconnecting to your cluster…'
    : loadingCatalog ? 'Connecting and discovering resources…'
      : loadingPermissions ? 'Checking your access…'
        : loadingEditor ? 'Opening resource details…'
          : loadingYaml ? 'Reading YAML…'
            : loadingWorkloads && activeView === 'Workloads' ? `Loading ${workloadResource?.plural || 'workloads'}…`
              : loadingObjects && activeView === 'Resources' ? `Loading ${selectedResource?.plural || 'resources'}…`
                : loadingOverview && activeView === 'Overview' ? 'Refreshing node metrics…'
                  : loadingEvents && activeView === 'Events' ? 'Loading cluster events…' : '';
  $: protectedWorkflowOpen = protectedWorkflowFor([
    kubeconfigOpen, commandOpen, createYamlOpen, actionTarget, deletionTarget, argoDialog, runningArgoAction, favoriteContextMenu, favoriteRenameId, loadingCatalog, deletingResource,
    editorResource, yamlResource, loadingEditor, savingEditor, loadingYaml, savingYaml, loadingRelatedPods, relatedObject,
    activeView, workloadDetailMode, terminalTarget, logTarget, openingLogsTarget, loadingTerminalPods, loadingTerminalRuntime,
    runningTerminalCommand, loadingLogs, downloadingLogs,
  ]);
  // Short reads finish before the activity bar appears, so it never flickers.
  $: scheduleWorkspaceActivity(workspaceActivity, recoveryQueued);
  $: connectionDeferred = Boolean(resumeRecoveryPending && (editorResource || yamlResource || logTarget));
  // Between waking and the automatic reconnect, say so instead of flashing "Reconnect".
  $: recoveryQueued = Boolean(resumeRecoveryPending && activeClusterId && !protectedWorkflowOpen);
  $: connectionState = visibleWorkspaceActivity || recoveryQueued ? 'busy' : showConnectionRecovery ? 'attention' : connectionDeferred ? 'deferred' : 'idle';
  $: connectionText = connectionState === 'busy' ? (awaitingSignIn ? 'Waiting for sign-in · finish it in your browser' : visibleWorkspaceActivity || 'Checking your connection…')
    : connectionState === 'attention' ? (catalogError ? 'Cluster connection needs attention' : 'The current snapshot needs a connection check')
      : connectionState === 'deferred' ? 'Work preserved · recovery resumes when this view closes' : '';
  $: showConnectionRecovery = Boolean(activeClusterId) && !workspaceActivity && !protectedWorkflowOpen
    && (Boolean(catalogError)
      || (activeView === 'Overview' && Boolean(overviewError))
      || (activeView === 'Events' && Boolean(eventsError))
      || (Boolean((activeView === 'Workloads' && workloadResource) || (activeView === 'Resources' && selectedResource)) && (liveDataStatus === 'stale' || liveDataStatus === 'unavailable')))
    && ['Overview', 'Events', 'Workloads', 'Resources', 'Logs'].includes(activeView);
  $: namespaceControlBusy = loadingCatalog
    || (activeView === 'Resources' && loadingObjects)
    || (activeView === 'Workloads' && loadingWorkloads)
    || (activeView === 'Logs' && loadingLogs)
    || loadingEditor
    || savingEditor
    || loadingYaml
    || savingYaml;
  $: overviewIssueNodes = clusterOverview ? clusterOverview.nodes.filter((node) => nodeStatus(node).tone !== 'ok') : [];
  $: readyNodeCount = clusterOverview?.nodes.filter((node) => node.ready).length || 0;
  $: workloadResources = accessibleCatalogResources
    .filter((resource) => resource.category === 'Workloads')
    .sort((left, right) => {
      const preferredOrder = ['Pod', 'Deployment', 'StatefulSet', 'DaemonSet', 'Job', 'CronJob', 'ReplicaSet', 'ReplicationController'];
      const leftIndex = preferredOrder.indexOf(left.kind);
      const rightIndex = preferredOrder.indexOf(right.kind);
      return (leftIndex === -1 ? 99 : leftIndex) - (rightIndex === -1 ? 99 : rightIndex) || left.kind.localeCompare(right.kind);
    });
  $: editorPermissionSet = resourcePermissionSet(editorResource, editorObject, accessDecisions);
  $: selectedResourcePermissionSet = resourcePermissionSet(selectedResource, null, accessDecisions);
  $: workloadPermissionSet = resourcePermissionSet(workloadResource, editorResource?.category === 'Workloads' ? editorObject : null, accessDecisions);
  $: yamlPermissionSet = resourcePermissionSet(yamlResource, yamlObject, accessDecisions);
  $: yamlDocked = Boolean(yamlResource && yamlObject && editorResource && editorObject
    && (activeView === 'Workloads' || activeView === 'Resources')
    && resourceKey(yamlResource) === resourceKey(editorResource)
    && yamlObject.name === editorObject.name && yamlObject.namespace === editorObject.namespace);
  $: detailTab = (yamlDocked ? 'yaml' : workloadDetailMode) as DetailTab;
  $: listedObjects = activeView === 'Workloads' ? visibleWorkloadObjects : activeView === 'Resources' ? visibleResourceObjects : [];
  $: listedResource = activeView === 'Workloads' ? workloadResource : activeView === 'Resources' ? selectedResource : null;
  $: openRowIndex = editorObject && editorResource && listedResource && resourceKey(editorResource) === resourceKey(listedResource)
    ? listedObjects.findIndex((object) => object.name === editorObject?.name && object.namespace === editorObject?.namespace) : -1;
  $: openRowKey = rowCursor || (openRowIndex >= 0 ? rowKey(listedObjects[openRowIndex]) : '');
  $: editorReferences = objectReferences(editorManifest);
  $: scheduleVisit(activeClusterId, activeView, listedResource, editorResource, editorObject, detailTab, selectedArgoKey, customApiWorkspace, areaPage);
  $: void loadDetailPods(editorResource, editorObject, editorManifest);
  $: { void commandQuery; commandIndex = 0; }
  $: selectedResourceCanOpen = selectedResource?.kind === 'Pod' ? selectedResourcePermissionSet.canViewLogs : selectedResourcePermissionSet.canGet;
  // ConfigMaps and Secrets are edited in a focused dialog so the object table keeps its width.
  // The ConfigMap/Secret dialog can be dragged to any size (remembered) or maximized.
  const configModalSizeKey = 'kuberniva.config-dialog-size.v1';
  let configModalMax = false;
  let configModalSize: { width: number; height: number } | null = (() => {
    try { return JSON.parse(window.localStorage.getItem(configModalSizeKey) || 'null'); } catch { return null; }
  })();

  function resizeConfigModal(event: PointerEvent) {
    const dialog = (event.currentTarget as HTMLElement).closest('.resource-inspector-modal') as HTMLElement | null;
    if (!dialog) return;
    event.preventDefault();
    configModalMax = false;
    const start = { x: event.clientX, y: event.clientY, width: dialog.offsetWidth, height: dialog.offsetHeight };
    const scale = dialog.getBoundingClientRect().width / dialog.offsetWidth || 1;
    const move = (next: PointerEvent) => {
      // The dialog stays centered, so it grows by twice the pointer travel.
      configModalSize = {
        width: Math.round(Math.max(560, Math.min(window.innerWidth / scale - 40, start.width + (2 * (next.clientX - start.x)) / scale))),
        height: Math.round(Math.max(420, Math.min(window.innerHeight / scale - 40, start.height + (2 * (next.clientY - start.y)) / scale))),
      };
    };
    const stop = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', stop);
      document.body.classList.remove('is-resizing');
      try { window.localStorage.setItem(configModalSizeKey, JSON.stringify(configModalSize)); } catch { /* Optional layout preference. */ }
    };
    document.body.classList.add('is-resizing');
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', stop);
  }

  $: configModalOpen = activeView === 'Resources' && Boolean(editorResource && (editorResource.kind === 'ConfigMap' || editorResource.kind === 'Secret') && (editorObject || loadingEditor));
  $: configEditorDirty = Boolean(configModalOpen && editorManifest && !loadingEditor && editorEntriesSignature(editorEntries) !== editorDataSignature(editorManifest));
  $: cliDrawer = cliDrawers[activeClusterId] ?? closedDrawer;
  $: clusterCliTabs = cliTabs.filter((tab) => tab.clusterId === activeClusterId);
  $: activeCliTab = clusterCliTabs.find((tab) => tab.id === cliDrawer.activeId) ?? clusterCliTabs[0];
  $: shownCliTabs = cliDrawer.split ? clusterCliTabs : clusterCliTabs.filter((tab) => tab === activeCliTab);
  $: workloadDetailOpen = (editorResource?.category === 'Workloads' && editorObject !== null) || (workloadDetailMode === 'logs' && logTarget !== null);
  // A list dragged wider than the details gets its full columns back.
  $: workloadColumns = buildWorkloadColumns(workloadResource?.kind === 'Pod', severalNamespaces, !workloadDetailOpen || workloadListPercent >= 62 ? 'full' : workloadListPercent >= 46 ? 'medium' : 'compact', workloadServerColumns, columnWidths[workloadColumnScope], draggingColumnScope === workloadColumnScope);
  // checkbox + padding + trailing chevron + gaps: wider than the panel means it scrolls sideways.
  $: workloadTableMinWidth = 28 + 20 + 18 + workloadColumns.length * 10 + workloadColumns.reduce((total, column) => total + column.min, 0);
  $: workloadGridColumns = `${workloadColumns.map((column) => column.width).join(' ')} 18px`;
  $: workloadServerColumns = workloadResource && !(workloadResource.kind === 'Pod' && !workloadResource.group)
    ? serverColumnsFor(tableColumns[resourceObjectCacheKey(activeClusterId, workloadResource, namespace)])
    : [];
  $: resourceServerColumns = selectedResource && !(selectedResource.kind === 'Pod' && !selectedResource.group)
    ? serverColumnsFor(tableColumns[resourceObjectCacheKey(activeClusterId, selectedResource, namespace)])
    : [];
  $: resourceListColumns = buildResourceListColumns(resourceServerColumns, Boolean(selectedResource?.namespaced && severalNamespaces), columnWidths[resourceColumnScope], draggingColumnScope === resourceColumnScope);
  $: resourceGridTemplate = resourceListColumns.map((column) => column.width).join(' ');
  // list inset + checkbox + gap + button padding + column gaps + columns
  $: resourceTableMinWidth = 10 + 28 + 3 + 16 + (resourceListColumns.length - 1) * 7 + resourceListColumns.reduce((total, column) => total + column.min, 0);
  $: workloadSearchNeedle = workloadSearch.trim().toLowerCase();
  $: visibleWorkloadObjects = filterObjects(workloadObjects, workloadSearchNeedle);
  $: visibleResourceObjects = filterObjects(resourceObjects, resourceObjectSearch.trim().toLowerCase());
  // Large lists render in batches as you scroll, so thousands of rows never hit the DOM at once.
  $: workloadRenderLimit = resetRenderLimit(workloadResource, workloadSearchNeedle, namespace, activeClusterId);
  $: resourceRenderLimit = resetRenderLimit(selectedResource, namespace, activeClusterId, resourceObjectSearch);
  $: resourceObjectSearch = resetObjectSearch(selectedResource, activeClusterId);
  $: renderedWorkloadObjects = visibleWorkloadObjects.slice(0, workloadRenderLimit);
  $: renderedResourceObjects = visibleResourceObjects.slice(0, resourceRenderLimit);
  $: selectedPodEvents = editorResource?.kind === 'Pod' && editorObject
    ? clusterEvents.filter((event) => event.involvedKind === 'Pod'
      && event.involvedName === editorObject?.name
      && (!event.namespace || event.namespace === editorObject?.namespace))
      .sort((left, right) => Date.parse(right.lastObserved || '') - Date.parse(left.lastObserved || ''))
      .slice(0, 10)
    : [];
  $: filteredEditorEntries = editorEntries
    .map((entry, index) => ({ entry, index }))
    .filter(({ entry }) => !editorEntrySearch.trim()
      || `${entry.key} ${editorEntryDisplayValue(entry, revealSecret)}`.toLowerCase().includes(editorEntrySearch.trim().toLowerCase()));
  $: normalizedLogSearch = logSearch.trim().toLowerCase();
  // Multi-line output (pretty-printed dicts, JSON, stack traces) reads as one entry each.
  let logPrettyJson = false;
  $: logEntries = groupLogLines(logLines);
  // Search highlights matches in place and steps through them; it never hides lines.
  $: visibleLogEntries = logEntries;
  $: logDisplayTexts = logEntries.map((entry) => (logPrettyJson ? prettyJson(entry.text) : entry.text));
  $: logSearchHits = highlightMatches(logDisplayTexts, logSearch);
  let logMatchIndex = 0;
  let logSearchKey = '';
  $: if (`${logSearch}|${logPrettyJson}` !== logSearchKey) {
    logSearchKey = `${logSearch}|${logPrettyJson}`;
    logMatchIndex = 0;
    if (logSearchHits.total) void revealLogMatch();
  }
  $: if (logMatchIndex >= logSearchHits.total && logSearchHits.total) logMatchIndex = logSearchHits.total - 1;

  function stepLogMatch(direction: 1 | -1) {
    const total = logSearchHits.total;
    if (!total) return;
    logMatchIndex = (logMatchIndex + direction + total) % total;
    void revealLogMatch();
  }

  /** Scrolls the log view (not the page) so the current match sits in the middle. */
  async function revealLogMatch() {
    await tick();
    const mark = logViewport?.querySelector<HTMLElement>(`mark[data-match="${logMatchIndex}"]`);
    if (!logViewport || !mark) return;
    const view = logViewport.getBoundingClientRect();
    const box = mark.getBoundingClientRect();
    logViewport.scrollTop += box.top - view.top - (view.height - box.height) / 2;
    if (box.left < view.left + 120 || box.right > view.right - 24) logViewport.scrollLeft += box.left - view.left - 160;
  }

  function handleLogSearchKey(event: KeyboardEvent) {
    if (event.key === 'Enter') {
      event.preventDefault();
      stepLogMatch(event.shiftKey ? -1 : 1);
    } else if (event.key === 'Escape') logSearch = '';
  }
  $: editorLogsOpening = editorResource && editorObject
    ? isOpeningLogs(editorResource.kind, editorObject)
    : false;

  function autoSizeTextarea(node: HTMLTextAreaElement, _value: string) {
    const resize = () => {
      node.style.height = 'auto';
      const maxHeight = Math.min(560, Math.max(180, Math.round(window.innerHeight * 0.56)));
      const desiredHeight = Math.max(44, node.scrollHeight);
      node.style.height = `${Math.min(desiredHeight, maxHeight)}px`;
      node.style.overflowY = desiredHeight > maxHeight ? 'auto' : 'hidden';
    };
    resize();
    window.addEventListener('resize', resize);
    return {
      update: resize,
      destroy: () => window.removeEventListener('resize', resize),
    };
  }

  function resourceAge(createdAt?: string) {
    if (!createdAt) return '—';
    const timestamp = Date.parse(createdAt);
    if (!Number.isFinite(timestamp)) return '—';
    const elapsed = Math.max(0, Date.now() - timestamp);
    const minutes = Math.floor(elapsed / 60_000);
    if (minutes < 1) return 'now';
    if (minutes < 60) return `${minutes}m`;
    const hours = Math.floor(minutes / 60);
    if (hours < 24) return `${hours}h`;
    const days = Math.floor(hours / 24);
    if (days < 30) return `${days}d`;
    const months = Math.floor(days / 30);
    if (months < 12) return `${months}mo`;
    return `${Math.floor(months / 12)}y`;
  }

  function logOpeningKey(kind: string, object: ResourceObject) {
    return `${kind}\u0000${object.namespace || namespace}\u0000${object.name}`;
  }

  function isOpeningLogs(kind: string, object: ResourceObject) {
    return openingLogsTarget?.key === logOpeningKey(kind, object);
  }

  /** Matches name, namespace, status (Running, Failed, …), node, and server columns, ignoring case. */
  function filterObjects(objects: ResourceObject[], query: string) {
    const tokens = searchTokens(query);
    if (!tokens.length) return objects;
    return objects.filter((object) => matchesSearch(tokens, [object.name, object.namespace, object.status ? workloadStatusLabel(object) : '', object.nodeName, ...(object.cells || [])]));
  }

  /** The columns `kubectl get` prints by default, minus the ones Kuberniva already shows. */
  function serverColumnsFor(columns: TableColumn[] | undefined) {
    return (columns || [])
      .map((column, index) => ({ ...column, index }))
      .filter((column) => column.priority === 0 && !['name', 'namespace', 'age', 'created at'].includes(column.name.toLowerCase()));
  }

  /** Resource list columns: Name, the server's columns, Namespace (all namespaces), Age, Action. */
  function buildResourceListColumns(server: { name: string; index: number }[], showNamespace: boolean, widths: Record<string, number> = {}, dragging = false) {
    const columns: { key: string; label: string; width: string; resizable: boolean }[] = [
      { key: 'name', label: 'Name', width: server.length ? 'minmax(140px, 1.4fr)' : 'minmax(140px, 1fr)', resizable: true },
      ...server.map((column) => ({ key: `cell:${column.index}`, label: column.name, width: 'minmax(72px, .8fr)', resizable: true })),
      ...(showNamespace ? [{ key: 'namespace', label: 'Namespace', width: 'minmax(100px, 180px)', resizable: true }] : []),
      { key: 'age', label: 'Age', width: '52px', resizable: true },
    ];
    return columnTracks(columns, widths, dragging).map((column) => ({ ...column, auto: column.natural }));
  }

  function rememberTableColumns(key: string, columns: TableColumn[] | undefined) {
    if (!columns) return;
    tableColumns = { ...tableColumns, [key]: columns };
  }

  function resetObjectSearch(..._dependencies: unknown[]) {
    return '';
  }

  function workloadStatusLabel(object: ResourceObject) {
    return object.status || 'Live';
  }

  function workloadStatusTone(object: ResourceObject) {
    const status = (object.status || 'live').toLowerCase();
    if (['running', 'succeeded', 'live', 'available', 'ready', 'active', 'complete', 'completed', 'bound'].includes(status)) return 'running';
    if (['pending', 'unknown', 'progressing', 'containercreating', 'suspended', 'scheduled'].includes(status)) return 'pending';
    return 'failed';
  }

  function podContainerSummary(object: ResourceObject) {
    if (object.totalContainers === undefined) return '—';
    return `${object.readyContainers ?? 0}/${object.totalContainers}`;
  }

  function podMetricLabel(value?: string) {
    return memoryLabel(value);
  }

  function cpuMetricLabel(value?: string) {
    return cpuLabel(value);
  }

  function certificateRemainingLabel(certificate: CertificateInfo) {
    if (certificate.expired) {
      const days = Math.max(1, Math.abs(certificate.daysRemaining));
      return `${days} day${days === 1 ? '' : 's'} ago`;
    }
    if (certificate.daysRemaining <= 0) return 'Expires today';
    return `${certificate.daysRemaining} day${certificate.daysRemaining === 1 ? '' : 's'} remaining`;
  }

  let toastTone: 'success' | 'error' = 'success';
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  // Errors arrive as "Error: …" strings from Tauri; show them cleanly, flagged, and for longer.
  function notify(message: string) {
    toast = message.replace(/\bError:\s*/g, '');
    toastTone = /\b(could not|couldn't|failed|failure|error|timed out|denied|forbidden|unable|cannot)\b/i.test(toast) ? 'error' : 'success';
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = ''), toastTone === 'error' ? 6000 : 2600);
  }

  $: clusterBase = { kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, context: activeCluster };

  /** Runs a command that reports its own errors and may take as long as it needs. */
  async function clusterCall<T>(command: string, args: Record<string, unknown>): Promise<T> {
    if (import.meta.env.DEV && !('__TAURI_INTERNALS__' in window)) {
      const fixtures = await import('./dev/visual-qa-fixtures');
      return await fixtures.readVisualQaRequest(command, args) as T;
    }
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(command, args);
  }

  // External Secrets: read once for its page, its details, and the Secrets it writes.
  $: esoResources = catalog.resources.filter((resource) => resource.group === ESO_GROUP);
  $: esoNeeded = esoResources.some((resource) => resource.kind === 'ExternalSecret') && activeView === 'Resources'
    && (areaPage === ESO_AREA || [selectedResource, editorResource].some((resource) => resource?.group === ESO_GROUP || (resource?.kind === 'Secret' && !resource.group)));
  $: followExternalSecrets(esoNeeded, `${activeClusterId}|${namespace}`);
  $: esoShown = esoScope === `${activeClusterId}|${namespace}` ? esoOverview : null;
  $: editorSyncedFrom = editorResource?.kind === 'Secret' && editorObject ? syncedFrom(esoShown, editorObject.namespace || namespace, editorObject.name) : null;

  function followExternalSecrets(needed: boolean, scope: string) {
    window.clearInterval(esoTimer);
    if (!needed) return;
    if (esoScope !== scope) { esoOverview = null; esoError = ''; }
    void loadExternalSecrets(scope);
    esoTimer = window.setInterval(() => { if (!document.hidden) void loadExternalSecrets(scope); }, 60_000);
  }

  async function loadExternalSecrets(scope = `${activeClusterId}|${namespace}`) {
    const ticket = ++esoTicket;
    esoScope = scope;
    esoLoading = true;
    try {
      const overview = await clusterCall<EsoOverview>('external_secrets_overview', { request: { ...clusterBase, namespace, resources: esoResources.map(({ group, version, kind, plural, namespaced }) => ({ group, version, kind, plural, namespaced })) } });
      if (ticket !== esoTicket) return;
      esoOverview = overview;
      esoError = '';
    } catch (error) {
      if (ticket === esoTicket) esoError = plainError(error);
    } finally {
      if (ticket === esoTicket) esoLoading = false;
    }
  }

  const openExternalSecretObject = (kind: string, name: string, objectNamespaceName: string) => {
    const group = kind === 'Secret' || kind === 'Pod' ? '' : kind.endsWith('Secret') || kind.endsWith('SecretStore') ? ESO_GROUP : undefined;
    return openReference({ kind, name, group, namespace: objectNamespaceName || undefined });
  };

  async function runObjectAction(resource: ResourceDescriptor, object: ResourceObject, action: ObjectAction['id'], replicas: number | null = null) {
    return clusterCall<string | null>('workload_action', { request: { ...clusterBase, group: resource.group, version: resource.version, kind: resource.kind, plural: resource.plural, namespace: resource.namespaced ? objectNamespace(object) : null, name: object.name, uid: object.uid || null, action, replicas } });
  }

  async function runExternalSecretAction(action: 'sync' | 'restart', kind: string, name: string, objectNamespaceName: string) {
    const resource = catalog.resources.find((candidate) => candidate.kind === kind && candidate.group === (action === 'sync' ? ESO_GROUP : 'apps'));
    const key = `${action} ${objectNamespaceName}/${name}`;
    if (!resource || esoBusy.has(key)) return;
    esoBusy = new Set(esoBusy).add(key);
    try {
      await runObjectAction(resource, { name, namespace: objectNamespaceName }, action);
      notify(action === 'sync' ? `Syncing ${name}` : `Restarting ${name}`);
      // The operator, or the rollout, needs a moment before the result shows.
      await new Promise((resolve) => setTimeout(resolve, 2500));
      await loadExternalSecrets();
      // Look once more when a rollout has had time to replace its Pods.
      if (action === 'restart') window.setTimeout(() => { if (esoNeeded) void loadExternalSecrets(); }, 12_000);
    } catch (error) {
      notify(`Could not ${action} ${name}: ${plainError(error)}`);
    } finally {
      const rest = new Set(esoBusy);
      rest.delete(key);
      esoBusy = rest;
    }
  }

  const syncExternalSecret = (secret: EsoSecret) => void runExternalSecretAction('sync', 'ExternalSecret', secret.name, secret.namespace);
  const restartSecretUser = (user: EsoUser, objectNamespaceName: string) => void runExternalSecretAction('restart', user.kind, user.name, objectNamespaceName);

  function chooseObjectAction(action: ObjectAction) {
    objectMenuOpen = false;
    if (!editorResource || !editorObject) return;
    const replicas = asRecord(asRecord(editorManifest).spec).replicas;
    actionTarget = { action, resource: editorResource, object: editorObject, replicas: String(replicas ?? 1), error: '', running: false };
    if (action.instant) void confirmObjectAction();
  }

  async function confirmObjectAction() {
    const target = actionTarget;
    if (!target || target.running) return;
    const replicas = Number(target.replicas);
    if (target.action.id === 'scale' && (!/^\d+$/.test(target.replicas.trim()) || !Number.isSafeInteger(replicas))) {
      actionTarget = { ...target, error: 'Enter a whole number' };
      return;
    }
    const clusterId = activeClusterId;
    actionTarget = { ...target, error: '', running: true };
    try {
      const created = await runObjectAction(target.resource, target.object, target.action.id, target.action.id === 'scale' ? replicas : null);
      actionTarget = null;
      notify(created ? `Started Job ${created}` : target.action.done);
      const stillOpen = clusterId === activeClusterId && editorResource === target.resource && editorObject && rowKey(editorObject) === rowKey(target.object);
      if (stillOpen && target.action.id === 'force-delete') closeDetails();
      else if (stillOpen && editorResource?.kind !== 'Secret') await refreshOpenManifest(target.resource, target.object);
    } catch (error) {
      if (target.action.instant) { actionTarget = null; notify(`Could not change ${target.object.name}: ${plainError(error)}`); }
      else actionTarget = { ...target, error: plainError(error), running: false };
    }
  }

  /** Reads the open object again after an action, without closing its tab. */
  async function refreshOpenManifest(resource: ResourceDescriptor, object: ResourceObject) {
    const load = editorLoad;
    const detail = await invokeRead<ResourceDetail>('get_resource_detail', { request: { ...clusterBase, group: resource.group, version: resource.version, kind: resource.kind, plural: resource.plural, namespaced: resource.namespaced, namespace: objectNamespace(object) || null, name: object.name } }).catch(() => null);
    if (detail && load === editorLoad && editorObject && rowKey(editorObject) === rowKey(object)) editorManifest = detail.manifest;
  }

  /** A cluster opened from a cloud account becomes a normal tracked cluster. */
  async function openCloudCluster(result: unknown) {
    const summary = result as KubeconfigSummary;
    const source = summary.contexts[0]?.sourcePath;
    if (!source) throw new Error('The connection could not be saved');
    kubeconfigPath = source;
    rememberKubeconfigSource(source);
    applyKubeconfigSummary(summary, source, true);
    sourceConfigured = true;
    persistWorkspace();
    const added = clusters.find((cluster) => cluster.kubeconfigPath === source);
    if (added) await selectCluster(added.id);
  }

  const podTemplateContainers = (manifest: Record<string, unknown> | null) => {
    const spec = asRecord(asRecord(manifest).spec);
    const podSpec = spec.template ? asRecord(asRecord(spec.template).spec) : spec;
    return (Array.isArray(podSpec.containers) ? podSpec.containers : []).map((container) => String(asRecord(container).name || '')).filter(Boolean);
  };

  async function invokeRead<T>(command: string, args: Record<string, unknown>): Promise<T> {
    if (import.meta.env.DEV && visualQaRecoveryScenario === 'helm' && (command === 'list_helm_releases' || command === 'get_helm_release')) {
      const fixtures = await import('./dev/visual-qa-fixtures');
      return (command === 'list_helm_releases' ? fixtures.visualQaHelmReleases : fixtures.visualQaHelmDetail(args)) as T;
    }
    if (import.meta.env.DEV && visualQaRecoveryScenario === 'topology' && ['cluster_topology', 'get_resource_detail', 'read_object_events'].includes(command)) {
      const fixtures = await import('./dev/visual-qa-fixtures');
      if (command === 'get_resource_detail') return fixtures.visualQaTopologyDetail(args) as T;
      if (command === 'read_object_events') return fixtures.visualQaTopologyEvents as T;
      return fixtures.visualQaTopology(args) as T;
    }
    if (import.meta.env.DEV && visualQaRecoveryScenario === 'argocd' && command === 'argocd_resource_tree') {
      const fixtures = await import('./dev/visual-qa-fixtures');
      return fixtures.visualQaArgoTree(args) as T;
    }
    if (import.meta.env.DEV && visualQaRecoveryScenario === 'argocd' && command === 'read_pod_logs') {
      const fixtures = await import('./dev/visual-qa-fixtures');
      return { lines: fixtures.visualQaLogLines, containers: ['api', 'istio-proxy'], selectedContainer: 'api', ports: [] } as T;
    }
    if (import.meta.env.DEV && visualQaRecoveryEnabled) {
      const fixtures = await import('./dev/visual-qa-fixtures');
      return withRequestDeadline(fixtures.readVisualQaRequest(command, args, visualQaRecoveryScenario === 'recovery-timeout') as Promise<T>, 'Reading cluster data', visualQaRecoveryScenario === 'recovery-timeout' ? 150 : 3_000);
    }
    const { invoke } = await import('@tauri-apps/api/core');
    const connecting = command === 'discover_cluster_catalog';
    return withRequestDeadline(invoke<T>(command, args), connecting ? 'Connecting to the cluster' : 'Reading cluster data', readDeadlineMs(connecting, activeClusterAuthMethod()));
  }

  // Argo CD: auto-detected from the catalog, like Lens' navigator entry.
  type ArgoAction = 'refresh' | 'hard-refresh' | 'sync' | 'rollback' | 'terminate' | 'set-auto-sync';
  type ArgoAppTab = 'overview' | 'graph' | 'parameters' | 'resources' | 'sync' | 'history' | 'events';
  type ArgoTreeNode = { id: string; parent: string; kind: string; name: string; namespace: string; health: string; info: string };
  type ArgoDialog = { action: ArgoAction; app: ArgoApp; historyId?: number; revision?: string; resources?: ArgoResource[]; enable?: boolean };
  let argoApps: ArgoApp[] = [];
  let argoSets: ArgoAppSet[] = [];
  let argoProjects: ArgoProject[] = [];
  let argoTab: 'apps' | 'sets' | 'projects' = 'apps';
  let argoScopeNote = '';
  let argoScope = 'all namespaces';
  let selectedArgoSetKey = '';
  let selectedArgoProjectKey = '';
  let loadingArgo = false;
  let argoError = '';
  let argoClusterId = '';
  let argoRequestGeneration = 0;
  let argoFilter: 'all' | 'attention' = 'all';
  let argoSearch = '';
  let selectedArgoKey = '';
  let argoDialog: ArgoDialog | null = null;
  let runningArgoAction = false;
  let argoAppTab: ArgoAppTab = 'overview';
  // Graph: managed resources from the Application plus their live children (ReplicaSets, Pods…).
  let argoTreeNodes: ArgoTreeNode[] = [];
  let argoTreeKey = '';
  let argoTreeLoading = false;
  let argoTreeError = '';
  let argoGraphExpanded = new Set<string>();
  let argoTreeTimer: ReturnType<typeof window.setInterval> | undefined;
  $: argoGraphNodes = selectedArgoApp ? argoGraphInput(selectedArgoApp, argoTreeNodes) : [];
  $: argoGraphHealth = analyzeGraph(argoGraphNodes);
  // Failing children are laid out first and edges take the worst status below them, so the
  // path from the Application to a failure reads in red, like Argo CD's resource tree.
  $: argoGraph = selectedArgoApp ? layoutGraph(argoGraphNodes, argoGraphExpanded, undefined, (node) => -healthRank(argoGraphHealth.nodes.get(node.id)?.rollup || ''), (node) => argoGraphHealth.nodes.get(node.id)?.rollup || node.health || '') : null;
  let argoGraphFilter = 'all';
  let argoGraphScale = 1;
  let argoGraphViewport: HTMLDivElement | undefined;
  let argoGraphFitKey = '';
  let argoGraphFocus = '';
  $: if (argoAppTab === 'graph' && argoGraph && argoGraphViewport && argoGraphFitKey !== argoTreeKey + argoGraph.nodes.length) {
    argoGraphFitKey = argoTreeKey + argoGraph.nodes.length;
    void tick().then(() => fitArgoGraph(0.85)).then(() => {
      // Open on the first failure, so what is broken is in view without searching.
      const first = argoGraphHealth.summary.failures[0];
      if (first) void focusArgoGraphNode(first.id, false);
    });
  }

  /** Scales the graph to fit the view (never above 100%), like Argo CD's "fit" control. */
  function fitArgoGraph(floor = 0.45) {
    if (!argoGraph || !argoGraphViewport) return;
    const width = argoGraphViewport.clientWidth - 40;
    const height = argoGraphViewport.clientHeight - 40;
    argoGraphScale = Math.max(floor, Math.min(1, width / argoGraph.width, height / argoGraph.height));
  }

  function zoomArgoGraph(step: number) {
    argoGraphScale = Math.max(0.35, Math.min(1.6, Math.round((argoGraphScale + step) * 100) / 100));
  }

  /** Centers a node in the view and briefly highlights it. */
  async function focusArgoGraphNode(id: string, flash = true) {
    const node = argoGraph?.nodes.find((candidate) => candidate.id === id);
    if (!node && argoGraph) {
      // The node is folded into "+N more": expand its parent first.
      const parent = argoGraphNodes.find((candidate) => candidate.id === id)?.parent;
      if (parent) argoGraphExpanded = new Set([...argoGraphExpanded, parent]);
      await tick();
    }
    const target = argoGraph?.nodes.find((candidate) => candidate.id === id);
    if (!target || !argoGraphViewport) return;
    argoGraphViewport.scrollTo({ left: Math.max(0, (target.x + 132) * argoGraphScale - argoGraphViewport.clientWidth / 2 + 20), top: Math.max(0, (target.y + 32) * argoGraphScale - argoGraphViewport.clientHeight / 2 + 20), behavior: 'smooth' });
    if (!flash) return;
    argoGraphFocus = id;
    window.setTimeout(() => { if (argoGraphFocus === id) argoGraphFocus = ''; }, 1800);
  }

  /** Drag the empty canvas to pan, like a map. */
  function panArgoGraph(event: PointerEvent) {
    if (!argoGraphViewport || (event.target as Element).closest('button') || event.button !== 0) return;
    const viewport = argoGraphViewport;
    const start = { x: event.clientX, y: event.clientY, left: viewport.scrollLeft, top: viewport.scrollTop };
    viewport.classList.add('argo-graph-panning');
    const move = (next: PointerEvent) => {
      viewport.scrollLeft = start.left - (next.clientX - start.x);
      viewport.scrollTop = start.top - (next.clientY - start.y);
    };
    const stop = () => {
      viewport.classList.remove('argo-graph-panning');
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', stop);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', stop);
  }

  function argoGraphZoomKeys(event: WheelEvent) {
    if (!event.ctrlKey && !event.metaKey) return;
    event.preventDefault();
    zoomArgoGraph(event.deltaY < 0 ? 0.08 : -0.08);
  }
  $: syncArgoTree(argoAppTab === 'graph' && selectedArgoApp ? selectedArgoApp : null);
  let argoResourceFilter: 'all' | 'outofsync' | 'unhealthy' | 'prune' = 'all';
  let argoResourceSearch = '';
  let collapsedArgoKinds: Record<string, boolean> = {};
  let argoPodChildren: Record<string, { loading: boolean; pods: ResourceObject[]; error: string }> = {};
  let argoEvents: ClusterEvent[] = [];
  let argoEventsKey = '';
  let loadingArgoEvents = false;
  let argoEventsError = '';
  let argoSyncOptions = { revision: '', prune: false, dryRun: false, applyOutOfSyncOnly: false, force: false };
  let argoAutoSyncOptions = { prune: false, selfHeal: true };
  $: argoVisibleResources = selectedArgoApp ? filterArgoResources(selectedArgoApp.resources, argoResourceFilter, argoResourceSearch) : [];
  $: argoResourceGroups = resourcesByKind(argoVisibleResources);
  $: argoProblemResources = selectedArgoApp ? selectedArgoApp.resources.filter((resource) => resource.sync === 'OutOfSync' || ['Degraded', 'Missing'].includes(resource.health) || resource.requiresPruning) : [];
  $: if (argoAppTab === 'events' && selectedArgoApp && argoEventsKey !== `${activeClusterId}|${argoKey(selectedArgoApp)}`) void loadArgoEvents(selectedArgoApp);
  $: argoApplicationResource = catalog.resources.find((resource) => resource.group === 'argoproj.io' && resource.kind === 'Application') || null;
  $: argoSetResource = catalog.resources.find((resource) => resource.group === 'argoproj.io' && resource.kind === 'ApplicationSet') || null;
  $: argoProjectResource = catalog.resources.find((resource) => resource.group === 'argoproj.io' && resource.kind === 'AppProject') || null;
  $: selectedArgoSet = argoSets.find((set) => `${set.namespace}/${set.name}` === selectedArgoSetKey) || null;
  $: selectedArgoProject = argoProjects.find((project) => `${project.namespace}/${project.name}` === selectedArgoProjectKey) || null;
  $: visibleArgoSets = argoSets.filter((set) => `${set.name} ${set.project} ${set.generators.join(' ')}`.toLowerCase().includes(argoSearch.toLowerCase()));
  $: visibleArgoProjects = argoProjects.filter((project) => `${project.name} ${project.description}`.toLowerCase().includes(argoSearch.toLowerCase()));
  $: argoSummary = summarizeArgo(argoApps);
  $: visibleArgoApps = (argoFilter === 'attention' ? argoSummary.attention : argoApps)
    .filter((app) => matchesSearch(searchTokens(argoSearch), [app.name, app.project, app.destination, app.health, app.sync, app.operation, app.source]));
  $: selectedArgoApp = argoApps.find((app) => argoKey(app) === selectedArgoKey) || null;
  $: if (activeView === 'Argo CD' && activeClusterId && !loadingCatalog && !argoApplicationResource && catalog.resources.length) void navigateTo('Overview');
  $: if (activeView === 'OCM' && activeClusterId && !loadingCatalog && !ocmClusterResource && catalog.resources.length) void navigateTo('Overview');

  function focusOnMount(node: HTMLElement) {
    node.focus();
  }

  function argoKey(app: ArgoApp) {
    return `${app.namespace}/${app.name}`;
  }

  function manifestListRequest(resource: ResourceDescriptor, requestNamespace = 'all namespaces') {
    return {
      request: {
        kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
        context: activeCluster,
        group: resource.group,
        version: resource.version,
        kind: resource.kind,
        plural: resource.plural,
        namespaced: resource.namespaced,
        namespace: requestNamespace,
      },
    };
  }

  /** Lists cluster-wide, then falls back to the selected namespace and `argocd` when RBAC only allows a namespace. */
  async function listArgoManifests(resource: ResourceDescriptor) {
    const scopes = ['all namespaces', ...new Set([...namespaceNames(namespace), 'argocd'])];
    let lastError: unknown;
    for (const scope of scopes) {
      try {
        return { items: await invokeRead<Record<string, unknown>[]>('list_resource_manifests', manifestListRequest(resource, scope)), scope };
      } catch (error) {
        lastError = error;
        if (!isForbidden(error)) break;
      }
    }
    throw lastError;
  }

  async function loadArgoApps(force = false) {
    const resource = argoApplicationResource;
    if (!activeClusterId || !resource || (loadingArgo && !force)) return;
    const requestClusterId = activeClusterId;
    const requestGeneration = ++argoRequestGeneration;
    if (argoClusterId !== requestClusterId) {
      argoApps = [];
      argoSets = [];
      argoProjects = [];
    }
    loadingArgo = true;
    argoError = '';
    try {
      const [apps, sets, projects] = await Promise.all([
        listArgoManifests(resource),
        argoSetResource ? listArgoManifests(argoSetResource).catch(() => null) : null,
        argoProjectResource ? listArgoManifests(argoProjectResource).catch(() => null) : null,
      ]);
      if (requestGeneration !== argoRequestGeneration || requestClusterId !== activeClusterId) return;
      argoApps = apps.items.map(argoApplication);
      argoSets = (sets?.items || []).map((manifest) => argoApplicationSet(manifest, argoApps));
      argoProjects = (projects?.items || []).map((manifest) => argoProject(manifest, argoApps));
      argoScope = apps.scope;
      argoScopeNote = apps.scope === 'all namespaces' ? '' : `Showing ${apps.scope} only · you can't list Applications across all namespaces`;
      argoClusterId = requestClusterId;
      lastConnectionVerifiedAt = Date.now();
    } catch (error) {
      if (requestGeneration === argoRequestGeneration && requestClusterId === activeClusterId) argoError = String(error).replace(/^Error:\s*/, '');
    } finally {
      if (requestGeneration === argoRequestGeneration) loadingArgo = false;
    }
  }

  function argoNodeId(kind: string, namespace: string, name: string) {
    return `${kind}/${namespace}/${name}`;
  }

  function argoGraphInput(app: ArgoApp, tree: ArgoTreeNode[]): GraphInput[] {
    const managed = app.resources.map((resource) => ({
      id: argoNodeId(resource.kind, resource.namespace, resource.name),
      parent: 'app',
      kind: resource.kind,
      name: resource.name,
      namespace: resource.namespace,
      health: resource.health,
      sync: resource.sync,
      info: resource.healthMessage,
      managed: true,
    }));
    return [
      { id: 'app', parent: null, kind: 'Application', name: app.name, namespace: app.namespace, health: app.health, sync: app.sync, info: app.sources[0]?.targetRevision || '' },
      ...managed,
      ...tree.map((node) => ({ ...node, parent: node.parent })),
    ];
  }

  function syncArgoTree(app: ArgoApp | null) {
    const key = app ? `${activeClusterId}|${argoKey(app)}` : '';
    if (key === argoTreeKey) return;
    argoTreeKey = key;
    argoTreeNodes = [];
    argoTreeError = '';
    argoGraphExpanded = new Set();
    if (argoTreeTimer) window.clearInterval(argoTreeTimer);
    argoTreeTimer = undefined;
    if (!app || !app.inCluster) return;
    void loadArgoTree(app, key);
    // The Application feed is live; its Pods and ReplicaSets refresh every 10 seconds here.
    argoTreeTimer = window.setInterval(() => {
      if (!document.hidden && selectedArgoApp) void loadArgoTree(selectedArgoApp, key);
    }, 10_000);
  }

  async function loadArgoTree(app: ArgoApp, key: string) {
    if (argoTreeLoading && argoTreeNodes.length) return;
    argoTreeLoading = true;
    try {
      const nodes = await invokeRead<ArgoTreeNode[]>('argocd_resource_tree', {
        request: {
          kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
          context: activeCluster,
          roots: app.resources.filter((resource) => resource.namespace).map((resource) => ({ kind: resource.kind, name: resource.name, namespace: resource.namespace })),
        },
      });
      if (argoTreeKey === key) {
        argoTreeNodes = nodes;
        argoTreeError = '';
      }
    } catch (error) {
      if (argoTreeKey === key) argoTreeError = String(error).replace(/^Error:\s*/, '');
    } finally {
      argoTreeLoading = false;
    }
  }

  function openArgoGraphNode(node: GraphInput) {
    if (node.more) {
      argoGraphExpanded = new Set([...argoGraphExpanded, node.parent || '']);
      return;
    }
    if (!selectedArgoApp || node.id === 'app') return;
    if (node.kind === 'Pod') {
      void openArgoPodLogs(node.name, node.namespace || selectedArgoApp.namespace);
      return;
    }
    const managed = selectedArgoApp.resources.find((resource) => argoNodeId(resource.kind, resource.namespace, resource.name) === node.id);
    if (managed) void openArgoResource(managed);
  }

  // Live Pod logs inside the Argo CD view, like Argo CD's own Logs panel.
  let argoLog: { pod: string; namespace: string } | null = null;
  let argoLogLines: string[] = [];
  let argoLogContainers: string[] = [];
  let argoLogContainer = '';
  let argoLogStatus: LogStreamStatus = 'off';
  let argoLogError = '';
  let argoLogLoading = false;
  let argoLogStreamId = '';
  let argoLogFollow = true;
  let argoLogViewport: HTMLPreElement | undefined;
  $: argoLogEntries = groupLogLines(argoLogLines);
  $: if (argoLog && (activeView !== 'Argo CD' || !selectedArgoApp)) closeArgoLogs();

  async function openArgoPodLogs(pod: string, namespace: string, container = '') {
    stopArgoLogStream();
    argoLog = { pod, namespace };
    argoLogLines = [];
    argoLogError = '';
    argoLogContainer = container;
    argoLogFollow = true;
    argoLogLoading = true;
    const target = `${namespace}/${pod}/${container}`;
    try {
      const response = await invokeRead<PodLogResponse>('read_pod_logs', {
        request: { kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, context: activeCluster, namespace, pod, container: container || null, sinceTime: null, tailLines: 500 },
      });
      if (`${argoLog?.namespace}/${argoLog?.pod}/${container}` !== target) return;
      argoLogContainers = response.containers;
      argoLogContainer = response.selectedContainer || container;
      argoLogLines = response.lines;
      await tick();
      if (argoLogViewport) argoLogViewport.scrollTop = argoLogViewport.scrollHeight;
      const last = [...response.lines].reverse().map(logLineTimestamp).find(Boolean);
      void startArgoLogStream(last || new Date().toISOString());
    } catch (error) {
      if (`${argoLog?.namespace}/${argoLog?.pod}/${container}` === target) argoLogError = String(error).replace(/^Error:\s*/, '');
    } finally {
      argoLogLoading = false;
    }
  }

  async function startArgoLogStream(sinceTime: string) {
    if (!argoLog || !('__TAURI_INTERNALS__' in window)) return;
    const streamId = `argo-logs-${++logStreamSerial}`;
    argoLogStreamId = streamId;
    argoLogStatus = 'reconnecting';
    try {
      const [{ invoke }, { listen }] = await Promise.all([import('@tauri-apps/api/core'), import('@tauri-apps/api/event')]);
      logStreamUnlisten ??= await listen<LogStreamSignal>('kuberniva://log-stream', ({ payload }) => handleLogStreamSignal(payload));
      if (argoLogStreamId !== streamId || !argoLog) return;
      await invoke('start_log_stream', { request: { streamId, kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, context: activeCluster, namespace: argoLog.namespace, pod: argoLog.pod, container: argoLogContainer || null, sinceTime } });
    } catch (error) {
      if (argoLogStreamId === streamId) {
        argoLogStatus = 'off';
        argoLogError = `Live streaming is unavailable: ${String(error)}`;
      }
    }
  }

  function stopArgoLogStream() {
    if (!argoLogStreamId) return;
    const streamId = argoLogStreamId;
    argoLogStreamId = '';
    argoLogStatus = 'off';
    void import('@tauri-apps/api/core').then(({ invoke }) => invoke('stop_log_stream', { streamId })).catch(() => undefined);
  }

  function closeArgoLogs() {
    stopArgoLogStream();
    argoLog = null;
    argoLogLines = [];
  }

  async function handleArgoLogSignal(signal: LogStreamSignal) {
    argoLogStatus = signal.status;
    if (!signal.lines.length) return;
    const combined = [...argoLogLines, ...signal.lines];
    argoLogLines = combined.length > 5_000 ? combined.slice(-5_000) : combined;
    await tick();
    if (argoLogFollow && argoLogViewport) argoLogViewport.scrollTop = argoLogViewport.scrollHeight;
  }

  function argoLogScrolled() {
    if (!argoLogViewport) return;
    // Scrolling up pauses following; scrolling back to the end resumes it, like Argo CD.
    argoLogFollow = argoLogViewport.scrollHeight - argoLogViewport.scrollTop - argoLogViewport.clientHeight < 24;
  }

  function openArgoApp(app: ArgoApp) {
    selectedArgoKey = argoKey(app);
    argoAppTab = 'overview';
    argoResourceFilter = 'all';
    argoResourceSearch = '';
    collapsedArgoKinds = {};
    argoPodChildren = {};
    argoEvents = [];
    argoEventsKey = '';
  }

  function openArgoDialog(dialog: ArgoDialog) {
    if (dialog.action === 'sync') {
      argoSyncOptions = { revision: dialog.revision || dialog.app.sources[0]?.targetRevision || '', prune: false, dryRun: false, applyOutOfSyncOnly: false, force: false };
    }
    if (dialog.action === 'set-auto-sync' && dialog.enable) argoAutoSyncOptions = { prune: false, selfHeal: true };
    argoDialog = dialog;
  }

  function filterArgoResources(resources: ArgoResource[], filter: typeof argoResourceFilter, search: string) {
    const tokens = searchTokens(search);
    return resources.filter((resource) => (
      filter === 'all'
      || (filter === 'outofsync' && resource.sync === 'OutOfSync')
      || (filter === 'unhealthy' && ['Degraded', 'Missing', 'Progressing', 'Suspended'].includes(resource.health))
      || (filter === 'prune' && resource.requiresPruning)
    ) && matchesSearch(tokens, [resource.kind, resource.name, resource.namespace, resource.health, resource.sync, resource.requiresPruning ? 'prune' : '']));
  }

  function argoResourceKey(resource: ArgoResource) {
    return `${resource.group}/${resource.kind}/${resource.namespace}/${resource.name}`;
  }

  function argoHealthIcon(status: string) {
    return status === 'Healthy' ? Heart : status === 'Degraded' ? HeartCrack : status === 'Progressing' ? LoaderCircle : status === 'Missing' ? Ghost : status === 'Suspended' ? Pause : CircleQuestionMark;
  }

  function argoSyncIcon(status: string) {
    return status === 'Synced' ? CircleCheck : status === 'OutOfSync' ? CircleArrowUp : CircleQuestionMark;
  }

  function argoDuration(start: string, end: string) {
    const seconds = Math.round((Date.parse(end || new Date().toISOString()) - Date.parse(start)) / 1000);
    if (!Number.isFinite(seconds) || seconds < 0) return '—';
    if (seconds < 60) return `${seconds}s`;
    if (seconds < 3600) return seconds % 60 ? `${Math.floor(seconds / 60)}m ${seconds % 60}s` : `${seconds / 60}m`;
    return `${Math.floor(seconds / 3600)}h ${Math.floor((seconds % 3600) / 60)}m`;
  }

  function argoDescriptor(resource: ArgoResource) {
    return catalog.resources.find((candidate) => candidate.group === resource.group && candidate.kind === resource.kind) || null;
  }

  const ARGO_POD_PARENTS = new Set(['Deployment', 'StatefulSet', 'DaemonSet', 'ReplicaSet', 'Job']);

  function argoHasPods(app: ArgoApp, resource: ArgoResource) {
    return app.inCluster && ARGO_POD_PARENTS.has(resource.kind) && Boolean(argoDescriptor(resource));
  }

  async function toggleArgoPods(resource: ArgoResource) {
    const key = argoResourceKey(resource);
    if (argoPodChildren[key]) {
      const { [key]: _removed, ...rest } = argoPodChildren;
      argoPodChildren = rest;
      return;
    }
    const descriptor = argoDescriptor(resource);
    if (!descriptor) return;
    argoPodChildren = { ...argoPodChildren, [key]: { loading: true, pods: [], error: '' } };
    try {
      const pods = await invokeRead<ResourceObject[]>('list_workload_pods', {
        request: {
          kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
          context: activeCluster,
          group: descriptor.group,
          version: descriptor.version,
          kind: descriptor.kind,
          plural: descriptor.plural,
          namespace: resource.namespace,
          name: resource.name,
        },
      });
      if (argoPodChildren[key]) argoPodChildren = { ...argoPodChildren, [key]: { loading: false, pods, error: '' } };
    } catch (error) {
      if (argoPodChildren[key]) argoPodChildren = { ...argoPodChildren, [key]: { loading: false, pods: [], error: String(error).replace(/^Error:\s*/, '') } };
    }
  }

  async function openArgoResource(resource: ArgoResource) {
    const descriptor = argoDescriptor(resource);
    if (!descriptor) {
      notify(`${resource.kind} is not served by this cluster's API`);
      return;
    }
    await showObject(descriptor, { name: resource.name, namespace: resource.namespace || undefined });
  }

  async function loadArgoEvents(app: ArgoApp) {
    const key = `${activeClusterId}|${argoKey(app)}`;
    argoEventsKey = key;
    loadingArgoEvents = true;
    argoEventsError = '';
    try {
      const events = await invokeRead<ClusterEvent[]>('read_object_events', {
        kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
        context: activeCluster,
        namespace: app.namespace,
        kind: 'Application',
        name: app.name,
      });
      if (argoEventsKey === key) argoEvents = events;
    } catch (error) {
      if (argoEventsKey === key) argoEventsError = String(error).replace(/^Error:\s*/, '');
    } finally {
      if (argoEventsKey === key) loadingArgoEvents = false;
    }
  }

  async function copyText(value: string, label: string) {
    try {
      if ('__TAURI_INTERNALS__' in window) {
        const { writeText } = await import('@tauri-apps/plugin-clipboard-manager');
        await writeText(value, { label });
      } else {
        await navigator.clipboard.writeText(value);
      }
      notify(`Copied ${label}`);
    } catch (error) {
      notify(`Could not copy ${label}: ${String(error)}`);
    }
  }

  function argoActionOptions(dialog: ArgoDialog) {
    if (dialog.action === 'sync') {
      return {
        ...argoSyncOptions,
        revision: argoSyncOptions.revision.trim(),
        resources: (dialog.resources || []).map((resource) => ({ group: resource.group, kind: resource.kind, name: resource.name, namespace: resource.namespace })),
      };
    }
    if (dialog.action === 'rollback') return { historyId: dialog.historyId, prune: argoSyncOptions.prune };
    if (dialog.action === 'set-auto-sync') return { enabled: Boolean(dialog.enable), ...argoAutoSyncOptions };
    return {};
  }

  async function runArgoAction() {
    const dialog = argoDialog;
    const resource = argoApplicationResource;
    if (!dialog || !resource || runningArgoAction) return;
    runningArgoAction = true;
    const verb: Record<ArgoAction, string> = { refresh: 'Refresh requested for', 'hard-refresh': 'Hard refresh requested for', sync: dialog.resources?.length ? 'Selective sync started for' : 'Sync started for', rollback: 'Rollback started for', terminate: 'Termination requested for', 'set-auto-sync': dialog.enable ? 'Auto-sync turned on for' : 'Auto-sync turned off for' };
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('argocd_application_action', {
        request: {
          kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
          context: activeCluster,
          version: resource.version,
          namespace: dialog.app.namespace,
          name: dialog.app.name,
          action: dialog.action,
          options: argoActionOptions(dialog),
        },
      });
      notify(`${verb[dialog.action]} ${dialog.app.name}`);
      argoDialog = null;
      if (dialog.action === 'sync' || dialog.action === 'rollback') argoAppTab = 'sync';
      window.setTimeout(() => void loadArgoApps(true), 1_500);
      window.setTimeout(() => void loadArgoApps(true), 6_000);
    } catch (error) {
      notify(`Could not ${dialog.action.replace(/-/g, ' ')} ${dialog.app.name}: ${String(error).replace(/^Error:\s*/, '')}`);
    } finally {
      runningArgoAction = false;
    }
  }

  // Helm: releases read from Helm's own storage (Secrets labelled owner=helm).
  type HelmRelease = { name: string; namespace: string; revision: number; status: string; chart: string; chartVersion: string; appVersion: string; updated: string; description: string };
  type HelmReleaseDetail = { release: HelmRelease; notes: string; values: string; manifest: string; chartDescription: string; history: HelmRelease[] };
  let helmReleases: HelmRelease[] = [];
  let loadingHelm = false;
  let helmError = '';
  let helmClusterKey = '';
  let helmSearch = '';
  let selectedHelmKey = '';
  let helmDetail: HelmReleaseDetail | null = null;
  let loadingHelmDetail = false;
  let helmDetailError = '';
  let helmDetailTab: 'values' | 'notes' | 'manifest' | 'history' = 'values';
  let helmListPercent = 58;
  const helmColumnsAll: GridColumn[] = [
    { key: 'name', label: 'Release', width: 'minmax(130px, 1.2fr)' }, { key: 'namespace', label: 'Namespace', width: 'minmax(90px, .8fr)' },
    { key: 'chart', label: 'Chart', width: 'minmax(110px, 1fr)' }, { key: 'appVersion', label: 'App version', width: 'minmax(80px, .6fr)' },
    { key: 'revision', label: 'Rev', width: '48px' }, { key: 'status', label: 'Status', width: '104px' }, { key: 'updated', label: 'Updated', width: '72px' },
  ];
  // Beside an open release the list keeps only what identifies it, so nothing is cut off.
  const HELM_COMPACT = new Set(['name', 'status']);
  $: helmCompact = Boolean(selectedHelmKey);
  $: helmColumns = helmCompact ? helmColumnsAll.filter((column) => HELM_COMPACT.has(column.key)) : helmColumnsAll;
  $: visibleHelmReleases = helmReleases.filter((release) => matchesSearch(searchTokens(helmSearch), [release.name, release.namespace, release.chart, release.chartVersion, release.appVersion, release.status]));
  $: selectedHelmRelease = helmReleases.find((release) => helmKey(release) === selectedHelmKey) || null;
  $: if (activeView === 'Helm' && activeClusterId && helmClusterKey && helmClusterKey !== `${activeClusterId}|${namespace}`) void loadHelmReleases(true);

  let topology: Topology | null = null;
  let topologyKey = '';
  let loadingTopology = false;
  let topologyError = '';
  let topologySearch = '';
  let topologyProblemsOnly = false;
  let topologyExpanded = new Set<string>();
  let topologyUpdatedAt = 0;
  let topologyTimer: ReturnType<typeof window.setInterval> | undefined;
  $: topologyLayout = topology ? layoutTopology(topology, { search: topologySearch, problemsOnly: topologyProblemsOnly, expanded: topologyExpanded }) : null;
  $: topologyProblems = topology ? topology.nodes.filter((node) => PROBLEM_HEALTH.has(node.health)).length : 0;
  $: if (activeView === 'Topology' && activeClusterId && topologyKey && topologyKey !== `${activeClusterId}|${namespace}`) void loadTopology(true);

  async function loadTopology(force = false) {
    if (!activeClusterId || (loadingTopology && !force)) return;
    const key = `${activeClusterId}|${namespace}`;
    if (topologyKey !== key) {
      topology = null;
      topologyExpanded = new Set();
    }
    topologyKey = key;
    loadingTopology = true;
    try {
      const next = await invokeRead<Topology>('cluster_topology', { request: { kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, context: activeCluster, namespace } });
      if (topologyKey === key) {
        topology = next;
        topologyError = '';
        topologyUpdatedAt = Date.now();
        lastConnectionVerifiedAt = Date.now();
      }
    } catch (error) {
      if (topologyKey === key) topologyError = String(error).replace(/^Error:\s*/, '');
    } finally {
      if (topologyKey === key) loadingTopology = false;
    }
  }

  /** The topology is a snapshot of many object types; it refreshes every 15 seconds while open. */
  function startTopologyRefresh() {
    if (topologyTimer) window.clearInterval(topologyTimer);
    topologyTimer = window.setInterval(() => {
      if (activeView !== 'Topology') {
        window.clearInterval(topologyTimer);
        topologyTimer = undefined;
      } else if (!document.hidden && !loadingTopology) void loadTopology();
    }, 15_000);
  }

  type TopologyTab = 'overview' | 'yaml' | 'events';
  type TopologyLink = { label: string; node: TopologyNode };
  let topologySelected: TopologyNode | null = null;
  let topologyTab: TopologyTab = 'overview';
  let topologyDetail: ResourceDetail | null = null;
  let topologyDetailError = '';
  let loadingTopologyDetail = false;
  let topologyEvents: ClusterEvent[] = [];
  let loadingTopologyEvents = false;
  let topologyDetailKey = '';
  const TOPOLOGY_LINK_LABELS: Record<string, [string, string]> = {
    routes: ['Routes to', 'Routed from'], selects: ['Selects', 'Selected by'], owns: ['Owns', 'Owned by'], uses: ['Uses', 'Used by'],
  };
  const topologyId = (node: Pick<TopologyNode, 'kind' | 'namespace' | 'name'>) => `${node.kind}/${node.namespace}/${node.name}`;
  // The selected object as of the latest refresh; null once it has left the cluster.
  $: topologyCurrent = topologySelected && topology ? topology.nodes.find((node) => node.id === topologyId(topologySelected!)) || null : null;
  $: topologyLinks = topologySelected && topology ? linksFor(topologyId(topologySelected), topology) : [];
  $: topologySummary = topologySelected && topologyDetail ? summarizeObject(topologySelected.kind, topologyDetail.manifest) : null;
  $: if (activeView !== 'Topology' && topologySelected) closeTopologyDetail();

  function linksFor(id: string, graph: Topology): TopologyLink[] {
    const byId = new Map(graph.nodes.map((node) => [node.id, node]));
    const links: TopologyLink[] = [];
    for (const edge of graph.edges) {
      const [outLabel, inLabel] = TOPOLOGY_LINK_LABELS[edge.relation] || ['Links to', 'Linked from'];
      if (edge.from === id && byId.has(edge.to)) links.push({ label: outLabel, node: byId.get(edge.to)! });
      if (edge.to === id && byId.has(edge.from)) links.push({ label: inLabel, node: byId.get(edge.from)! });
    }
    return links;
  }

  function topologyDescriptor(node: TopologyNode) {
    return catalog.resources.find((candidate) => candidate.group === node.group && candidate.kind === node.kind) || null;
  }

  /** Opens an object's details over the map; the map stays where it is. */
  function openTopologyNode(node: TopologyNode) {
    if (node.moreOf) {
      topologyExpanded = new Set([...topologyExpanded, node.moreOf]);
      return;
    }
    topologySelected = node;
    topologyTab = 'overview';
    topologyDetail = null;
    topologyDetailError = '';
    topologyEvents = [];
    topologyDetailKey = `${activeClusterId}|${topologyId(node)}`;
    if (node.health !== 'Missing') void loadTopologyDetail(node, topologyDetailKey);
  }

  function closeTopologyDetail() {
    topologySelected = null;
    topologyDetail = null;
    topologyDetailKey = '';
  }

  async function loadTopologyDetail(node: TopologyNode, key: string) {
    const descriptor = topologyDescriptor(node);
    if (!descriptor) {
      topologyDetailError = `${node.kind} is not served by this cluster's API`;
      return;
    }
    loadingTopologyDetail = true;
    try {
      const detail = await invokeRead<ResourceDetail>('get_resource_detail', {
        request: {
          kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, context: activeCluster,
          group: descriptor.group, version: descriptor.version, kind: descriptor.kind, plural: descriptor.plural,
          namespaced: descriptor.namespaced, namespace: node.namespace || null, name: node.name,
        },
      });
      if (topologyDetailKey !== key) return;
      // Secret values never reach the popup: only key names are kept.
      topologyDetail = node.kind === 'Secret' ? { manifest: redactSecret('Secret', detail.manifest), yaml: '' } : detail;
      topologyDetailError = '';
    } catch (error) {
      if (topologyDetailKey === key) topologyDetailError = String(error).replace(/^Error:\s*/, '');
    } finally {
      if (topologyDetailKey === key) loadingTopologyDetail = false;
    }
  }

  async function showTopologyTab(tab: TopologyTab) {
    topologyTab = tab;
    if (tab !== 'events' || !topologySelected || loadingTopologyEvents) return;
    const node = topologySelected;
    const key = topologyDetailKey;
    loadingTopologyEvents = true;
    try {
      const events = await invokeRead<ClusterEvent[]>('read_object_events', {
        kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, context: activeCluster,
        namespace: node.namespace, kind: node.kind, name: node.name,
      });
      if (topologyDetailKey === key) topologyEvents = events;
    } catch {
      if (topologyDetailKey === key) topologyEvents = [];
    } finally {
      loadingTopologyEvents = false;
    }
  }

  function openTopologyIn(node: TopologyNode, action: 'open' | 'logs' | 'shell') {
    const object = { name: node.name, namespace: node.namespace };
    closeTopologyDetail();
    if (action === 'logs') {
      void openPodLogs(object, [], 'Topology');
      return;
    }
    void openArgoResource({ group: node.group, version: '', kind: node.kind, name: node.name, namespace: node.namespace, sync: '', health: node.health, healthMessage: '', requiresPruning: false, hook: false }).then(() => {
      const descriptor = topologyDescriptor(node);
      if (action === 'shell' && descriptor) void openWorkloadTerminal(descriptor, object);
    });
  }

  const TOPOLOGY_ICONS: Record<string, typeof Globe> = {
    Namespace: Boxes, ServiceAccount: KeyRound, Role: Shield, RoleBinding: Shield, ClusterRole: ShieldCheck, ClusterRoleBinding: ShieldCheck, HorizontalPodAutoscaler: Zap, EndpointSlice: NetworkIcon, Endpoints: NetworkIcon, NetworkPolicy: Shield, CustomResourceDefinition: Blocks,
    Gateway: Globe, Ingress: Globe, HTTPRoute: Globe, GRPCRoute: Globe, Service: Network,
    Deployment: Workflow, StatefulSet: Database, DaemonSet: Server, ReplicaSet: Blocks, CronJob: Clock, Job: Clock,
    Pod: Container, ConfigMap: FileText, Secret: KeyRound, PersistentVolumeClaim: HardDrive,
  };

  function topologyTone(health: string) {
    return health === 'Missing' ? 'bad' : argoTone(health);
  }

  function helmKey(release: { namespace: string; name: string }) {
    return `${release.namespace}/${release.name}`;
  }

  function helmTone(status: string) {
    return status === 'deployed' ? 'ok' : status === 'failed' ? 'bad' : status.startsWith('pending') || status === 'uninstalling' ? 'warn' : 'none';
  }

  async function loadHelmReleases(force = false) {
    if (!activeClusterId || (loadingHelm && !force)) return;
    const key = `${activeClusterId}|${namespace}`;
    if (helmClusterKey !== key) {
      helmReleases = [];
      selectedHelmKey = '';
      helmDetail = null;
    }
    helmClusterKey = key;
    loadingHelm = true;
    helmError = '';
    try {
      const releases = await invokeRead<HelmRelease[]>('list_helm_releases', { request: { kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, context: activeCluster, namespace } });
      if (helmClusterKey === key) {
        helmReleases = releases;
        lastConnectionVerifiedAt = Date.now();
        if (selectedHelmRelease) void loadHelmDetail(selectedHelmRelease);
      }
    } catch (error) {
      if (helmClusterKey === key) helmError = String(error).replace(/^Error:\s*/, '');
    } finally {
      if (helmClusterKey === key) loadingHelm = false;
    }
  }

  async function loadHelmDetail(release: HelmRelease, revision?: number) {
    const key = helmKey(release);
    selectedHelmKey = key;
    loadingHelmDetail = true;
    helmDetailError = '';
    try {
      const detail = await invokeRead<HelmReleaseDetail>('get_helm_release', { request: { kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, context: activeCluster, namespace: release.namespace, name: release.name, revision: revision ?? null } });
      if (selectedHelmKey === key) helmDetail = detail;
    } catch (error) {
      if (selectedHelmKey === key) helmDetailError = String(error).replace(/^Error:\s*/, '');
    } finally {
      if (selectedHelmKey === key) loadingHelmDetail = false;
    }
  }

  /** Puts a command in the built-in CLI for review; nothing runs until Enter. */
  function prefillCli(command: string) {
    if (!activeClusterId) return;
    // A terminal that is busy or already has something typed keeps it.
    const free = activeCliTab && !activeCliTab.runId && !activeCliTab.draft.trim() ? activeCliTab.id : openCliTab();
    cliTabs = updateCliTab(cliTabs, free, { draft: command });
    showCliTab(free);
  }

  // Open Cluster Management hub: detected from the ManagedCluster API.
  const ocmGroups = { cluster: 'cluster.open-cluster-management.io', work: 'work.open-cluster-management.io', policy: 'policy.open-cluster-management.io', addon: 'addon.open-cluster-management.io' };
  $: ocmClusterResource = catalog.resources.find((resource) => resource.group === ocmGroups.cluster && resource.kind === 'ManagedCluster') || null;
  $: ocmDescriptors = {
    sets: catalog.resources.find((resource) => resource.group === ocmGroups.cluster && resource.kind === 'ManagedClusterSet') || null,
    placements: catalog.resources.find((resource) => resource.group === ocmGroups.cluster && resource.kind === 'Placement') || null,
    decisions: catalog.resources.find((resource) => resource.group === ocmGroups.cluster && resource.kind === 'PlacementDecision') || null,
    works: catalog.resources.find((resource) => resource.group === ocmGroups.work && resource.kind === 'ManifestWork') || null,
    policies: catalog.resources.find((resource) => resource.group === ocmGroups.policy && resource.kind === 'Policy') || null,
    addons: catalog.resources.find((resource) => resource.group === ocmGroups.addon && resource.kind === 'ManagedClusterAddOn') || null,
  };
  type OcmTab = 'clusters' | 'sets' | 'placements' | 'works' | 'policies';
  let ocmTab: OcmTab = 'clusters';
  let ocmRaw: Record<string, Record<string, unknown>[]> = {};
  let ocmClusterManifests: Record<string, unknown>[] = [];
  let loadingOcm = false;
  let ocmError = '';
  let ocmClusterId = '';
  let ocmSearch = '';
  let selectedOcmCluster = '';
  $: ocmClusters = ocmClusterManifests.map((manifest) => managedCluster(manifest)).sort((left, right) => left.name.localeCompare(right.name));
  $: ocmSets = (ocmRaw.sets || []).map((manifest) => ocmClusterSet(manifest, ocmClusters));
  $: ocmPlacements = (ocmRaw.placements || []).map((manifest) => ocmPlacement(manifest, ocmRaw.decisions || []));
  $: ocmWorks = (ocmRaw.works || []).map((manifest) => ocmManifestWork(manifest));
  $: ocmPolicies = (ocmRaw.policies || []).filter((manifest) => !String(((manifest.metadata as Record<string, unknown>)?.labels as Record<string, unknown> | undefined)?.['policy.open-cluster-management.io/root-policy'] || '')).map((manifest) => ocmPolicy(manifest));
  $: ocmAddons = (ocmRaw.addons || []).map((manifest) => {
    const metadata = (manifest.metadata || {}) as Record<string, unknown>;
    const conditions = (((manifest.status || {}) as Record<string, unknown>).conditions || []) as Record<string, unknown>[];
    return { name: String(metadata.name || ''), cluster: String(metadata.namespace || ''), available: String(conditions.find((condition) => condition.type === 'Available')?.status || 'Unknown') };
  });
  $: ocmSearchTokens = searchTokens(ocmSearch);
  $: visibleOcmClusters = ocmClusters.filter((cluster) => matchesSearch(ocmSearchTokens, [cluster.name, cluster.health, cluster.clusterSet, cluster.kubernetes, ...cluster.claims.map((claim) => claim.value), ...cluster.labels.map(([key, value]) => `${key}=${value}`)]));
  $: ocmSummary = { total: ocmClusters.length, healthy: ocmClusters.filter((cluster) => cluster.health === 'Healthy').length, degraded: ocmClusters.filter((cluster) => cluster.health === 'Degraded' || cluster.health === 'Unknown').length, pending: ocmClusters.filter((cluster) => cluster.health === 'Pending').length };
  $: selectedOcm = ocmClusters.find((cluster) => cluster.name === selectedOcmCluster) || null;
  const ocmClusterColumnsAll: GridColumn[] = [
    { key: 'name', label: 'Cluster', width: 'minmax(130px, 1.2fr)' }, { key: 'health', label: 'Status', width: '104px' },
    { key: 'set', label: 'Cluster set', width: 'minmax(80px, .8fr)' }, { key: 'version', label: 'Kubernetes', width: 'minmax(80px, .6fr)' },
    { key: 'platform', label: 'Platform', width: 'minmax(70px, .7fr)' }, { key: 'cpu', label: 'CPU', width: 'minmax(70px, .5fr)' }, { key: 'memory', label: 'Memory', width: 'minmax(70px, .5fr)' },
  ];
  // Beside an open cluster the list keeps the name and status; the details show the rest.
  $: ocmCompact = Boolean(selectedOcm);
  $: ocmClusterColumns = ocmCompact ? ocmClusterColumnsAll.filter((column) => column.key === 'name' || column.key === 'health') : ocmClusterColumnsAll;

  function ocmClaim(cluster: OcmCluster, ...names: string[]) {
    return cluster.claims.find((claim) => names.includes(claim.name))?.value || '';
  }

  async function loadOcm(force = false) {
    if (!activeClusterId || !ocmClusterResource || (loadingOcm && !force)) return;
    const requestClusterId = activeClusterId;
    if (ocmClusterId !== requestClusterId) { ocmRaw = {}; ocmClusterManifests = []; selectedOcmCluster = ''; }
    loadingOcm = true;
    ocmError = '';
    const read = (resource: ResourceDescriptor | null) => resource
      ? invokeRead<Record<string, unknown>[]>('list_resource_manifests', manifestListRequest(resource)).catch(() => [] as Record<string, unknown>[])
      : Promise.resolve([] as Record<string, unknown>[]);
    try {
      const [clusters, sets, placements, decisions, works, policies, addons] = await Promise.all([
        invokeRead<Record<string, unknown>[]>('list_resource_manifests', manifestListRequest(ocmClusterResource)),
        read(ocmDescriptors.sets), read(ocmDescriptors.placements), read(ocmDescriptors.decisions), read(ocmDescriptors.works), read(ocmDescriptors.policies), read(ocmDescriptors.addons),
      ]);
      if (requestClusterId !== activeClusterId) return;
      ocmClusterManifests = clusters;
      ocmRaw = { sets, placements, decisions, works, policies, addons };
      ocmClusterId = requestClusterId;
      lastConnectionVerifiedAt = Date.now();
    } catch (error) {
      if (requestClusterId === activeClusterId) ocmError = String(error).replace(/^Error:\s*/, '');
    } finally {
      if (requestClusterId === activeClusterId) loadingOcm = false;
    }
  }

  // Gateway API context: routes attached to a Gateway, or routing traffic to a Service.
  let routeContextKey = '';
  let routeContextLoading = false;
  let routeContextError = '';
  let routeContextRoutes: RouteSummary[] = [];
  $: gatewayRouteResources = catalog.resources.filter((resource) => resource.group === 'gateway.networking.k8s.io' && /Route$/.test(resource.kind));
  $: void syncRouteContext(editorResource, editorObject, loadingEditor, gatewayRouteResources);

  async function syncRouteContext(resource: ResourceDescriptor | null, object: ResourceObject | null, loading: boolean, routeResources: ResourceDescriptor[]) {
    const kind = resource?.kind === 'Gateway' && resource.group === 'gateway.networking.k8s.io' ? 'Gateway' : resource?.kind === 'Service' && !resource.group ? 'Service' : '';
    if (!object || loading || !kind || !routeResources.length) {
      if (!object || !kind) routeContextKey = '';
      return;
    }
    const key = `${activeClusterId}|${kind}|${object.namespace || ''}|${object.name}`;
    if (key === routeContextKey) return;
    routeContextKey = key;
    routeContextLoading = true;
    routeContextError = '';
    routeContextRoutes = [];
    const results = await Promise.allSettled(routeResources.map((routeResource) =>
      invokeRead<Record<string, unknown>[]>('list_resource_manifests', manifestListRequest(routeResource))));
    if (routeContextKey !== key) return;
    const routes = results.flatMap((result) => (result.status === 'fulfilled' ? result.value : []));
    const failure = results.find((result): result is PromiseRejectedResult => result.status === 'rejected');
    routeContextRoutes = kind === 'Gateway'
      ? routesAttachedToGateway(routes, object.name, object.namespace || '')
      : routesTargetingService(routes, object.name, object.namespace || '');
    routeContextError = failure && !routes.length ? String(failure.reason).replace(/^Error:\s*/, '') : '';
    routeContextLoading = false;
  }

  async function openRouteSummary(route: RouteSummary) {
    const descriptor = gatewayRouteResources.find((resource) => resource.kind === route.kind);
    if (!descriptor) return;
    await showObject(descriptor, { name: route.name, namespace: route.namespace || undefined });
  }

  function routesByParent(routes: RouteSummary[]) {
    const groups = new Map<string, RouteSummary[]>();
    for (const route of routes) {
      for (const parent of route.parents.length ? route.parents : ['No parent Gateway']) groups.set(parent, [...(groups.get(parent) || []), route]);
    }
    return [...groups.entries()].sort(([left], [right]) => left.localeCompare(right));
  }

  function manifestText(manifest: Record<string, unknown> | null, ...path: string[]) {
    let value: unknown = manifest;
    for (const key of path) value = value && typeof value === 'object' ? (value as Record<string, unknown>)[key] : undefined;
    return typeof value === 'string' || typeof value === 'number' ? String(value) : '';
  }

  function activeClusterAuthMethod() {
    return clusters.find((cluster) => cluster.id === activeClusterId)?.authMethod;
  }

  function persistWorkspace() {
    try {
      if (activeClusterId) persistedClusterNamespaces = { ...persistedClusterNamespaces, [activeClusterId]: namespace };
      const workspace: PersistedWorkspace = {
        version: 7,
        sourceConfigured,
        kubeconfigPath,
        kubeconfigPaths: kubeconfigSources,
        clusters: clusters.map((cluster) => ({ ...cluster, status: 'Not connected', tone: 'gray' })),
        sidebarWidth,
        sidebarHidden,
        clusterNamespaces: persistedClusterNamespaces,
        favoriteClusterIds: favoriteClusterIds.filter((id) => clusters.some((cluster) => cluster.id === id)).slice(0, 10),
        favoriteClusterNames: Object.fromEntries(
          favoriteClusterIds
            .filter((id) => clusters.some((cluster) => cluster.id === id))
            .slice(0, 10)
            .flatMap((id) => {
              const label = favoriteClusterNames[id]?.trim();
              return label ? [[id, label]] : [];
            }),
        ),
        theme,
      };
      window.localStorage.setItem(workspaceStorageKey, JSON.stringify(workspace));
    } catch {
      // Workspace preferences are useful, but never required for a live connection.
    }
  }

  function loadWorkspacePreference(): PersistedWorkspace | null {
    try {
      const raw = window.localStorage.getItem(workspaceStorageKey);
      if (!raw) return null;
      const parsed = JSON.parse(raw) as {
        version?: number;
        sourceConfigured?: unknown;
        kubeconfigPath?: unknown;
        kubeconfigPaths?: unknown;
        clusters?: unknown;
        sidebarWidth?: unknown;
        sidebarHidden?: unknown;
        clusterNamespaces?: unknown;
        favoriteClusterIds?: unknown;
        favoriteClusterNames?: unknown;
        theme?: unknown;
      };
      if ((parsed.version !== 1 && parsed.version !== 2 && parsed.version !== 3 && parsed.version !== 4 && parsed.version !== 5 && parsed.version !== 6 && parsed.version !== 7) || typeof parsed.sourceConfigured !== 'boolean' || typeof parsed.kubeconfigPath !== 'string') return null;
      const kubeconfigPaths = parsed.version >= 2 && Array.isArray(parsed.kubeconfigPaths)
        ? [...new Set(parsed.kubeconfigPaths.filter((path): path is string => typeof path === 'string').map((path) => path.trim()))]
        : [parsed.kubeconfigPath.trim()];
      const cachedClusters = Array.isArray(parsed.clusters)
        ? parsed.clusters.flatMap((candidate) => {
          if (!candidate || typeof candidate !== 'object' || Array.isArray(candidate)) return [];
          const cluster = candidate as Partial<Cluster>;
          if (typeof cluster.id !== 'string' || typeof cluster.name !== 'string' || typeof cluster.provider !== 'string') return [];
          return [{
            id: cluster.id,
            name: cluster.name,
            provider: cluster.provider,
            status: 'Not connected',
            tone: 'gray',
            authMethod: typeof cluster.authMethod === 'string' ? cluster.authMethod : undefined,
            namespace: typeof cluster.namespace === 'string' ? cluster.namespace : undefined,
            kubeconfigPath: typeof cluster.kubeconfigPath === 'string' ? cluster.kubeconfigPath : undefined,
            sourceId: typeof cluster.sourceId === 'string' ? cluster.sourceId : undefined,
          }];
        })
        : [];
      const clusterNamespaces = parsed.clusterNamespaces && typeof parsed.clusterNamespaces === 'object' && !Array.isArray(parsed.clusterNamespaces)
        ? Object.fromEntries(Object.entries(parsed.clusterNamespaces).filter(([id, selectedNamespace]) => Boolean(id) && typeof selectedNamespace === 'string'))
        : {};
      const favoriteClusterIds = Array.isArray(parsed.favoriteClusterIds)
        ? [...new Set(parsed.favoriteClusterIds.filter((id): id is string => typeof id === 'string' && cachedClusters.some((cluster) => cluster.id === id)))].slice(0, 10)
        : [];
      const favoriteClusterNames = parsed.favoriteClusterNames && typeof parsed.favoriteClusterNames === 'object' && !Array.isArray(parsed.favoriteClusterNames)
        ? Object.fromEntries(Object.entries(parsed.favoriteClusterNames).filter(([id, label]) => favoriteClusterIds.includes(id) && typeof label === 'string' && label.trim()).map(([id, label]) => [id, String(label).trim().slice(0, 80)]))
        : {};
      const workspace: PersistedWorkspace = {
        version: 7,
        sourceConfigured: parsed.sourceConfigured,
        kubeconfigPath: parsed.kubeconfigPath,
        kubeconfigPaths: kubeconfigPaths.length ? kubeconfigPaths : [''],
        clusters: cachedClusters,
        sidebarWidth: typeof parsed.sidebarWidth === 'number' ? parsed.sidebarWidth : undefined,
        sidebarHidden: typeof parsed.sidebarHidden === 'boolean' ? parsed.sidebarHidden : undefined,
        clusterNamespaces,
        favoriteClusterIds,
        favoriteClusterNames,
        theme: parsed.theme === 'dark' ? 'dark' : 'light',
      };
      window.localStorage.setItem(workspaceStorageKey, JSON.stringify(workspace));
      return workspace;
    } catch {
      return null;
    }
  }

  function loadThemePreference(): ThemeMode {
    try {
      return window.localStorage.getItem(themeStorageKey) === 'dark' ? 'dark' : 'light';
    } catch {
      return 'light';
    }
  }

  function sourceKey(path: string) {
    return path.trim() || '__default_kubeconfig__';
  }

  function rememberKubeconfigSource(path: string) {
    const normalizedPath = path.trim();
    if (!kubeconfigSources.some((source) => sourceKey(source) === sourceKey(normalizedPath))) {
      kubeconfigSources = [...kubeconfigSources, normalizedPath];
    }
  }

  function applyKubeconfigSummary(summary: KubeconfigSummary, source = kubeconfigPath, replaceSource = false) {
    const sourceId = sourceKey(source);
    const incoming = summary.contexts.map((context) => ({
      id: `${context.sourcePath || source || 'default'}\u0000${context.name}`,
      name: context.name,
      provider: context.cluster,
      status: 'Not connected',
      tone: 'gray',
      authMethod: context.authMethod,
      namespace: context.namespace,
      kubeconfigPath: context.sourcePath || source || undefined,
      sourceId,
    }));
    const existingClusters = new Map(clusters.map((cluster) => [cluster.id, cluster]));
    const incomingIds = new Set(incoming.map((cluster) => cluster.id));
    const mergedIncoming = incoming.map((cluster) => {
      const existing = existingClusters.get(cluster.id);
      return existing ? { ...cluster, status: existing.status, tone: existing.tone } : cluster;
    });
    const retainedClusters = clusters.filter((cluster) => {
      if (incomingIds.has(cluster.id)) return false;
      if (!replaceSource) return true;
      return cluster.sourceId !== sourceId;
    });
    clusters = [...retainedClusters, ...mergedIncoming];
    connectedKubeconfig = clusters.length > 0;
    if (!clusters.some((cluster) => cluster.id === activeClusterId)) {
      resourceRequestGeneration += 1;
      workloadRequestGeneration += 1;
      overviewRequestGeneration += 1;
      eventsRequestGeneration += 1;
      loadingOverview = false;
      loadingEvents = false;
      loadingObjects = false;
      loadingWorkloads = false;
      stopLiveObjectRefresh();
      clearLiveDataFreshness();
      clearResourceObjectSelection();
      resourceObjects = [];
      workloadObjects = [];
      relatedPods = null;
      relatedObject = null;
      selectedResource = null;
      closeLogs();
      closeEditor();
      closeYamlEditor();
      activeClusterId = '';
      activeKubeconfigPath = undefined;
      activeCluster = clusters.length ? 'Select a cluster' : 'No cluster connected';
      clearResourceObjectSelection();
      stopOverviewRefresh();
    }
  }

  function resourceObjectCacheKey(clusterId: string, resource: ResourceDescriptor, resourceNamespace: string) {
    return [clusterId, resource.group, resource.version, resource.plural, resourceNamespace || 'all namespaces'].join('\u0000');
  }

  function clearLiveDataFreshness(clusterId?: string, resource?: ResourceDescriptor, resourceNamespace = namespace) {
    if (!clusterId) {
      liveDataUpdatedAt.clear();
      return;
    }
    if (resource) {
      liveDataUpdatedAt.delete(resourceObjectCacheKey(clusterId, resource, resourceNamespace));
      return;
    }
    for (const key of liveDataUpdatedAt.keys()) {
      if (key.startsWith(`${clusterId}\u0000`)) liveDataUpdatedAt.delete(key);
    }
  }

  function clearResourceObjectCacheEntry(clusterId: string, resource: ResourceDescriptor, resourceNamespace: string) {
    const key = resourceObjectCacheKey(clusterId, resource, resourceNamespace);
    resourceObjectCache.delete(key);
    clearLiveDataFreshness(clusterId, resource, resourceNamespace);
  }

  function resourceObjectSelectionKey(object: ResourceObject) {
    return `${object.namespace || ''}\u0000${object.name}\u0000${object.uid || ''}`;
  }

  function clearResourceObjectSelection() {
    selectedResourceObjectKeys = [];
    selectedWorkloadObjectKeys = [];
  }

  function reconcileResourceObjectSelection(objects: ResourceObject[]) {
    const available = new Set(objects.map(resourceObjectSelectionKey));
    selectedResourceObjectKeys = selectedResourceObjectKeys.filter((key) => available.has(key));
  }

  function toggleResourceObjectSelection(object: ResourceObject) {
    const key = resourceObjectSelectionKey(object);
    selectedResourceObjectKeys = selectedResourceObjectKeys.includes(key)
      ? selectedResourceObjectKeys.filter((candidate) => candidate !== key)
      : [...selectedResourceObjectKeys, key];
  }

  // Templates pass the key list explicitly so Svelte re-renders rows when it changes.
  const LIST_RENDER_BATCH = 200;

  function resetRenderLimit(..._dependencies: unknown[]) {
    return LIST_RENDER_BATCH;
  }

  function revealOnView(node: HTMLElement, onReveal: () => void) {
    let reveal = onReveal;
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) reveal();
    }, { rootMargin: '800px 0px' });
    observer.observe(node);
    return {
      update(next: () => void) {
        reveal = next;
        // Re-observe so a sentinel that is still on screen reports again after each batch.
        observer.unobserve(node);
        observer.observe(node);
      },
      destroy: () => observer.disconnect(),
    };
  }

  function isResourceObjectSelected(object: ResourceObject, keys: ReadonlySet<string> = selectedResourceKeySet) {
    return keys.has(resourceObjectSelectionKey(object));
  }

  function toggleAllResourceObjects() {
    selectedResourceObjectKeys = allResourceObjectsSelected
      ? []
      : visibleResourceObjects.map(resourceObjectSelectionKey);
  }

  function clearWorkloadObjectSelection() {
    selectedWorkloadObjectKeys = [];
  }

  function reconcileWorkloadObjectSelection(objects: ResourceObject[]) {
    const available = new Set(objects.map(resourceObjectSelectionKey));
    selectedWorkloadObjectKeys = selectedWorkloadObjectKeys.filter((key) => available.has(key));
  }

  function toggleWorkloadObjectSelection(object: ResourceObject) {
    const key = resourceObjectSelectionKey(object);
    selectedWorkloadObjectKeys = selectedWorkloadObjectKeys.includes(key)
      ? selectedWorkloadObjectKeys.filter((candidate) => candidate !== key)
      : [...selectedWorkloadObjectKeys, key];
  }

  function isWorkloadObjectSelected(object: ResourceObject, keys: ReadonlySet<string> = selectedWorkloadKeySet) {
    return keys.has(resourceObjectSelectionKey(object));
  }

  function toggleAllWorkloadObjects() {
    selectedWorkloadObjectKeys = allWorkloadObjectsSelected
      ? []
      : visibleWorkloadObjects.map(resourceObjectSelectionKey);
  }

  function activeLiveDataKey() {
    if (!activeClusterId) return '';
    if (activeView === 'Workloads' && workloadResource) {
      return resourceObjectCacheKey(activeClusterId, workloadResource, namespace);
    }
    if (activeView === 'Resources' && selectedResource) {
      return resourceObjectCacheKey(activeClusterId, selectedResource, namespace);
    }
    return '';
  }

  function currentLiveRefreshContext(): LiveRefreshContext | null {
    const dataKey = activeLiveDataKey() || `${activeView}:${activeClusterId}:${namespace}`;
    if (!activeClusterId || !['Overview', 'Events', 'Workloads', 'Resources', 'Logs'].includes(activeView)) return null;
    return { clusterId: activeClusterId, view: activeView, dataKey };
  }

  function liveRefreshContext(clusterId: string, view: 'Resources' | 'Workloads', resource: ResourceDescriptor, resourceNamespace: string): LiveRefreshContext {
    return { clusterId, view, dataKey: resourceObjectCacheKey(clusterId, resource, resourceNamespace) };
  }

  function liveRefreshContextMatchesCurrent(context: LiveRefreshContext) {
    const current = currentLiveRefreshContext();
    return Boolean(current
      && current.clusterId === context.clusterId
      && current.view === context.view
      && current.dataKey === context.dataKey);
  }

  function liveWatchMatchesContext(context: LiveRefreshContext) {
    return resourceWatchStatus === 'connected'
      && resourceWatchClusterId === context.clusterId
      && resourceWatchView === context.view
      && resourceWatchDataKey === context.dataKey;
  }

  function markResumeRecoveryPending() {
    const context = currentLiveRefreshContext();
    if (!context) return;
    resumeRecoveryPending = true;
    resumeRecoveryContext = context;
  }

  function markResourceWatchRefreshPending() {
    resourceWatchRefreshPending = true;
    if (!resumeRecoveryContext) resumeRecoveryContext = currentLiveRefreshContext();
  }

  function pendingResumeContextMatchesCurrentView() {
    const context = resumeRecoveryContext;
    const current = currentLiveRefreshContext();
    return Boolean(context && current
      && context.clusterId === current.clusterId
      && context.view === current.view
      && context.dataKey === current.dataKey);
  }

  function cancelPendingLiveRefresh() {
    resumeRecoveryPending = false;
    resourceWatchRefreshPending = false;
    resumeRecoveryContext = null;
    if (resumeRecoveryTimer) window.clearTimeout(resumeRecoveryTimer);
    resumeRecoveryTimer = undefined;
  }

  function markLiveDataAvailable(resource: ResourceDescriptor, clusterId: string, resourceNamespace: string, view: 'Resources' | 'Workloads') {
    if (!clusterId) return;
    const context = liveRefreshContext(clusterId, view, resource, resourceNamespace);
    liveDataUpdatedAt.set(context.dataKey, Date.now());
    if (clusterId === activeClusterId) lastConnectionVerifiedAt = Date.now();
    if (liveRefreshContextMatchesCurrent(context)) {
      liveDataStatus = liveWatchMatchesContext(context) ? 'live' : 'loaded';
      liveDataStatusMessage = liveWatchMatchesContext(context) ? '' : 'Current API snapshot loaded; live watch is not connected.';
    }
  }

  function markLiveDataUnavailable(message = 'Live data is unavailable', context?: LiveRefreshContext) {
    if (context && !liveRefreshContextMatchesCurrent(context)) return;
    if (liveDataUpdatedAt.has(activeLiveDataKey())) {
      liveDataStatus = 'loaded';
      liveDataStatusMessage = `Current API snapshot loaded; ${message.toLowerCase()}.`;
      return;
    }
    liveDataStatus = 'unavailable';
    liveDataStatusMessage = message;
  }

  function markLiveDataStale(message = 'Live data is stale') {
    liveDataStatus = 'stale';
    liveDataStatusMessage = message;
  }

  function markLiveDataPaused(message = 'Refresh paused while an active workflow is open') {
    liveDataStatus = 'paused';
    liveDataStatusMessage = message;
  }

  function activeLiveDataNeedsRecovery() {
    const key = activeLiveDataKey();
    if (!key) return false;
    const currentContext = currentLiveRefreshContext();
    if (currentContext && liveWatchMatchesContext(currentContext)) return false;
    const lastUpdatedAt = liveDataUpdatedAt.get(key) || 0;
    const stale = !lastUpdatedAt || Date.now() - lastUpdatedAt >= liveDataStaleAfterMs;
    const unavailable = Boolean(catalogError) || resourceWatchStatus === 'error' || resourceWatchStatus === 'reconnecting'
      || resourceWatchStatus === 'idle' || !lastUpdatedAt;
    return stale || unavailable;
  }

  function hasProtectedWorkflow() {
    const modalOpen = kubeconfigOpen || commandOpen || Boolean(deletionTarget) || Boolean(argoDialog) || runningArgoAction || Boolean(favoriteContextMenu) || Boolean(favoriteRenameId);
    const connectionWorkflow = loadingCatalog || deletingResource;
    const resourceWorkflow = Boolean(editorResource || yamlResource || loadingEditor || savingEditor || loadingYaml || savingYaml || loadingRelatedPods || relatedObject);
    const workloadWorkflow = activeView === 'Workloads' && (
      workloadDetailMode === 'terminal'
      || workloadDetailMode === 'logs'
      || Boolean(terminalTarget || logTarget || openingLogsTarget)
      || loadingTerminalPods
      || loadingTerminalRuntime
      || runningTerminalCommand
      || loadingLogs
      || downloadingLogs
    );
    return modalOpen || connectionWorkflow || resourceWorkflow || workloadWorkflow;
  }

  // Svelte re-runs this when any listed value changes; the list mirrors hasProtectedWorkflow().
  function protectedWorkflowFor(_dependencies: unknown[]) {
    return hasProtectedWorkflow();
  }

  let visibleWorkspaceActivity = '';
  let awaitingSignIn = false;
  let signInHintTimer: ReturnType<typeof setTimeout> | undefined;

  function clearSignInHint() {
    if (signInHintTimer) clearTimeout(signInHintTimer);
    signInHintTimer = undefined;
    awaitingSignIn = false;
  }
  let workspaceActivityTimer: ReturnType<typeof setTimeout> | undefined;
  let lastRecoveryQueuedAt = 0;
  function scheduleWorkspaceActivity(activity: string, queued: boolean) {
    if (queued) lastRecoveryQueuedAt = Date.now();
    if (workspaceActivityTimer) clearTimeout(workspaceActivityTimer);
    workspaceActivityTimer = undefined;
    if (!activity) {
      visibleWorkspaceActivity = '';
      clearSignInHint();
      return;
    }
    // An expired SSO token opens a browser sign-in; say so if a read waits on it.
    if (!signInHintTimer && !awaitingSignIn && usesInteractiveAuth(activeClusterAuthMethod())) {
      signInHintTimer = setTimeout(() => {
        signInHintTimer = undefined;
        awaitingSignIn = true;
      }, 10_000);
    }
    // Continue straight from "Checking your connection…" so the pill never blinks out.
    if (visibleWorkspaceActivity || queued || Date.now() - lastRecoveryQueuedAt < 1500) {
      visibleWorkspaceActivity = activity;
      return;
    }
    workspaceActivityTimer = setTimeout(() => (visibleWorkspaceActivity = activity), 350);
  }

  function hasPreservedLiveState() {
    return Boolean(
      editorResource
      || yamlResource
      || loadingEditor
      || savingEditor
      || loadingYaml
      || savingYaml
      || relatedObject
      || loadingRelatedPods
      || terminalTarget
      || loadingTerminalPods
      || loadingTerminalRuntime
      || runningTerminalCommand
      || logTarget
      || openingLogsTarget
      || loadingLogs
      || downloadingLogs
      || workloadDetailMode === 'terminal'
      || workloadDetailMode === 'logs'
    );
  }

  function schedulePendingResumeRecovery() {
    if ((!resumeRecoveryPending && !resourceWatchRefreshPending) || resumeRecoveryTimer) return;
    resumeRecoveryTimer = window.setTimeout(() => {
      resumeRecoveryTimer = undefined;
      if ((!resumeRecoveryPending && !resourceWatchRefreshPending) || hasProtectedWorkflow()) return;
      if (!pendingResumeContextMatchesCurrentView()) {
        resumeRecoveryPending = false;
        resourceWatchRefreshPending = false;
        resumeRecoveryContext = null;
        return;
      }
      if (resumeRecoveryPending) {
        resumeRecoveryPending = false;
        resumeRecoveryContext = null;
        resourceWatchRefreshPending = false;
        void refreshCurrentView();
      } else {
        resourceWatchRefreshPending = false;
        resumeRecoveryContext = null;
        void refreshVisibleObjectList();
      }
    }, 250);
  }

  function rememberActiveClusterSession() {
    if (!activeClusterId) return;
    persistedClusterNamespaces = { ...persistedClusterNamespaces, [activeClusterId]: namespace };
    clusterSessionCache.set(activeClusterId, {
      namespace,
      selectedCategory,
      resourceSearch,
      workloadResource,
      workloadObjects,
      workloadSearch,
      clusterOverview,
    });
  }

  function restoreClusterSession(cluster: Cluster) {
    const session = clusterSessionCache.get(cluster.id);
    namespace = session?.namespace || persistedClusterNamespaces[cluster.id] || cluster.namespace || 'all namespaces';
    selectedCategory = session?.selectedCategory === 'Workloads' ? 'All resources' : session?.selectedCategory || 'All resources';
    sidebarResourceCategory = selectedCategory;
    resourceSearch = session?.resourceSearch || '';
    workloadResource = session?.workloadResource || null;
    workloadObjects = session?.workloadObjects || [];
    workloadSearch = session?.workloadSearch || '';
    clusterOverview = session?.clusterOverview || null;
    if (session?.workloadResource && session.workloadObjects.length) {
      liveDataUpdatedAt.set(resourceObjectCacheKey(cluster.id, session.workloadResource, namespace), Date.now());
    }
    reconcileWorkloadObjectSelection(workloadObjects);
  }

  function clearClusterObjectCache(clusterId: string) {
    for (const cacheKey of resourceObjectCache.keys()) {
      if (cacheKey.startsWith(`${clusterId}\u0000`)) resourceObjectCache.delete(cacheKey);
    }
    clearLiveDataFreshness(clusterId);
  }

  async function restoreVisualQaScenario() {
    if (!import.meta.env.DEV) return false;
    const scenario = new URLSearchParams(window.location.search).get('visual-qa');
    if (!scenario || (!visualQaRecoveryEnabled && !['clusters', 'overview', 'workloads', 'workloads-first-open', 'workload-details', 'pod-details', 'workload-logs', 'workload-yaml', 'resources', 'custom-apis', 'resources-directory', 'custom-directory', 'overview-large', 'events', 'workloads-large', 'argocd', 'gateway', 'httproute', 'admission-policy', 'workload-terminal', 'update-available', 'services', 'overview-live', 'helm', 'ocm', 'topology', 'configuration', 'configuration-many', 'secret', 'permissions-readonly'].includes(scenario))) return false;
    const fixtures = await import('./dev/visual-qa-fixtures');
    const qaCluster = fixtures.visualQaCluster as Cluster;
    const directoryScenario = scenario === 'resources-directory' || scenario === 'custom-directory';
    const qaResources = (directoryScenario ? [...fixtures.visualQaResources, ...fixtures.visualQaLargeCatalog] : fixtures.visualQaResources) as ResourceDescriptor[];
    clusters = fixtures.visualQaFavoriteClusters as Cluster[];
    favoriteClusterIds = clusters.map((cluster) => cluster.id);
    favoriteClusterNames = { [qaCluster.id]: 'Production West' };
    connectedKubeconfig = true;
    sourceConfigured = true;
    kubeconfigPath = qaCluster.kubeconfigPath || '';
    activeKubeconfigPath = qaCluster.kubeconfigPath;
    activeClusterId = qaCluster.id;
    activeCluster = qaCluster.name;
    namespace = 'platform';
    const extendedScenario = ['argocd', 'gateway', 'httproute', 'admission-policy'].includes(scenario);
    const scenarioResources = extendedScenario ? [...qaResources, ...fixtures.visualQaExtraResources as ResourceDescriptor[]] : qaResources;
    catalog = { context: qaCluster.name, namespaces: ['platform', 'payments'], resources: scenarioResources };
    catalogCache.set(qaCluster.id, catalog);
    seedVisualQaPermissions(scenarioResources, scenario === 'permissions-readonly');
    catalogError = '';
    loadingCatalog = false;
    if (scenario === 'topology') {
      activeView = 'Topology';
      namespace = 'all namespaces';
      void loadTopology(true);
    } else if (scenario === 'clusters') {
      activeView = 'Clusters';
    } else if (scenario === 'ocm') {
      catalog = { ...catalog, resources: [...catalog.resources, ...fixtures.visualQaOcmResources as ResourceDescriptor[]] };
      seedVisualQaPermissions(catalog.resources, false);
      activeView = 'OCM';
      ocmClusterManifests = fixtures.visualQaOcm.clusters;
      ocmRaw = { sets: fixtures.visualQaOcm.sets, placements: fixtures.visualQaOcm.placements, decisions: fixtures.visualQaOcm.decisions, works: fixtures.visualQaOcm.works, policies: fixtures.visualQaOcm.policies, addons: fixtures.visualQaOcm.addons };
      ocmClusterId = qaCluster.id;
      selectedOcmCluster = 'prod-ap-south';
    } else if (scenario === 'helm') {
      activeView = 'Helm';
      namespace = 'all namespaces';
      void loadHelmReleases(true).then(() => {
        const failed = helmReleases.find((release) => release.status === 'failed');
        if (failed) void loadHelmDetail(failed);
      });
    } else if (scenario === 'update-available') {
      activeView = 'Settings';
      updateState = 'available';
      pendingUpdate = { version: '0.5.3', body: fixtures.visualQaReleaseNotes, downloadAndInstall: async () => undefined };
      if (new URLSearchParams(window.location.search).has('dialog')) updateDialogOpen = true;
    } else if (scenario === 'events') {
      activeView = 'Events';
      namespace = 'all namespaces';
      clusterEvents = fixtures.visualQaClusterEvents as ClusterEvent[];
      eventsClusterId = qaCluster.id;
      eventsObservedAt = new Date().toISOString();
    } else if (scenario === 'overview' || scenario === 'overview-large' || scenario === 'overview-live') {
      activeView = 'Overview';
      clusterOverview = (scenario === 'overview-large' ? fixtures.visualQaLargeOverview : fixtures.visualQaOverview) as ClusterOverview;
      selectedNodeName = clusterOverview.nodes[0]?.name || '';
      if (scenario === 'overview-live') {
        // Simulates the live feed: a new metrics-server sample every 3 seconds.
        liveFeedStatus = 'live';
        const base = clusterOverview;
        let step = 0;
        const publishSample = () => {
          step += 1;
          const wave = (offset: number) => Math.round((40 + 30 * Math.sin(step / 2 + offset)) * 10) / 10;
          clusterOverview = {
            ...base,
            metricsSampledAt: new Date().toISOString(),
            metricsWindowSeconds: 15,
            metricsIntervalSeconds: 3,
            totals: { ...base.totals, cpuUsagePercent: wave(0), memoryUsagePercent: wave(1.4) },
            nodes: base.nodes.map((node, index) => ({ ...node, cpuUsagePercent: wave(index), memoryUsagePercent: wave(index + 2) })),
          };
        };
        publishSample();
        window.setInterval(publishSample, 3_000);
      }
    } else if (scenario === 'workloads' || scenario === 'workload-terminal' || scenario === 'workloads-large' || scenario === 'workloads-first-open' || scenario === 'workload-details' || scenario === 'pod-details' || scenario === 'workload-logs' || scenario === 'workload-yaml' || scenario === 'browse' || scenario === 'recovery-workloads' || scenario === 'recovery-timeout') {
      const showWorkloadDetail = scenario === 'browse' || scenario === 'workload-terminal' || scenario === 'workload-details' || scenario === 'pod-details' || scenario === 'workload-logs' || scenario === 'workload-yaml';
      const showPodDetail = scenario === 'pod-details';
      activeView = 'Workloads';
      workloadResource = qaResources.find((resource) => resource.kind === (showWorkloadDetail && !showPodDetail ? 'Deployment' : 'Pod')) || null;
      const deploymentResource = qaResources.find((resource) => resource.kind === 'Deployment');
      if (deploymentResource) rememberTableColumns(resourceObjectCacheKey(qaCluster.id, deploymentResource, namespace), fixtures.visualQaDeploymentColumns);
      workloadObjects = scenario === 'workloads-first-open'
        ? []
        : showWorkloadDetail && !showPodDetail
          ? fixtures.visualQaDeployments as ResourceObject[]
          : scenario === 'workloads-large'
            ? fixtures.visualQaLargePods as ResourceObject[]
            : fixtures.visualQaPods as ResourceObject[];
      loadingWorkloads = scenario === 'workloads-first-open';
      if (workloadResource) {
        const key = resourceObjectCacheKey(qaCluster.id, workloadResource, namespace);
        if (scenario === 'workloads-first-open') {
          liveDataStatus = 'loading';
          liveDataStatusMessage = 'Loading the current Kubernetes API snapshot';
          window.setTimeout(() => {
            if (activeView !== 'Workloads' || activeClusterId !== qaCluster.id || !workloadResource) return;
            workloadObjects = fixtures.visualQaPods as ResourceObject[];
            loadingWorkloads = false;
            resourceObjectCache.set(key, workloadObjects);
            markLiveDataAvailable(workloadResource, qaCluster.id, namespace, 'Workloads');
          }, 1_200);
          window.setTimeout(() => {
            if (activeView !== 'Workloads' || activeClusterId !== qaCluster.id || !workloadResource) return;
            resourceWatchStatus = 'connected';
            resourceWatchClusterId = qaCluster.id;
            resourceWatchView = 'Workloads';
            resourceWatchDataKey = key;
            markLiveDataAvailable(workloadResource, qaCluster.id, namespace, 'Workloads');
          }, 2_200);
        } else {
          resourceObjectCache.set(key, workloadObjects);
          liveDataUpdatedAt.set(key, Date.now());
          resourceWatchStatus = 'connected';
          resourceWatchClusterId = qaCluster.id;
          resourceWatchView = 'Workloads';
          resourceWatchDataKey = key;
          liveDataStatus = 'live';
          selectedWorkloadObjectKeys = [resourceObjectSelectionKey(workloadObjects[1])];
          if (showWorkloadDetail) {
            editorResource = workloadResource;
            editorObject = workloadObjects[0];
            editorManifest = (showPodDetail ? fixtures.visualQaPodManifest : fixtures.visualQaWorkloadManifest) as Record<string, unknown>;
            loadingEditor = false;
            if (showPodDetail) {
              clusterEvents = fixtures.visualQaPodEvents as ClusterEvent[];
              eventsClusterId = qaCluster.id;
              eventsObservedAt = new Date().toISOString();
            }
            if (scenario === 'workload-logs') {
              workloadDetailMode = 'logs';
              logPods = fixtures.visualQaPods as ResourceObject[];
              logTarget = { pod: logPods[0].name, namespace: logPods[0].namespace || namespace };
              logScopeLabel = `Deployment · ${editorObject.name}`;
              logLines = fixtures.visualQaLogLines as string[];
              logContainers = ['api', 'telemetry-sidecar'];
              selectedLogContainer = 'api';
              logPorts = [{ container: 'api', name: 'http', port: 8080, protocol: 'TCP' }];
            } else if (scenario === 'workload-terminal') {
              workloadDetailMode = 'terminal';
              terminalPods = (fixtures.visualQaPods as ResourceObject[]).slice(0, 2);
              terminalTarget = { pod: terminalPods[0].name, namespace: terminalPods[0].namespace || namespace };
              terminalContainers = ['api', 'telemetry-sidecar'];
              selectedTerminalContainer = 'api';
              terminalShellChecked = true;
              terminalShell = null;
              terminalAccess = 'direct';
              terminalCommand = '/app/api --version';
              terminalOutput = 'exec /app/api --version\napi 3.14.2 (distroless, go1.23)';
            } else if (scenario === 'workload-yaml') {
              yamlResource = workloadResource;
              yamlObject = editorObject;
              yamlText = fixtures.visualQaWorkloadYaml as string;
              yamlOriginal = yamlText;
              yamlMode = 'view';
            }
          }
        }
      }
    } else if (scenario === 'argocd') {
      activeView = 'Argo CD';
      argoApps = fixtures.visualQaArgoApps.map((app) => argoApplication(app));
      argoSets = fixtures.visualQaArgoSets.map((set) => argoApplicationSet(set, argoApps));
      argoProjects = fixtures.visualQaArgoProjects.map((project) => argoProject(project, argoApps));
      argoClusterId = qaCluster.id;
      selectedArgoKey = 'argocd/billing-api';
    } else if (extendedScenario) {
      const kind = scenario === 'gateway' ? 'Gateway' : scenario === 'httproute' ? 'HTTPRoute' : 'ValidatingAdmissionPolicy';
      const manifest = (scenario === 'gateway' ? fixtures.visualQaGateway : scenario === 'httproute' ? fixtures.visualQaHttpRoute : fixtures.visualQaAdmissionPolicy) as Record<string, unknown>;
      const metadata = manifest.metadata as { name: string; namespace?: string };
      activeView = 'Resources';
      selectedResource = catalog.resources.find((resource) => resource.kind === kind) || null;
      selectedCategory = selectedResource?.category || 'Network';
      sidebarResourceCategory = selectedCategory;
      resourceObjects = [{ name: metadata.name, namespace: metadata.namespace, createdAt: new Date(Date.now() - 86_400_000).toISOString() }];
      loadingObjects = false;
      liveDataStatus = 'live';
      if (scenario === 'gateway') {
        routeContextKey = `${qaCluster.id}|Gateway|${metadata.namespace}|${metadata.name}`;
        routeContextRoutes = fixtures.visualQaGatewayRoutes;
      }
      editorResource = selectedResource;
      editorObject = resourceObjects[0];
      editorManifest = manifest;
      loadingEditor = false;
    } else {
      activeView = 'Resources';
      const selectedKind = scenario === 'secret' ? 'Secret' : scenario === 'custom-apis' ? 'TenantPolicy' : scenario === 'services' ? 'Service' : 'ConfigMap';
      selectedResource = directoryScenario ? null : qaResources.find((resource) => resource.kind === selectedKind) || null;
      selectedCategory = scenario === 'custom-apis' || scenario === 'custom-directory' ? 'Custom Resources' : 'Configuration';
      sidebarResourceCategory = selectedCategory;
      resourceObjects = (scenario === 'custom-apis' ? fixtures.visualQaCustomObjects : scenario === 'services' ? fixtures.visualQaServices : fixtures.visualQaConfigMaps) as ResourceObject[];
      if (scenario === 'services' && selectedResource) rememberTableColumns(resourceObjectCacheKey(qaCluster.id, selectedResource, namespace), fixtures.visualQaServiceColumns);
      loadingObjects = false;
      if (selectedResource) {
        const key = resourceObjectCacheKey(qaCluster.id, selectedResource, namespace);
        resourceObjectCache.set(key, resourceObjects);
        liveDataUpdatedAt.set(key, Date.now());
        resourceWatchStatus = 'connected';
        resourceWatchClusterId = qaCluster.id;
        resourceWatchView = 'Resources';
        resourceWatchDataKey = key;
        liveDataStatus = 'live';
        selectedResourceObjectKeys = [resourceObjectSelectionKey(resourceObjects[1])];
        if (scenario === 'configuration' || scenario === 'configuration-many' || scenario === 'secret' || scenario === 'permissions-readonly' || scenario === 'recovery-editing') {
          const values = scenario === 'secret' ? fixtures.visualQaSecretValues : scenario === 'configuration-many' ? fixtures.visualQaLargeConfigValues : fixtures.visualQaConfigValues;
          editorResource = selectedResource;
          editorObject = resourceObjects[0];
          editorManifest = { apiVersion: selectedResource.apiVersion, kind: selectedResource.kind, metadata: { name: editorObject.name, namespace: editorObject.namespace }, data: values };
          editorEntries = Object.entries(values).map(([keyName, value]) => ({ key: keyName, value: String(value) }));
          expandedEditorEntryIndex = editorEntries.length > 8 ? -1 : 0;
          editorEntrySearch = '';
          revealSecret = false;
          loadingEditor = false;
        }
      }
    }
    restoringWorkspace = false;
    return true;
  }

  async function restoreWorkspace() {
    if (await restoreVisualQaScenario()) return;
    if (!('__TAURI_INTERNALS__' in window)) {
      restoringWorkspace = false;
      return;
    }
    const workspace = loadWorkspacePreference();
    if (!workspace) {
      restoringWorkspace = false;
      return;
    }
    applyTheme(workspace.theme || 'light');
    kubeconfigPath = workspace.kubeconfigPath;
    kubeconfigSources = workspace.kubeconfigPaths;
    sourceConfigured = workspace.sourceConfigured;
    sidebarWidth = Math.min(460, Math.max(200, workspace.sidebarWidth && workspace.sidebarWidth !== 280 ? workspace.sidebarWidth : sidebarWidth));
    sidebarHidden = workspace.sidebarHidden || false;
    persistedClusterNamespaces = workspace.clusterNamespaces || {};
    favoriteClusterIds = workspace.favoriteClusterIds || [];
    favoriteClusterNames = workspace.favoriteClusterNames || {};
    // Startup deliberately restores only the saved local snapshot. It never
    // rescans files or folders, so removed contexts stay removed and opening
    // Kuberniva remains immediate. Source reads happen only through Add or Sync.
    clusters = workspace.clusters;
    connectedKubeconfig = clusters.length > 0;
    activeCluster = clusters.length ? 'Select a cluster' : 'No cluster connected';
    activeView = clusters.length ? 'Clusters' : 'Overview';
    restoringWorkspace = false;
    if (clusters.length) {
      notify(`${clusters.length} cached context${clusters.length === 1 ? '' : 's'} restored locally. Sync sources only when you choose to.`);
    }
  }

  function usagePercentLabel(percent?: number | null) {
    if (percent == null) return 'No live metric';
    if (percent > 0 && percent < 1) return '<1% used';
    return `${Math.round(percent)}% used`;
  }

  function formatObservedTime(value?: string) {
    if (!value) return 'Time unavailable';
    const date = new Date(value);
    return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
  }

  function eventTone(eventType: string) {
    return eventType.toLowerCase() === 'warning' ? 'warning' : 'normal';
  }

  function remainingPercentLabel(percent?: number | null) {
    if (percent == null) return '';
    const remaining = Math.max(0, 100 - percent);
    return `${Math.round(remaining)}% left`;
  }

  function stopOverviewRefresh() {
    if (overviewRefreshTimer) window.clearInterval(overviewRefreshTimer);
    overviewRefreshTimer = undefined;
  }

  function liveFeedKindForView(view: View): LiveFeedKind | '' {
    if (view === 'Overview') return 'overview';
    if (view === 'Events') return 'events';
    if (view === 'Argo CD' && argoApplicationResource) return 'manifests';
    if (view === 'OCM' && ocmClusterResource) return 'manifests';
    return '';
  }

  function stopLiveFeed() {
    const id = liveFeedId;
    liveFeedId = '';
    liveFeedKind = '';
    liveFeedClusterId = '';
    liveFeedSequence = 0;
    liveFeedStatus = 'idle';
    keyedFeed = new KeyedFeedStore<unknown>();
    if (id && '__TAURI_INTERNALS__' in window) {
      void import('@tauri-apps/api/core').then(({ invoke }) => invoke('stop_resource_watch', { watchId: id })).catch(() => undefined);
    }
  }

  /** Starts (or keeps) the live feed that matches the current view. */
  async function syncLiveFeed() {
    const kind = activeClusterId ? liveFeedKindForView(activeView) : '';
    if (kind && kind === liveFeedKind && liveFeedId && liveFeedClusterId === activeClusterId) return;
    stopLiveFeed();
    if (!kind || !('__TAURI_INTERNALS__' in window)) return;
    const id = `feed-${crypto.randomUUID()}`;
    liveFeedId = id;
    liveFeedKind = kind;
    liveFeedClusterId = activeClusterId;
    liveFeedStatus = 'connecting';
    const resource = kind === 'manifests' ? (activeView === 'OCM' ? ocmClusterResource : argoApplicationResource) : null;
    const scope = activeView === 'Argo CD' && argoScopeNote ? argoScope : 'all namespaces';
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('start_live_feed', {
        feedId: id,
        request: {
          kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
          context: activeCluster,
          kind,
          resource: resource ? manifestListRequest(resource, scope).request : null,
        },
      });
    } catch {
      if (liveFeedId === id) {
        liveFeedStatus = 'unavailable';
        fallBackFromLiveFeed(kind);
      }
    }
  }

  /** Without a feed, views keep their previous periodic refresh. */
  function fallBackFromLiveFeed(kind: LiveFeedKind) {
    if (kind === 'overview' && activeView === 'Overview') {
      void loadClusterOverview(true, Boolean(clusterOverview));
      startOverviewRefresh();
    } else if (kind === 'events' && activeView === 'Events') {
      void loadClusterEvents(true, clusterEvents.length > 0);
    }
  }

  function publishKeyedFeed() {
    if (liveFeedKind === 'events') {
      clusterEvents = newestEvents(keyedFeed.values() as ClusterEvent[]);
      eventsClusterId = activeClusterId;
      eventsObservedAt = new Date().toISOString();
      eventsError = '';
      loadingEvents = false;
    } else if (liveFeedKind === 'manifests' && activeView === 'OCM') {
      ocmClusterManifests = keyedFeed.values() as Record<string, unknown>[];
      ocmClusterId = activeClusterId;
      loadingOcm = false;
    } else if (liveFeedKind === 'manifests') {
      argoApps = (keyedFeed.values() as Record<string, unknown>[]).map(argoApplication)
        .sort((left, right) => left.namespace.localeCompare(right.namespace) || left.name.localeCompare(right.name));
      argoClusterId = activeClusterId;
      argoError = '';
      loadingArgo = false;
    }
    lastConnectionVerifiedAt = Date.now();
  }

  function handleLiveFeedSignal(signal: LiveFeedSignal) {
    if (signal.feedId !== liveFeedId || signal.sequence <= liveFeedSequence) return;
    if (signal.sequence !== liveFeedSequence + 1) {
      // A lost batch is repaired with a fresh feed and snapshot, never a partial view.
      stopLiveFeed();
      void syncLiveFeed();
      return;
    }
    liveFeedSequence = signal.sequence;
    if (signal.action === 'overview' && signal.overview) {
      clusterOverview = signal.overview;
      overviewError = '';
      loadingOverview = false;
      lastConnectionVerifiedAt = Date.now();
      if (!signal.overview.nodes.some((node) => node.name === selectedNodeName)) selectedNodeName = signal.overview.nodes[0]?.name || '';
    } else if (signal.action === 'reset') {
      keyedFeed.reset(signal.items || []);
      publishKeyedFeed();
    } else if (signal.action === 'delta') {
      if (keyedFeed.apply(signal.changes || [])) publishKeyedFeed();
    } else if (signal.action === 'connected') {
      liveFeedStatus = 'live';
    } else if (signal.action === 'reconnecting') {
      liveFeedStatus = 'reconnecting';
    } else if (signal.action === 'forbidden') {
      const kind = liveFeedKind;
      liveFeedStatus = 'unavailable';
      if (kind) fallBackFromLiveFeed(kind);
    }
  }

  async function setupLiveFeedListener() {
    if (!('__TAURI_INTERNALS__' in window)) return;
    try {
      const { listen } = await import('@tauri-apps/api/event');
      liveFeedUnlisten = await listen<LiveFeedSignal>('kuberniva://live-feed', ({ payload }) => handleLiveFeedSignal(payload));
    } catch {
      liveFeedUnlisten = undefined;
    }
  }

  function stopLiveObjectRefresh() {
    resourceWatchGeneration += 1;
    // Rows and their cursor are cached together, so a later watch resumes exactly here.
    if (liveListPublishTimer) commitLiveCache();
    if (liveSnapshotPollTimer) window.clearInterval(liveSnapshotPollTimer);
    liveSnapshotPollTimer = undefined;
    if (liveListPublishTimer) window.clearTimeout(liveListPublishTimer);
    if (liveDetailTimer) window.clearTimeout(liveDetailTimer);
    if (liveMetricsTimer) window.clearInterval(liveMetricsTimer);
    liveListPublishTimer = undefined;
    liveDetailTimer = undefined;
    liveMetricsTimer = undefined;
    resourceWatchSequence = 0;
    liveResourceStore.abortReset();
    if (resourceWatchRefreshTimer) window.clearTimeout(resourceWatchRefreshTimer);
    resourceWatchRefreshTimer = undefined;
    resourceWatchRefreshPending = false;
    if (!resumeRecoveryPending) resumeRecoveryContext = null;
    const watchId = resourceWatchId;
    resourceWatchId = '';
    resourceWatchKey = '';
    resourceWatchClusterId = '';
    resourceWatchView = '';
    resourceWatchDataKey = '';
    resourceWatchErrorNotified = false;
    resourceWatchStatus = 'idle';
    if (watchId && '__TAURI_INTERNALS__' in window) {
      void import('@tauri-apps/api/core')
        .then(({ invoke }) => invoke('stop_resource_watch', { watchId }))
        .catch(() => undefined);
    }
  }

  function startLiveObjectRefresh() {
    stopLiveObjectRefresh();
    if (!activeClusterId || !['Workloads', 'Resources'].includes(activeView)) return;
    const resource = activeView === 'Workloads' ? workloadResource : selectedResource;
    if (!resource) return;
    const permissions = resourcePermissionSet(resource, null, accessDecisions);
    if (permissions.resolved && !permissions.canWatch) {
      resourceWatchStatus = 'error';
      liveDataStatus = 'loaded';
      liveDataStatusMessage = 'Snapshot loaded · refreshing every 30 seconds (watch is not permitted)';
      startSnapshotPolling();
      return;
    }
    void startResourceWatch(resource);
  }

  function resourceWatchRequest(resource: ResourceDescriptor) {
    return {
      kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
      context: activeCluster,
      group: resource.group,
      version: resource.version,
      kind: resource.kind,
      plural: resource.plural,
      namespaced: resource.namespaced,
      namespace,
      resourceVersion: resourceSnapshotVersions.get(resourceObjectCacheKey(activeClusterId, resource, namespace)) || null,
    };
  }

  async function startResourceWatch(resource: ResourceDescriptor) {
    if (!activeClusterId || !('__TAURI_INTERNALS__' in window)) return;
    if (resourceWatchListenerReady) await resourceWatchListenerReady;
    const requestClusterId = activeClusterId;
    const requestNamespace = namespace;
    const nextWatchKey = `${requestClusterId}\u0000${resourceObjectCacheKey(requestClusterId, resource, requestNamespace)}`;
    if (resourceWatchId && resourceWatchKey === nextWatchKey) return;
    if (resourceWatchId) stopLiveObjectRefresh();
    const watchGeneration = resourceWatchGeneration;
    const requestView = resource.category === 'Workloads' ? 'Workloads' : 'Resources';
    const requestContext = liveRefreshContext(requestClusterId, requestView, resource, requestNamespace);
    const watchId = `resource-${crypto.randomUUID()}`;
    liveResourceStore = new LiveResourceStore(resource.category === 'Workloads' ? workloadObjects : resourceObjects);
    liveStoreVersion = resourceSnapshotVersions.get(requestContext.dataKey) || '';
    resourceWatchSequence = 0;
    resourceWatchId = watchId;
    resourceWatchKey = nextWatchKey;
    resourceWatchClusterId = requestClusterId;
    resourceWatchView = requestView;
    resourceWatchDataKey = requestContext.dataKey;
    resourceWatchStatus = 'connecting';
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke<string>('start_resource_watch', {
        watchId,
        request: resourceWatchRequest(resource),
      });
      if (
        watchGeneration !== resourceWatchGeneration
        ||
        requestClusterId !== activeClusterId
        || requestNamespace !== namespace
        || activeView !== (resource.category === 'Workloads' ? 'Workloads' : 'Resources')
        || (resource.category === 'Workloads' && (!workloadResource || resourceKey(workloadResource) !== resourceKey(resource)))
        || (resource.category !== 'Workloads' && (!selectedResource || resourceKey(selectedResource) !== resourceKey(resource)))
      ) {
        await invoke('stop_resource_watch', { watchId }).catch(() => undefined);
        return;
      }
      resourceWatchId = watchId;
      resourceWatchKey = nextWatchKey;
      resourceWatchClusterId = requestClusterId;
      resourceWatchView = requestView;
      resourceWatchDataKey = resourceObjectCacheKey(requestClusterId, resource, requestNamespace);
      resourceWatchErrorNotified = false;
      if (resource.kind === 'Pod' && !resource.group) {
        // Pod metrics refresh often; only rows whose numbers changed are touched.
        liveMetricsTimer = window.setInterval(() => void refreshLivePodMetrics(resource, watchId), 10_000);
      }
    } catch (error) {
      if (!liveRefreshContextMatchesCurrent(requestContext)) return;
      resourceWatchStatus = 'error';
      markLiveDataUnavailable(`Live updates unavailable for ${resource.kind}`, requestContext);
      // A resource can be listable without watch permission. Keep the current
      // list usable and surface the limitation once instead of retrying loudly.
      resourceWatchErrorNotified = true;
    }
  }

  function commitLiveCache() {
    if (!resourceWatchDataKey) return [];
    const rows = liveResourceStore.rows();
    resourceObjectCache.set(resourceWatchDataKey, rows);
    if (liveStoreVersion) resourceSnapshotVersions.set(resourceWatchDataKey, liveStoreVersion);
    liveDataUpdatedAt.set(resourceWatchDataKey, Date.now());
    return rows;
  }

  function startSnapshotPolling() {
    if (liveSnapshotPollTimer) return;
    liveSnapshotPollTimer = window.setInterval(() => {
      if (document.hidden || hasProtectedWorkflow()) return;
      void refreshVisibleObjectList();
    }, 30_000);
  }

  function publishLiveRows() {
    liveListPublishTimer = undefined;
    if (!resourceWatchId) return;
    const rows = commitLiveCache();
    if (resourceWatchClusterId !== activeClusterId || resourceWatchView !== activeView || resourceWatchDataKey !== activeLiveDataKey()) return;
    lastConnectionVerifiedAt = Date.now();
    if (activeView === 'Workloads') {
      workloadObjects = rows;
      reconcileWorkloadObjectSelection(rows);
    } else {
      resourceObjects = rows;
      reconcileResourceObjectSelection(rows);
    }
    if (editorObject && editorResource && resourceKey(editorResource) === resourceKey((activeView === 'Workloads' ? workloadResource : selectedResource)!)) {
      const current = liveResourceStore.get(editorObject);
      const editable = editorResource.kind === 'ConfigMap' || editorResource.kind === 'Secret' || yamlMode === 'edit' || savingEditor || savingYaml;
      if (!current || (editorObject.uid && current.uid !== editorObject.uid)) {
        if (!editable) { closeEditor(); closeYamlEditor(); }
      } else {
        const changed = current.resourceVersion !== editorObject.resourceVersion;
        editorObject = current;
        if (changed && !editable) queueLiveDetailRefresh();
      }
    }
  }

  function queueLiveDetailRefresh() {
    if (liveDetailTimer) return;
    const watchId = resourceWatchId;
    liveDetailTimer = window.setTimeout(async () => {
      liveDetailTimer = undefined;
      if (watchId !== resourceWatchId || !editorResource || !editorObject || loadingEditor || savingEditor || savingYaml || yamlMode === 'edit') return;
      if (liveDetailReading) { queueLiveDetailRefresh(); return; }
      const resource = editorResource;
      const object = editorObject;
      const cursor = object.resourceVersion;
      liveDetailReading = true;
      try {
        const detail = await invokeRead<ResourceDetail>('get_resource_detail', { request: {
          kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, context: activeCluster,
          group: resource.group, version: resource.version, kind: resource.kind, plural: resource.plural,
          namespaced: resource.namespaced, namespace: objectNamespace(object) || null, name: object.name,
        } });
        if (watchId !== resourceWatchId || editorResource !== resource || !editorObject || editorObject.name !== object.name || editorObject.namespace !== object.namespace || editorObject.uid !== object.uid || savingEditor || String(yamlMode) === 'edit') return;
        editorManifest = detail.manifest;
        editorCertificate = detail.certificate;
        if (yamlObject?.name === object.name && yamlObject.namespace === object.namespace && yamlMode === 'view') showYaml(detail.yaml);
        detailPodsKey = '';
        void loadDetailPods(editorResource, editorObject, editorManifest);
        if (editorObject.resourceVersion !== cursor) queueLiveDetailRefresh();
      } catch {
        // Preserve the last readable details. The collection watch remains live.
      } finally {
        liveDetailReading = false;
      }
    }, 1_000);
  }

  async function refreshLivePodMetrics(resource: ResourceDescriptor, watchId: string) {
    if (watchId !== resourceWatchId) return;
    const capturedRows = new Map(liveResourceStore.rows().map((row) => [`${row.namespace || ''}\u0000${row.name}`, row.uid]));
    try {
      const metrics = await invokeRead<{ name: string; namespace: string; cpuUsage?: string; memoryUsage?: string }[]>('read_pod_metrics', { request: resourceWatchRequest(resource) });
      if (watchId !== resourceWatchId) return;
      const currentMetrics = metrics.filter((metric) => liveResourceStore.get(metric)?.uid === capturedRows.get(`${metric.namespace}\u0000${metric.name}`));
      if (liveResourceStore.applyMetrics(currentMetrics)) publishLiveRows();
    } catch { /* Metrics API availability does not interrupt resource updates. */ }
  }

  function scheduleResourceWatchRefresh(signal: ResourceWatchSignal) {
    if (signal.watchId !== resourceWatchId || resourceWatchClusterId !== activeClusterId || resourceWatchView !== activeView || resourceWatchDataKey !== activeLiveDataKey()) return;
    if (signal.sequence <= resourceWatchSequence) return;
    if (signal.sequence !== resourceWatchSequence + 1) {
      // IPC loss is repaired with a new atomic snapshot, never an incomplete list.
      resourceSnapshotVersions.delete(resourceWatchDataKey);
      startLiveObjectRefresh();
      return;
    }
    resourceWatchSequence = signal.sequence;
    if (signal.resourceVersion) {
      liveStoreVersion = signal.resourceVersion;
      // With nothing waiting to publish, the cached rows already match this cursor.
      if (!liveListPublishTimer && !['resetBegin', 'resetChunk'].includes(signal.action)) resourceSnapshotVersions.set(resourceWatchDataKey, liveStoreVersion);
    }
    if (signal.action === 'resetBegin') { liveResourceStore.beginReset(); return; }
    if (signal.action === 'resetChunk') { liveResourceStore.stage(signal.items || []); return; }
    if (signal.action === 'resetEnd') {
      rememberTableColumns(resourceWatchDataKey, signal.columns);
      if (liveResourceStore.finishReset()) publishLiveRows();
      return;
    }
    if (signal.action === 'connected') {
      resourceWatchStatus = 'connected';
      liveDataStatus = 'live';
      liveDataStatusMessage = '';
      return;
    }
    if (signal.action === 'reconnecting' || signal.action === 'forbidden') {
      liveResourceStore.abortReset();
      resourceWatchStatus = signal.action === 'forbidden' ? 'error' : 'reconnecting';
      liveDataStatus = 'loaded';
      liveDataStatusMessage = signal.action === 'forbidden' ? 'Watch is not permitted · refreshing every 30 seconds' : 'Reconnecting in the background; showing the last snapshot';
      if (signal.action === 'forbidden') startSnapshotPolling();
      return;
    }
    if (signal.action === 'delta' && liveResourceStore.apply(signal.changes || [])) {
      if (!liveListPublishTimer) liveListPublishTimer = window.setTimeout(publishLiveRows, 50);
    }
  }

  async function setupResourceWatchListener() {
    if (!('__TAURI_INTERNALS__' in window)) return;
    try {
      const { listen } = await import('@tauri-apps/api/event');
      resourceWatchUnlisten = await listen<ResourceWatchSignal>('kuberniva://resource-watch', ({ payload }) => {
        if (payload.watchId !== resourceWatchId) return;
        scheduleResourceWatchRefresh(payload);
      });
    } catch {
      resourceWatchUnlisten = undefined;
    }
  }

  function startOverviewRefresh() {
    stopOverviewRefresh();
    if (!activeClusterId || activeView !== 'Overview') return;
    overviewRefreshTimer = window.setInterval(() => void loadClusterOverview(false, true), 60_000);
  }

  /** `quiet` refreshes keep the current numbers on screen with no activity pill and no error banner. */
  async function loadClusterOverview(force = false, quiet = false) {
    if (!activeClusterId || (loadingOverview && !force)) return;
    const overviewClusterId = activeClusterId;
    const requestGeneration = ++overviewRequestGeneration;
    if (!quiet) {
      loadingOverview = true;
      overviewError = '';
    }
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const response = await invokeRead<ClusterOverview>('read_cluster_overview', {
        kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
        context: activeCluster,
      });
      if (requestGeneration === overviewRequestGeneration && overviewClusterId === activeClusterId) {
        clusterOverview = response;
        overviewError = '';
        lastConnectionVerifiedAt = Date.now();
        selectedNodeName = response.nodes.some((node) => node.name === selectedNodeName) ? selectedNodeName : response.nodes[0]?.name || '';
      }
    } catch (error) {
      if (requestGeneration === overviewRequestGeneration && overviewClusterId === activeClusterId && !quiet) overviewError = String(error);
    } finally {
      if (requestGeneration === overviewRequestGeneration && overviewClusterId === activeClusterId) loadingOverview = false;
    }
  }

  async function loadClusterEvents(force = false, quiet = false) {
    if (!activeClusterId || (loadingEvents && !force)) return;
    if (!force && clusterEvents.length && eventsObservedAt && activeClusterId === eventsClusterId) return;
    const requestClusterId = activeClusterId;
    const requestGeneration = ++eventsRequestGeneration;
    if (!quiet) {
      loadingEvents = true;
      eventsError = '';
    }
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const response = await invokeRead<ClusterEvent[]>('read_cluster_events', {
        kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
        context: activeCluster,
      });
      if (requestGeneration === eventsRequestGeneration && requestClusterId === activeClusterId) {
        clusterEvents = response;
        eventsError = '';
        lastConnectionVerifiedAt = Date.now();
        eventsClusterId = requestClusterId;
        eventsObservedAt = new Date().toISOString();
      }
    } catch (error) {
      if (requestGeneration === eventsRequestGeneration && requestClusterId === activeClusterId && !quiet) eventsError = String(error);
    } finally {
      if (requestGeneration === eventsRequestGeneration && requestClusterId === activeClusterId) loadingEvents = false;
    }
  }

  async function chooseKubeconfig(directory: boolean) {
    if (!('__TAURI_INTERNALS__' in window)) {
      notify('The file picker is available in the desktop app');
      return;
    }
    try {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const selectedPath = await open({
        directory,
        multiple: false,
        title: directory ? 'Choose the kubeconfig folder' : 'Choose a kubeconfig file',
      });
      if (typeof selectedPath === 'string') kubeconfigPath = selectedPath;
    } catch (error) {
      notify(`Could not open the picker: ${String(error)}`);
    }
  }

  function closeKubeconfigModal(force = false) {
    if (loadingCatalog && !force) return;
    kubeconfigOpen = false;
    pastedKubeconfig = '';
    schedulePendingResumeRecovery();
  }

  function handleKubeconfigModalKeydown(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    closeKubeconfigModal();
  }

  function handleKubeconfigSourceTabKeydown(event: KeyboardEvent, mode: KubeconfigInputMode) {
    const modes: KubeconfigInputMode[] = ['file', 'folder', 'paste'];
    const currentIndex = modes.indexOf(mode);
    let nextIndex: number | undefined;
    if (event.key === 'ArrowRight' || event.key === 'ArrowDown') nextIndex = (currentIndex + 1) % modes.length;
    if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') nextIndex = (currentIndex - 1 + modes.length) % modes.length;
    if (event.key === 'Home') nextIndex = 0;
    if (event.key === 'End') nextIndex = modes.length - 1;
    if (nextIndex === undefined) return;
    event.preventDefault();
    kubeconfigInputMode = modes[nextIndex];
    void tick().then(() => document.getElementById(`kubeconfig-source-tab-${modes[nextIndex!]}`)?.focus());
  }

  function startSidebarResize(event: PointerEvent) {
    if (sidebarHidden) return;
    const initialX = event.clientX;
    const initialWidth = sidebarWidth;
    const resize = (moveEvent: PointerEvent) => {
      sidebarWidth = Math.min(460, Math.max(200, initialWidth + moveEvent.clientX - initialX));
    };
    const stopResize = () => {
      window.removeEventListener('pointermove', resize);
      window.removeEventListener('pointerup', stopResize);
      persistWorkspace();
    };
    window.addEventListener('pointermove', resize);
    window.addEventListener('pointerup', stopResize, { once: true });
  }

  function savePaneSize(key: string, value: number) {
    try { window.localStorage.setItem(key, String(Math.round(value))); } catch { /* Optional layout preference. */ }
  }

  function loadPaneSize(key: string, fallback: number, minimum: number, maximum: number) {
    try {
      const raw = window.localStorage.getItem(key);
      if (raw === null) return fallback;
      const saved = Number(raw);
      return Number.isFinite(saved) ? Math.min(maximum, Math.max(minimum, saved)) : fallback;
    } catch {
      return fallback;
    }
  }

  function startResourceNavigatorResize(event: PointerEvent) {
    const initialX = event.clientX;
    const initialWidth = resourceNavigatorWidth;
    const resize = (moveEvent: PointerEvent) => {
      resourceNavigatorWidth = Math.min(440, Math.max(220, initialWidth + moveEvent.clientX - initialX));
    };
    const stopResize = () => {
      window.removeEventListener('pointermove', resize);
      window.removeEventListener('pointerup', stopResize);
      savePaneSize(resourceNavigatorWidthStorageKey, resourceNavigatorWidth);
    };
    window.addEventListener('pointermove', resize);
    window.addEventListener('pointerup', stopResize, { once: true });
  }

  function startResourceObjectPaneResize(event: PointerEvent) {
    const initialX = event.clientX;
    const initialWidth = resourceObjectPaneWidth;
    const resize = (moveEvent: PointerEvent) => {
      resourceObjectPaneWidth = Math.min(520, Math.max(180, initialWidth + moveEvent.clientX - initialX));
    };
    const stopResize = () => {
      window.removeEventListener('pointermove', resize);
      window.removeEventListener('pointerup', stopResize);
      savePaneSize(resourceObjectPaneWidthStorageKey, resourceObjectPaneWidth);
    };
    window.addEventListener('pointermove', resize);
    window.addEventListener('pointerup', stopResize, { once: true });
  }

  /** Column drags start from the rendered width and follow the pointer 1:1 at any zoom. */
  function columnWidthFromDrag(event: { clientX: number }, start: Parameters<typeof columnFromDrag>[1]) {
    return Math.max(48, columnFromDrag(event, start));
  }

  type GridColumn = { key: string; label: string; width: string };
  const overviewNodeColumns: GridColumn[] = [
    { key: 'node', label: 'Node', width: 'minmax(120px, 1.4fr)' }, { key: 'status', label: 'Status', width: '96px' },
    { key: 'roles', label: 'Roles', width: 'minmax(70px, .8fr)' }, { key: 'cpu', label: 'CPU', width: 'minmax(100px, 1fr)' },
    { key: 'memory', label: 'Memory', width: 'minmax(100px, 1fr)' }, { key: 'kubelet', label: 'Kubelet', width: '72px' },
  ];
  const argoAppColumns: GridColumn[] = [
    { key: 'app', label: 'Application', width: 'minmax(170px, 1.3fr)' }, { key: 'health', label: 'Health', width: '118px' },
    { key: 'sync', label: 'Sync', width: '118px' }, { key: 'last', label: 'Last sync', width: 'minmax(110px, .8fr)' },
    { key: 'source', label: 'Source', width: 'minmax(150px, 1.2fr)' }, { key: 'destination', label: 'Destination', width: 'minmax(140px, 1fr)' },
  ];

  /** A grid template for a table's columns with its dragged widths applied. */
  function gridTemplate(columns: GridColumn[], scope: string, ..._dependencies: unknown[]) {
    return columnTracks(columns, columnWidths[scope], draggingColumnScope === scope).map((column) => column.width).join(' ');
  }

  /** Narrowest a table can get before it scrolls sideways: padding + gaps + column minimums. */
  function tableMinWidth(columns: GridColumn[], scope: string, padding: number, gap: number, ..._dependencies: unknown[]) {
    return padding + gap * (columns.length - 1) + columnTracks(columns, columnWidths[scope], draggingColumnScope === scope).reduce((total, column) => total + column.min, 0);
  }

  function loadColumnWidths() {
    try {
      const parsed = JSON.parse(window.localStorage.getItem(layoutStorageKeys.columns) || '{}');
      return parsed && typeof parsed === 'object' ? parsed as Record<string, Record<string, number>> : {};
    } catch {
      return {};
    }
  }

  let draggingColumnScope = '';

  /**
   * At the start of a drag, columns left of the edge are pinned at their rendered width and
   * columns to its right go back to flexing, so the edge follows the pointer and only the
   * right side gives up space.
   */
  function freezeLeftColumns(scope: string) {
    return (node: HTMLElement) => {
      const scoped = { ...(columnWidths[scope] || {}) };
      for (const [key, width] of Object.entries(leftColumnWidths(node))) scoped[key] = Math.round(width);
      const own = node.parentElement;
      if (own?.dataset.column) scoped[own.dataset.column] = Math.round(own.offsetWidth);
      for (const key of columnsRightOf(node)) delete scoped[key];
      draggingColumnScope = scope;
      columnWidths = { ...columnWidths, [scope]: scoped };
    };
  }

  /** When a drag ends, every column's width is kept as its share of the table (see column-tracks). */
  function commitColumnWidths(scope: string) {
    return async (value: number, node: HTMLElement) => {
      if (value <= 0) {
        // Double-click resets the whole table to its natural layout.
        columnWidths = { ...columnWidths, [scope]: {} };
      } else {
        await tick();
        const row = node.parentElement?.parentElement;
        if (row) columnWidths = { ...columnWidths, [scope]: { ...(columnWidths[scope] || {}), ...measureColumns(row) } };
      }
      draggingColumnScope = '';
      saveColumnWidths();
    };
  }

  function setColumnWidth(scope: string, key: string, width: number) {
    const scoped = { ...(columnWidths[scope] || {}) };
    if (width > 0) scoped[key] = Math.round(width);
    else delete scoped[key];
    columnWidths = { ...columnWidths, [scope]: scoped };
  }

  function saveColumnWidths() {
    try { window.localStorage.setItem(layoutStorageKeys.columns, JSON.stringify(columnWidths)); } catch { /* Optional layout preference. */ }
  }


  function syncOverviewClock(onOverview: boolean) {
    if (onOverview && !overviewClockTimer) overviewClockTimer = window.setInterval(() => (overviewClock = Date.now()), 1_000);
    if (!onOverview && overviewClockTimer) {
      window.clearInterval(overviewClockTimer);
      overviewClockTimer = undefined;
    }
  }

  function metricsAgeLabel(seconds: number | null) {
    if (seconds === null) return '';
    return seconds < 2 ? 'just now' : seconds < 90 ? `${seconds}s ago` : `${Math.round(seconds / 60)}m ago`;
  }

  function setWorkloadPanePercent(percent: number) {
    workloadListPercent = panePercent(percent);
    savePaneSize(workloadPaneStorageKey, workloadListPercent);
  }

  function resizeWorkloadPaneWithKeyboard(event: KeyboardEvent) {
    const next = event.key === 'Home' ? 25 : event.key === 'End' ? 70
      : event.key === 'ArrowLeft' ? workloadListPercent - 2
        : event.key === 'ArrowRight' ? workloadListPercent + 2 : null;
    if (next === null) return;
    event.preventDefault();
    setWorkloadPanePercent(next);
  }

  function startWorkloadPaneResize(event: PointerEvent) {
    if (event.button !== 0) return;
    event.preventDefault();
    stopWorkloadPaneResize?.();
    const handle = event.currentTarget as HTMLElement;
    const grid = handle.closest('.workload-grid');
    if (!grid) return;
    handle.setPointerCapture(event.pointerId);
    const move = (pointer: PointerEvent) => {
      const bounds = grid.getBoundingClientRect();
      workloadListPercent = panePercent(100 * (pointer.clientX - bounds.left) / bounds.width);
    };
    const stop = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', stop);
      window.removeEventListener('pointercancel', stop);
      if (handle.hasPointerCapture(event.pointerId)) handle.releasePointerCapture(event.pointerId);
      savePaneSize(workloadPaneStorageKey, workloadListPercent);
      stopWorkloadPaneResize = undefined;
    };
    stopWorkloadPaneResize = stop;
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', stop, { once: true });
    window.addEventListener('pointercancel', stop, { once: true });
  }

  function toggleSidebar() {
    sidebarHidden = !sidebarHidden;
    persistWorkspace();
  }

  function isFavoriteCluster(clusterId: string) {
    return favoriteClusterIds.includes(clusterId);
  }

  function favoriteLabel(cluster: Cluster) {
    return favoriteClusterNames[cluster.id] || cluster.name;
  }

  /** Two letters that tell favorites apart at a glance: "payments-staging" → "PS". */
  function favoriteInitials(label: string) {
    const words = label.split(/[^A-Za-z0-9]+/).filter(Boolean);
    const letters = words.length > 1 ? words[0][0] + words[1][0] : (words[0] || label).slice(0, 2);
    return letters.toUpperCase();
  }

  /** Each favorite slot gets its own hue, spread around the color wheel. */
  function favoriteHue(index: number) {
    return String([18, 152, 212, 280, 45, 330, 110, 190, 250, 0][index % 10]);
  }

  function openFavoriteContextMenu(event: MouseEvent, cluster: Cluster) {
    event.preventDefault();
    const menuWidth = 190;
    const menuHeight = 92;
    favoriteContextMenu = {
      clusterId: cluster.id,
      x: Math.min(event.clientX, window.innerWidth - menuWidth - 12),
      y: Math.min(event.clientY, window.innerHeight - menuHeight - 12),
    };
  }

  function startFavoriteRename(clusterId: string) {
    const cluster = clusters.find((candidate) => candidate.id === clusterId);
    if (!cluster) return;
    favoriteRenameId = clusterId;
    favoriteRenameValue = favoriteLabel(cluster);
    favoriteContextMenu = null;
    void tick().then(() => document.querySelector<HTMLInputElement>('.favorite-rename input')?.select());
  }

  function cancelFavoriteRename() {
    favoriteRenameId = '';
    favoriteRenameValue = '';
    schedulePendingResumeRecovery();
  }

  function saveFavoriteRename() {
    const cluster = clusters.find((candidate) => candidate.id === favoriteRenameId);
    if (!cluster) return cancelFavoriteRename();
    const label = favoriteRenameValue.trim().slice(0, 80);
    favoriteClusterNames = { ...favoriteClusterNames };
    if (label && label !== cluster.name) favoriteClusterNames[cluster.id] = label;
    else delete favoriteClusterNames[cluster.id];
    persistWorkspace();
    notify(label && label !== cluster.name ? `Shortcut renamed to ${label}.` : 'Shortcut reset to the cluster name.');
    cancelFavoriteRename();
  }

  $: activeClusterRecord = clusters.find((cluster) => cluster.id === activeClusterId) || null;
  $: activeIsFavorite = Boolean(activeClusterRecord && favoriteClusterIds.includes(activeClusterRecord.id));

  function toggleFavoriteCluster(cluster: Cluster) {
    if (isFavoriteCluster(cluster.id)) {
      favoriteClusterIds = favoriteClusterIds.filter((id) => id !== cluster.id);
      const { [cluster.id]: _removedFavoriteName, ...remainingFavoriteNames } = favoriteClusterNames;
      favoriteClusterNames = remainingFavoriteNames;
      notify(`${cluster.name} removed from Favorites.`);
    } else if (favoriteClusterIds.length >= 10) {
      notify('Favorites is limited to 10 cluster shortcuts. Remove one before adding another.');
      return;
    } else {
      favoriteClusterIds = [...favoriteClusterIds, cluster.id];
      notify(`${cluster.name} added to Favorites.`);
    }
    persistWorkspace();
  }

  function updateCluster(id: string, changes: Partial<Cluster>) {
    clusters = clusters.map((cluster) => cluster.id === id ? { ...cluster, ...changes } : cluster);
  }

  /** Checks or unchecks a namespace; the menu stays open so several can be picked in a row. */
  function pickNamespace(name: string) {
    namespaceDraft = toggleNamespace(namespaceDraft, name);
    window.clearTimeout(namespaceApplyTimer);
    const clusterId = activeClusterId;
    namespaceApplyTimer = window.setTimeout(() => {
      if (clusterId === activeClusterId) void chooseNamespace(namespaceDraft, namespaceOpen);
    }, 350);
  }

  async function chooseNamespace(nextNamespace: string, keepMenuOpen = false) {
    window.clearTimeout(namespaceApplyTimer);
    if (namespace === nextNamespace) {
      namespaceOpen = keepMenuOpen;
      return;
    }
    cancelPendingLiveRefresh();
    clearResourceObjectSelection();
    const resourceToReload = selectedResource;
    if (activeClusterId && resourceToReload) clearLiveDataFreshness(activeClusterId, resourceToReload, namespace);
    if (activeClusterId && workloadResource) clearLiveDataFreshness(activeClusterId, workloadResource, namespace);
    namespace = nextNamespace;
    catalogPermissionsReady = false;
    permissionError = '';
    namespaceOpen = keepMenuOpen;
    clusterPickerOpen = false;
    selectedResource = null;
    resourceObjects = [];
    closeEditor();
    closeYamlEditor();
    let reload: Promise<unknown> | undefined;
    if (activeView === 'Workloads') {
      reload = navigateTo('Workloads');
    } else if (activeView === 'Resources' && resourceToReload) {
      reload = openResource(resourceToReload);
    } else if (activeView === 'Logs') {
      closeLogs();
      reload = navigateTo('Workloads');
    }
    // Navigating closes menus; this one stays for the next choice.
    if (keepMenuOpen) namespaceOpen = true;
    await reload;
    void loadCatalogPermissions();
    rememberActiveClusterSession();
    persistWorkspace();
  }

  function selectResourceCategory(category: ResourceCategory | 'All resources') {
    cancelPendingLiveRefresh();
    clearResourceObjectSelection();
    if (activeClusterId && selectedResource) clearLiveDataFreshness(activeClusterId, selectedResource, namespace);
    selectedCategory = category;
    sidebarResourceCategory = category;
    resourceSearch = '';
    clusterPickerOpen = false;
    selectedResource = null;
    resourceObjects = [];
    closeEditor();
    closeYamlEditor();
    const firstResource = resourceWorkspaceResources
      .filter((resource) => category === 'All resources' || resource.category === category)
      .sort((left, right) => left.kind.localeCompare(right.kind))[0];
    if (firstResource) void openResource(firstResource);
  }

  async function refreshClusterConnection(cluster: Cluster) {
    if (!activeClusterId || activeClusterId !== cluster.id) return false;
    const requestClusterId = cluster.id;
    const connectionGeneration = ++connectionRequestGeneration;
    resourceRequestGeneration += 1;
    workloadRequestGeneration += 1;
    overviewRequestGeneration += 1;
    eventsRequestGeneration += 1;
    loadingOverview = false;
    loadingEvents = false;
    stopLiveObjectRefresh();
    clearResourceObjectSelection();
    loadingObjects = false;
    loadingWorkloads = false;
    invalidateCurrentAccessDecisions();
    clearClusterObjectCache(requestClusterId);
    catalogCache.delete(requestClusterId);
    // Keep the last readable snapshot on screen while the connection is checked.
    relatedPods = null;
    relatedObject = null;
    closeLogs();
    closeEditor();
    closeYamlEditor();
    liveDataStatus = 'loading';
    liveDataStatusMessage = 'Waiting for a fresh live snapshot';
    catalogError = '';
    overviewError = '';
    eventsError = '';
    loadingCatalog = true;
    updateCluster(requestClusterId, { status: 'Connecting', tone: 'blue' });
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('invalidate_cluster_client', {
        kubeconfigPath: cluster.kubeconfigPath || kubeconfigPath || null,
        context: cluster.name,
      }).catch(() => undefined);
      const response = await invokeRead<ClusterCatalog>('discover_cluster_catalog', {
        kubeconfigPath: cluster.kubeconfigPath || kubeconfigPath || null,
        context: cluster.name,
      });
      if (requestClusterId !== activeClusterId || connectionGeneration !== connectionRequestGeneration) return false;
      catalog = response;
      catalogCache.set(requestClusterId, response);
      storeCatalog(requestClusterId, response);
      await loadCatalogPermissions(true);
      updateCluster(requestClusterId, { status: 'Connected', tone: 'green' });
      return true;
    } catch (error) {
      if (requestClusterId === activeClusterId && connectionGeneration === connectionRequestGeneration) {
        catalogError = String(error);
        liveDataStatus = resourceObjects.length || workloadObjects.length || clusterOverview ? 'stale' : 'unavailable';
        liveDataStatusMessage = 'Connection check failed. Reconnect when the cluster is reachable.';
        updateCluster(requestClusterId, { status: 'Connection failed', tone: 'red' });
        notify(`Could not refresh ${cluster.name}: ${catalogError}`);
      }
      return false;
    } finally {
      if (requestClusterId === activeClusterId && connectionGeneration === connectionRequestGeneration) loadingCatalog = false;
    }
  }

  async function refreshCurrentView() {
    const cluster = clusters.find((candidate) => candidate.id === activeClusterId);
    if (!cluster || refreshingCluster || loadingCatalog) return;
    if (hasProtectedWorkflow()) {
      markResumeRecoveryPending();
      markLiveDataPaused();
      return;
    }
    const requestClusterId = cluster.id;
    const requestView = activeView;
    const requestNamespace = namespace;
    const previousWorkloadResource = workloadResource;
    const previousSelectedResource = selectedResource;
    const refreshGeneration = ++refreshViewGeneration;
    refreshingCluster = true;
    try {
      if (!await refreshClusterConnection(cluster)) return;
      if (refreshGeneration !== refreshViewGeneration || requestClusterId !== activeClusterId || requestView !== activeView || requestNamespace !== namespace) return;
      if (requestView === 'Overview' || requestView === 'Events') {
        // A manual refresh after reconnecting restarts the feed with a fresh snapshot.
        if ('__TAURI_INTERNALS__' in window) {
          stopLiveFeed();
          await syncLiveFeed();
        } else if (requestView === 'Overview') {
          await loadClusterOverview(true);
          startOverviewRefresh();
        } else {
          await loadClusterEvents(true);
        }
        return;
      }
      if (requestView === 'Helm') {
        await loadHelmReleases(true);
        return;
      }
      if (requestView === 'Topology') {
        await loadTopology(true);
        startTopologyRefresh();
        return;
      }
      if (requestView === 'OCM') {
        await loadOcm(true);
        stopLiveFeed();
        await syncLiveFeed();
        return;
      }
      if (requestView === 'Argo CD') {
        await loadArgoApps(true);
        stopLiveFeed();
        await syncLiveFeed();
        return;
      }
      if (requestView === 'Workloads') {
        const resource = workloadResources.find((candidate) => previousWorkloadResource && resourceKey(candidate) === resourceKey(previousWorkloadResource))
          || workloadResources.find((candidate) => candidate.kind === 'Pod' && !candidate.group)
          || workloadResources[0];
        if (!resource) return;
        clearResourceObjectCacheEntry(requestClusterId, resource, namespace);
        await loadWorkloadResource(resource);
        startLiveObjectRefresh();
        return;
      }
      if (requestView === 'Resources') {
        const resource = accessibleCatalogResources.find((candidate) => previousSelectedResource && resourceKey(candidate) === resourceKey(previousSelectedResource));
        if (!resource) {
          selectedResource = null;
          resourceObjects = [];
          clearResourceObjectSelection();
          return;
        }
        selectedResource = resource;
        clearResourceObjectCacheEntry(requestClusterId, resource, namespace);
        await openResource(resource);
        return;
      }
      if (requestView === 'Logs') {
        logRequestGeneration += 1;
        loadingLogs = false;
        await loadLogs(true);
      }
    } catch (error) {
      const failedResource = requestView === 'Workloads' ? previousWorkloadResource : previousSelectedResource;
      if (requestClusterId === activeClusterId && requestView === activeView && requestNamespace === namespace && failedResource && (requestView === 'Resources' || requestView === 'Workloads')) {
        markLiveDataUnavailable('Could not refresh live data', liveRefreshContext(requestClusterId, requestView, failedResource, requestNamespace));
      }
      notify(`Refresh failed for ${cluster.name}: ${String(error)}`);
    } finally {
      if (refreshGeneration === refreshViewGeneration) refreshingCluster = false;
    }
  }

  async function refreshVisibleObjectList() {
    if (!activeClusterId) return;
    if (hasProtectedWorkflow()) {
      markResourceWatchRefreshPending();
      markLiveDataPaused();
      return;
    }
    if (
      loadingCatalog
      || loadingWorkloads
      || loadingObjects
      || loadingEditor
      || savingEditor
      || loadingYaml
      || savingYaml
      || deletingResource
    ) {
      markResourceWatchRefreshPending();
      if (hasPreservedLiveState()) markLiveDataPaused();
      return;
    }
    if (activeView === 'Workloads' && workloadResource) {
      const resource = workloadResource;
      clearResourceObjectCacheEntry(activeClusterId, resource, namespace);
      await loadWorkloadResource(resource, true);
      return;
    }
    if (activeView === 'Resources' && selectedResource) {
      const resource = selectedResource;
      clearResourceObjectCacheEntry(activeClusterId, resource, namespace);
      await openResource(resource, { silent: true });
    }
  }

  function flushPendingResourceWatchRefresh() {
    if (!resourceWatchRefreshPending || loadingCatalog || loadingWorkloads || loadingObjects || loadingEditor || savingEditor || loadingYaml || savingYaml || deletingResource) return;
    resourceWatchRefreshPending = false;
    if (!resumeRecoveryPending) resumeRecoveryContext = null;
    void refreshVisibleObjectList();
  }

  /** After a system sleep, free snapshot reads that were stuck on dead connections. Live watches keep running. */
  function resetSnapshotReadsAfterSleep() {
    const listWasLoading = (loadingWorkloads && activeView === 'Workloads') || (loadingObjects && activeView === 'Resources');
    overviewRequestGeneration += 1;
    eventsRequestGeneration += 1;
    loadingOverview = false;
    loadingEvents = false;
    if (listWasLoading) {
      resourceRequestGeneration += 1;
      workloadRequestGeneration += 1;
      loadingObjects = false;
      loadingWorkloads = false;
      void refreshVisibleObjectList();
    }
  }

  function handleSystemResumed() {
    // The backend already dropped stale connections and resumed every live watch from its cursor.
    resetSnapshotReadsAfterSleep();
    if (activeView === 'Overview') void loadClusterOverview(true, true);
    else if (activeView === 'Events') void loadClusterEvents(true, true);
    else queueLiveResumeRecovery();
  }

  function snapshotAgeMs() {
    const observed = activeView === 'Overview' ? clusterOverview?.observedAt : activeView === 'Events' ? eventsObservedAt : '';
    const time = observed ? Date.parse(observed) : NaN;
    return Number.isFinite(time) ? Date.now() - time : Number.POSITIVE_INFINITY;
  }

  /**
   * After the window has been in the background (another app, Stage Manager, minimized),
   * pooled connections and cached credentials may have gone stale without an error. The
   * backend drops them and every live list and feed reopens from its last cursor, so only
   * what changed while away arrives; nothing on screen resets.
   */
  function resumeBackendAfterAway(hiddenDuration: number) {
    if (hiddenDuration < BACKEND_RESUME_AFTER_MS || !activeClusterId || !('__TAURI_INTERNALS__' in window)) return;
    if (Date.now() - lastBackendResumeAt < BACKEND_RESUME_AFTER_MS) return;
    lastBackendResumeAt = Date.now();
    void import('@tauri-apps/api/core').then(({ invoke }) => invoke('resume_live_connections')).catch(() => undefined);
  }

  function queueLiveResumeRecovery(_hiddenDuration = 0) {
    if (!activeClusterId || !['Overview', 'Events', 'Workloads', 'Resources', 'Logs'].includes(activeView)) return;
    const feedView = activeView === 'Overview' || activeView === 'Events';
    const watchStatus = feedView ? (liveFeedStatus === 'live' ? 'connected' : liveFeedStatus === 'reconnecting' ? 'reconnecting' : 'idle') : resourceWatchStatus;
    const action = resumeAction({ view: activeView, watchStatus, connectionFailed: Boolean(catalogError), snapshotAgeMs: snapshotAgeMs() });
    if (action === 'none') return;
    if (action === 'quiet-refresh') {
      if (activeView === 'Overview') void loadClusterOverview(false, true);
      else void loadClusterEvents(true, true);
      return;
    }
    if (action === 'restart-watch') {
      if (!hasProtectedWorkflow()) startLiveObjectRefresh();
      return;
    }
    if (refreshingCluster || loadingCatalog) return;
    if (liveDataStatus !== 'unavailable') markLiveDataStale('Live data is stale; refresh is available');
    if (hasProtectedWorkflow()) {
      markResumeRecoveryPending();
      markLiveDataPaused('Refresh paused while your current workflow is open');
      return;
    }
    markResumeRecoveryPending();
    if (resumeRecoveryTimer) window.clearTimeout(resumeRecoveryTimer);
    resumeRecoveryTimer = window.setTimeout(() => {
      resumeRecoveryTimer = undefined;
      if (!resumeRecoveryPending || hasProtectedWorkflow()) return;
      if (!pendingResumeContextMatchesCurrentView()) {
        resumeRecoveryPending = false;
        resumeRecoveryContext = null;
        return;
      }
      resumeRecoveryPending = false;
      resumeRecoveryContext = null;
      void refreshCurrentView();
    }, 250);
  }

  async function setupWindowFocusListener() {
    if (!('__TAURI_INTERNALS__' in window)) return;
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      stopWindowFocusListening = await getCurrentWindow().onFocusChanged(({ payload: focused }) => {
        if (!focused) {
          lastHiddenAt = Date.now();
          return;
        }
        const hiddenDuration = lastHiddenAt ? Date.now() - lastHiddenAt : 0;
        lastHiddenAt = 0;
        resumeBackendAfterAway(hiddenDuration);
        queueLiveResumeRecovery(hiddenDuration);
      });
    } catch {
      stopWindowFocusListening?.();
      stopWindowFocusListening = undefined;
    }
  }

  function applyTheme(nextTheme: ThemeMode) {
    theme = nextTheme;
    if (typeof document !== 'undefined') document.documentElement.dataset.theme = nextTheme;
    try {
      window.localStorage.setItem(themeStorageKey, nextTheme);
    } catch {
      // A theme preference is optional and should never block the workspace.
    }
  }

  function revealWindow() {
    if (!('__TAURI_INTERNALS__' in window)) return;
    const fontsReady = Promise.race([document.fonts.ready, new Promise((resolve) => window.setTimeout(resolve, 300))]);
    void fontsReady.then(() => requestAnimationFrame(() => {
      void import('@tauri-apps/api/window')
        .then(({ getCurrentWindow }) => getCurrentWindow().show())
        .catch(() => undefined);
    }));
  }

  async function loadAppVersion() {
    if (!('__TAURI_INTERNALS__' in window)) return;
    try {
      const { getVersion } = await import('@tauri-apps/api/app');
      appVersion = await getVersion();
    } catch {
      appVersion = '';
    }
  }

  function friendlyUpdateError(error: unknown) {
    const message = String(error);
    if (/404|valid release JSON|Not Found/i.test(message)) return 'No update has been published yet.';
    if (/network|connect|dns|offline|timed out/i.test(message)) return 'Could not reach GitHub. Check your connection and try again.';
    if (/signature/i.test(message)) return 'The downloaded update failed its signature check and was not installed.';
    return message.replace(/^Error:\s*/, '');
  }

  let updateDialogOpen = false;
  // Updates are checked hourly; "Later" snoozes the reminder for that version for 6 hours.
  const UPDATE_CHECK_EVERY_MS = 60 * 60 * 1000;
  const UPDATE_SNOOZE_MS = 6 * 60 * 60 * 1000;
  const updateSnoozeKey = 'kuberniva.update-snooze.v1';
  let lastUpdateCheckAt = 0;

  function updateSnoozed(version: string) {
    try {
      const saved = JSON.parse(window.localStorage.getItem(updateSnoozeKey) || 'null') as { version?: string; at?: number } | null;
      return saved?.version === version && Date.now() - (saved.at || 0) < UPDATE_SNOOZE_MS;
    } catch {
      return false;
    }
  }

  /** Runs a quiet check when the last one is an hour old; the wall clock survives sleep and App Nap. */
  function maybeCheckForUpdates() {
    if (Date.now() - lastUpdateCheckAt >= UPDATE_CHECK_EVERY_MS) void checkForUpdates(true);
  }
  let updatePollTimer: ReturnType<typeof window.setInterval> | undefined;
  let stopUpdateMenuListening: (() => void) | undefined;

  function dismissUpdateDialog() {
    updateDialogOpen = false;
    if (updateState === 'available' && pendingUpdate) {
      try { window.localStorage.setItem(updateSnoozeKey, JSON.stringify({ version: pendingUpdate.version, at: Date.now() })); } catch { /* Optional reminder state. */ }
    }
  }

  /** The Kuberniva menu's "Check for Updates…" and a quiet check every hour. */
  async function setupUpdateChecks() {
    updatePollTimer = window.setInterval(maybeCheckForUpdates, 5 * 60 * 1000);
    window.addEventListener('focus', maybeCheckForUpdates);
    document.addEventListener('visibilitychange', maybeCheckForUpdates);
    if (!('__TAURI_INTERNALS__' in window)) return;
    try {
      const { listen } = await import('@tauri-apps/api/event');
      stopUpdateMenuListening = await listen('kuberniva://check-for-updates', () => {
        if (updateState === 'available' || updateState === 'downloading' || updateState === 'ready') updateDialogOpen = true;
        else void checkForUpdates(false);
      });
    } catch {
      stopUpdateMenuListening = undefined;
    }
  }

  async function checkForUpdates(silent = false) {
    if (!('__TAURI_INTERNALS__' in window) || updateState === 'checking' || updateState === 'downloading' || updateState === 'ready') return;
    // A quiet check never disturbs the update window while it is open.
    if (silent && updateDialogOpen) return;
    lastUpdateCheckAt = Date.now();
    const previousState = updateState;
    updateState = 'checking';
    updateError = '';
    try {
      const { check } = await import('@tauri-apps/plugin-updater');
      const update = await check();
      updateCheckedAt = new Date().toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
      if (update) {
        pendingUpdate = update as unknown as PendingUpdate;
        updateState = 'available';
        // A new version asks on its own; after "Later" it asks again 6 hours on. A manual check always shows it.
        if (!silent || !updateSnoozed(update.version)) updateDialogOpen = true;
      } else {
        pendingUpdate = null;
        updateState = 'current';
        if (!silent) {
          updateDialogOpen = true;
        }
      }
    } catch (error) {
      // A quiet launch check never interrupts; a manual check explains what happened.
      updateState = silent ? (previousState === 'available' && pendingUpdate ? 'available' : 'idle') : 'error';
      updateError = silent ? '' : friendlyUpdateError(error);
    }
  }

  async function installUpdate() {
    if (!pendingUpdate || updateState === 'downloading') return;
    updateState = 'downloading';
    updateProgress = 0;
    let total = 0;
    let received = 0;
    try {
      await pendingUpdate.downloadAndInstall((event) => {
        if (event.event === 'Started') total = event.data?.contentLength || 0;
        if (event.event === 'Progress') {
          received += event.data?.chunkLength || 0;
          updateProgress = total ? Math.min(1, received / total) : null;
        }
      });
      updateState = 'ready';
      updateProgress = 1;
    } catch (error) {
      updateState = 'error';
      updateError = friendlyUpdateError(error);
      updateProgress = null;
    }
  }

  async function restartToUpdate() {
    const { relaunch } = await import('@tauri-apps/plugin-process');
    await relaunch();
  }

  function toggleTheme() {
    applyTheme(theme === 'light' ? 'dark' : 'light');
    persistWorkspace();
    notify(`${theme === 'dark' ? 'Dark' : 'Light'} mode enabled.`);
  }

  function loadUiScalePreference() {
    try {
      const saved = Number(window.localStorage.getItem(uiScaleStorageKey));
      return Number.isFinite(saved) && saved >= 0.8 && saved <= 1.25 ? saved : 1;
    } catch {
      return 1;
    }
  }

  async function applyUiScale(nextScale: number, save = true) {
    uiScale = Math.min(1.25, Math.max(0.8, Math.round(nextScale * 20) / 20));
    if (save) {
      try { window.localStorage.setItem(uiScaleStorageKey, String(uiScale)); } catch { /* Optional preference. */ }
    }
    if ('__TAURI_INTERNALS__' in window) {
      try {
        const { getCurrentWebview } = await import('@tauri-apps/api/webview');
        await getCurrentWebview().setZoom(uiScale);
        return;
      } catch (error) {
        if (save) notify(`Could not resize the interface: ${String(error)}`);
      }
    }
    document.documentElement.style.zoom = String(uiScale);
  }

  function adjustUiScale(change: number) {
    void applyUiScale(uiScale + change);
  }

  function openCommandSearch() {
    commandQuery = '';
    commandOpen = true;
    void tick().then(() => document.getElementById('global-command-search')?.focus());
  }

  function closeCommandSearch() {
    commandOpen = false;
    commandQuery = '';
    schedulePendingResumeRecovery();
  }

  function handleCommandKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      closeCommandSearch();
      return;
    }
    if ((event.key === 'ArrowDown' || event.key === 'ArrowUp') && globalSearchResults.length) {
      event.preventDefault();
      commandIndex = (commandIndex + (event.key === 'ArrowDown' ? 1 : -1) + globalSearchResults.length) % globalSearchResults.length;
      void tick().then(() => document.querySelector('.command-result[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' }));
      return;
    }
    if (event.key === 'Enter' && globalSearchResults[commandIndex]) {
      event.preventDefault();
      void openGlobalSearchResult(globalSearchResults[commandIndex]);
    }
  }

  async function openGlobalSearchResult(result: GlobalSearchResult) {
    closeCommandSearch();
    await showObject(result.resource, result.type === 'object' && result.object ? result.object : null);
  }

  function selectSidebarResourceCategory(category: ResourceCategory | 'All resources') {
    sidebarResourceCategory = category;
    sidebarResourceSearch = '';
  }

  function toggleClusterCli() {
    if (!activeClusterId) {
      notify('Select a cluster before opening the terminal.');
      return;
    }
    if (cliDrawer.open) setCliDrawer({ open: false });
    else showCliTab(activeCliTab?.id ?? openCliTab());
  }

  function setCliDrawer(changes: Partial<CliDrawer>) {
    if (activeClusterId) cliDrawers = { ...cliDrawers, [activeClusterId]: { ...(cliDrawers[activeClusterId] ?? closedDrawer), ...changes } };
  }

  /** Adds a terminal for the active cluster and returns its id. */
  function openCliTab() {
    const tab = newCliTab(cliTabs, activeClusterId, crypto.randomUUID());
    cliTabs = [...cliTabs, tab];
    return tab.id;
  }

  function showCliTab(id: string) {
    setCliDrawer({ open: true, activeId: id });
    void tick().then(() => {
      document.querySelector(`[data-cli-tab="${id}"]`)?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      document.querySelector<HTMLTextAreaElement>(`[data-cli-input="${id}"]`)?.focus();
    });
  }

  function closeCliTab(tab: CliTab) {
    void stopCliRun(tab.runId);
    const next = tab.id === activeCliTab?.id ? neighbourTab(clusterCliTabs, tab.id) : activeCliTab?.id ?? '';
    cliTabs = cliTabs.filter((entry) => entry.id !== tab.id);
    if (next) showCliTab(next);
    else setCliDrawer({ open: false, expanded: false, split: false, activeId: '' });
  }

  function loadCliHistory() {
    try {
      const parsed = JSON.parse(window.localStorage.getItem(cliHistoryStorageKey) || '[]');
      return Array.isArray(parsed) ? parsed.filter((entry): entry is string => typeof entry === 'string').slice(0, 100) : [];
    } catch {
      return [];
    }
  }

  function rememberCliCommand(command: string) {
    cliHistory = [command, ...cliHistory.filter((entry) => entry !== command)].slice(0, 100);
    try {
      window.localStorage.setItem(cliHistoryStorageKey, JSON.stringify(cliHistory));
    } catch {
      // History is a convenience only.
    }
  }

  function stripAnsi(text: string) {
    // eslint-disable-next-line no-control-regex
    return text.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '');
  }

  function cliExitSummary(payload: CliExitEvent, startedAt: number): CliLine {
    const seconds = ((Date.now() - startedAt) / 1000).toFixed(1);
    const text = payload.cancelled
      ? `^C stopped after ${seconds}s`
      : payload.error
        ? `Failed: ${payload.error}`
        : payload.success ? `✓ done in ${seconds}s` : `✗ exited with code ${payload.exitCode ?? 'unknown'} after ${seconds}s`;
    return { stream: payload.success || payload.cancelled ? 'meta' : 'stderr', text };
  }

  function setupCliListeners() {
    cliListenersReady ??= (async () => {
      const { listen } = await import('@tauri-apps/api/event');
      await listen<CliOutputEvent>('kuberniva://cli-output', ({ payload }) => {
        const lines = payload.chunks.map((chunk): CliLine => ({ stream: chunk.stream, text: stripAnsi(chunk.text.replace(/\r?\n$/, '')) }));
        cliTabs = appendRunOutput(cliTabs, payload.runId, lines);
      });
      await listen<CliExitEvent>('kuberniva://cli-exit', ({ payload }) => {
        const tab = cliTabs.find((entry) => entry.runId === payload.runId);
        if (!tab) return;
        cliTabs = appendRunOutput(cliTabs, payload.runId, [cliExitSummary(payload, tab.startedAt)], true);
        schedulePendingResumeRecovery();
      });
    })();
    return cliListenersReady;
  }

  async function copyCliOutput(tab: CliTab) {
    const text = tab.lines.map((line) => line.text).join('\n');
    if (!text) return;
    try {
      const { writeText } = await import('@tauri-apps/plugin-clipboard-manager');
      await writeText(text, { label: 'Kuberniva CLI output' });
    } catch {
      await navigator.clipboard.writeText(text).catch(() => undefined);
    }
    notify('CLI output copied.');
  }

  async function stopCliRun(runId: string | null) {
    if (!runId || !('__TAURI_INTERNALS__' in window)) return;
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('cancel_cluster_command', { runId }).catch(() => undefined);
  }

  async function runCliCommand(tabId: string, text: string) {
    const command = text.trim();
    const tab = cliTabs.find((entry) => entry.id === tabId);
    if (!tab) return;
    if (!command) {
      notify('Enter a command, for example: kubectl get pods or helm list');
      return;
    }
    if (tab.runId) {
      notify('A command is still running here. Stop it with Ctrl+C, or open another terminal.');
      return;
    }
    if (command === 'clear') {
      cliTabs = updateCliTab(cliTabs, tabId, { lines: [], draft: '' });
      return;
    }
    const cliNamespace = singleNamespace(namespace);
    const runId = crypto.randomUUID();
    rememberCliCommand(command);
    cliTabs = appendRunOutput(
      updateCliTab(cliTabs, tabId, { runId, startedAt: Date.now(), draft: '', lastCommand: command }),
      runId,
      [{ stream: 'prompt', text: `${cliNamespace ? `${activeCluster}/${cliNamespace}` : activeCluster} $ ${command}` }],
    );
    const request = { kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, context: activeCluster, namespace: cliNamespace || null, command, shell: true };
    try {
      await setupCliListeners();
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke<string>('start_cluster_command', { runId, request });
      // Closed while the command was starting: nothing would show or stop it any more.
      if (!cliTabs.some((entry) => entry.id === tabId)) void stopCliRun(runId);
    } catch (error) {
      cliTabs = appendRunOutput(cliTabs, runId, [{ stream: 'stderr', text: String(error) }], true);
    }
  }

  async function navigateTo(view: View) {
    // Detail workflows belong to their view, while the independent API
    // navigator stays open until the user explicitly closes it.
    cancelPendingLiveRefresh();
    clearResourceObjectSelection();
    clusterPickerOpen = false;
    namespaceOpen = false;
    commandOpen = false;
    commandQuery = '';
    if (view !== 'Logs') closeLogs();
    closeEditor();
    closeYamlEditor();
    selectedResource = null;
    relatedPods = null;
    relatedObject = null;
    areaHome = '';
    activeView = view;
    if (view === 'Workloads' || view === 'Resources') {
      liveDataStatus = 'loading';
      liveDataStatusMessage = 'Waiting for live data';
    }
    if (!liveFeedKindForView(view)) stopLiveFeed();
    const liveFeeds = '__TAURI_INTERNALS__' in window;
    if (view === 'Overview' && activeClusterId) {
      stopLiveObjectRefresh();
      if (liveFeeds) {
        if (!clusterOverview) loadingOverview = true;
        void syncLiveFeed();
      } else {
        void loadClusterOverview();
        startOverviewRefresh();
      }
      return;
    }
    stopOverviewRefresh();
    if (view === 'Events' && activeClusterId) {
      stopLiveObjectRefresh();
      if (liveFeeds) {
        if (!clusterEvents.length || eventsClusterId !== activeClusterId) loadingEvents = true;
        void syncLiveFeed();
      } else {
        void loadClusterEvents();
      }
      return;
    }
    if (view === 'Argo CD') {
      stopLiveObjectRefresh();
      void loadArgoApps(true).then(() => syncLiveFeed());
      return;
    }
    if (view === 'Helm') {
      stopLiveObjectRefresh();
      void loadHelmReleases(true);
      return;
    }
    if (view === 'Topology') {
      stopLiveObjectRefresh();
      void loadTopology(true);
      startTopologyRefresh();
      return;
    }
    if (view === 'OCM') {
      stopLiveObjectRefresh();
      void loadOcm(true).then(() => syncLiveFeed());
      return;
    }
    if (view === 'Resources') {
      startLiveObjectRefresh();
      return;
    }
    if (view !== 'Workloads' || !activeClusterId) {
      stopLiveObjectRefresh();
      return;
    }
    if (loadingWorkloads) return;
    const currentWorkloadResource = workloadResource;
    const preferredResource = (currentWorkloadResource && workloadResources.some((resource) => resourceKey(resource) === resourceKey(currentWorkloadResource)) ? currentWorkloadResource : null)
      || workloadResources.find((resource) => resource.kind === 'Pod' && !resource.group)
      || workloadResources[0];
    if (!preferredResource) return;
    await loadWorkloadResource(preferredResource);
    startLiveObjectRefresh();
  }

  async function loadWorkloadResource(resource: ResourceDescriptor, silent = false) {
    const requestGeneration = ++workloadRequestGeneration;
    const requestClusterId = activeClusterId;
    const requestNamespace = namespace;
    const requestView = activeView;
    const requestResourceKey = resourceKey(resource);
    workloadResource = resource;
    if (!silent) loadingWorkloads = true;
    if (!await mayListResource(resource)) {
      if (requestGeneration === workloadRequestGeneration && requestClusterId === activeClusterId && requestNamespace === namespace) {
        workloadResource = null;
        workloadObjects = [];
        loadingWorkloads = false;
        liveDataStatus = 'loaded';
        liveDataStatusMessage = 'This workload type is not available to the current identity';
      }
      return;
    }
    if (requestGeneration !== workloadRequestGeneration || requestClusterId !== activeClusterId || requestNamespace !== namespace || requestView !== activeView) {
      // An abandoned request must not leave the flag set: navigateTo skips loading while it is.
      if (requestGeneration === workloadRequestGeneration && !silent) loadingWorkloads = false;
      return;
    }
    const cacheKey = resourceObjectCacheKey(requestClusterId, resource, requestNamespace);
    if (!silent && activeView === 'Workloads') {
      liveDataStatus = 'loading';
      liveDataStatusMessage = 'Loading live data';
    }
    const cachedObjects = resourceObjectCache.get(cacheKey);
    if (cachedObjects) {
      workloadObjects = cachedObjects;
      reconcileWorkloadObjectSelection(cachedObjects);
      loadingWorkloads = false;
      if (requestView === 'Workloads') markLiveDataAvailable(resource, requestClusterId, requestNamespace, 'Workloads');
      return;
    }
    if (!silent) workloadObjects = [];
    if (!silent) loadingWorkloads = true;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const snapshot = await invokeRead<ResourceSnapshot>('list_resource_snapshot', {
        request: {
          kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
          context: activeCluster,
          group: resource.group,
          version: resource.version,
          kind: resource.kind,
          plural: resource.plural,
          namespaced: resource.namespaced,
          namespace: requestNamespace,
        },
      });
      const response = snapshot.items;
      if (requestGeneration !== workloadRequestGeneration
        || requestClusterId !== activeClusterId
        || requestNamespace !== namespace
        || requestView !== activeView
        || !workloadResource
        || resourceKey(workloadResource) !== requestResourceKey) return;
      workloadObjects = response;
      resourceObjectCache.set(cacheKey, response);
      resourceSnapshotVersions.set(cacheKey, snapshot.resourceVersion);
      rememberTableColumns(cacheKey, snapshot.columns);
      reconcileWorkloadObjectSelection(response);
      markLiveDataAvailable(resource, requestClusterId, requestNamespace, 'Workloads');
      if (
        editorResource
        && editorObject
        && resourceKey(editorResource) === requestResourceKey
        && !response.some((object) => object.name === editorObject?.name && object.namespace === editorObject?.namespace)
      ) {
        if (!hasPreservedLiveState()) {
          const removedName = editorObject.name;
          closeEditor(false);
          closeYamlEditor();
          notify(resource.kind + ' ' + removedName + ' is no longer present in this namespace');
        } else {
          markLiveDataPaused(`${resource.kind} changed while your workflow is open`);
          markResourceWatchRefreshPending();
        }
      }
    } catch (error) {
      if (requestGeneration === workloadRequestGeneration && requestClusterId === activeClusterId && requestView === activeView) {
        markLiveDataUnavailable(`Could not load ${resource.kind}`, liveRefreshContext(requestClusterId, 'Workloads', resource, requestNamespace));
        notify(`Could not load ${resource.kind}s: ${String(error)}`);
      }
    } finally {
      if (requestGeneration === workloadRequestGeneration && requestClusterId === activeClusterId && requestView === activeView && !silent) loadingWorkloads = false;
      if (requestGeneration === workloadRequestGeneration && requestClusterId === activeClusterId && requestNamespace === namespace && requestView === activeView && workloadResource && resourceKey(workloadResource) === requestResourceKey) {
        flushPendingResourceWatchRefresh();
      }
    }
  }

  async function selectWorkloadResource(resource: ResourceDescriptor) {
    cancelPendingLiveRefresh();
    clearResourceObjectSelection();
    if (activeClusterId && workloadResource) clearLiveDataFreshness(activeClusterId, workloadResource, namespace);
    workloadSearch = '';
    // A resource-type switch starts a fresh workload workspace. Do not leave a
    // Pod/deployment inspector, terminal, or log stream attached to the
    // previous type.
    closeWorkloadLogs();
    closeEditor();
    closeYamlEditor();
    relatedPods = null;
    relatedObject = null;
    await loadWorkloadResource(resource);
    startLiveObjectRefresh();
  }

  type SidebarTypeMenu = 'workload' | 'resource';

  function sidebarTypeMenuId(menu: SidebarTypeMenu) {
    return `sidebar-${menu}-type-options`;
  }

  function sidebarTypeTriggerId(menu: SidebarTypeMenu) {
    return `sidebar-${menu}-type-trigger`;
  }

  function closeSidebarTypeMenus(restoreFocus?: SidebarTypeMenu) {
    sidebarWorkloadMenuOpen = false;
    sidebarResourceMenuOpen = false;
    sidebarResourceSearch = '';
    if (restoreFocus) void tick().then(() => document.getElementById(sidebarTypeTriggerId(restoreFocus))?.focus());
  }

  function closeSidebarTypeMenu(menu: SidebarTypeMenu, restoreFocus = false) {
    if (menu === 'workload') {
      sidebarWorkloadMenuOpen = false;
      if (sidebarResourceMenuOpen) sidebarTypeActivePanel = 'resource';
    } else {
      sidebarResourceMenuOpen = false;
      if (sidebarWorkloadMenuOpen) sidebarTypeActivePanel = 'workload';
    }
    if (restoreFocus) void tick().then(() => document.getElementById(sidebarTypeTriggerId(menu))?.focus());
  }

  async function openSidebarTypeMenu(menu: SidebarTypeMenu, focusLast = false) {
    if (menu === 'workload') sidebarWorkloadMenuOpen = true;
    else sidebarResourceMenuOpen = true;
    sidebarTypeActivePanel = menu;
    await tick();
    const options = Array.from(document.querySelectorAll<HTMLButtonElement>(`#${sidebarTypeMenuId(menu)} [role="option"]`));
    if (!options.length) return;
    const selected = options.find((option) => option.getAttribute('aria-selected') === 'true');
    (focusLast ? options.at(-1) : selected || options[0])?.focus();
  }

  function activateSidebarTypeSection(menu: SidebarTypeMenu) {
    if (menu === 'resource' && customApiWorkspace) {
      void openResourceWorkspace(false);
      return;
    }
    const isOpen = menu === 'workload' ? sidebarWorkloadMenuOpen : sidebarResourceMenuOpen;
    const targetView: View = menu === 'workload' ? 'Workloads' : 'Resources';
    if (activeView === targetView) {
      if (menu === 'workload') {
        sidebarWorkloadMenuOpen = !isOpen;
        if (!sidebarWorkloadMenuOpen && sidebarResourceMenuOpen) sidebarTypeActivePanel = 'resource';
      } else {
        sidebarResourceMenuOpen = !isOpen;
        if (!sidebarResourceMenuOpen && sidebarWorkloadMenuOpen) sidebarTypeActivePanel = 'workload';
      }
      if (!isOpen) sidebarTypeActivePanel = menu;
      return;
    }
    void navigateTo(targetView).then(() => {
      if (menu === 'workload') sidebarWorkloadMenuOpen = true;
      else sidebarResourceMenuOpen = true;
    });
    if (menu === 'workload') sidebarWorkloadMenuOpen = true;
    else sidebarResourceMenuOpen = true;
    sidebarTypeActivePanel = menu;
  }

  async function openResourceWorkspace(custom: boolean) {
    const category: ResourceCategory | 'All resources' = custom ? 'Custom Resources' : 'All resources';
    selectedCategory = category;
    sidebarResourceCategory = category;
    sidebarResourceSearch = '';
    sidebarResourceMenuOpen = true;
    sidebarTypeActivePanel = 'resource';
    await navigateTo('Resources');
    const firstResource = (custom ? customApiResources : resourceWorkspaceResources)
      .slice()
      .sort((left, right) => left.kind.localeCompare(right.kind))[0];
    if (firstResource) await openResource(firstResource);
  }

  function handleSidebarTypeTriggerKeydown(event: KeyboardEvent, menu: SidebarTypeMenu) {
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    event.preventDefault();
    void openSidebarTypeMenu(menu, event.key === 'ArrowUp');
  }

  function handleSidebarTypeMenuKeydown(event: KeyboardEvent, menu: SidebarTypeMenu) {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      closeSidebarTypeMenu(menu, true);
      return;
    }
    const options = Array.from(document.querySelectorAll<HTMLButtonElement>(`#${sidebarTypeMenuId(menu)} [role="option"]`));
    if (!options.length) return;
    const current = event.target instanceof Element ? event.target.closest<HTMLButtonElement>('[role="option"]') : null;
    const currentIndex = current ? options.indexOf(current) : -1;
    let nextIndex: number | null = null;
    if (event.key === 'ArrowDown') nextIndex = currentIndex < 0 ? 0 : (currentIndex + 1) % options.length;
    else if (event.key === 'ArrowUp') nextIndex = currentIndex < 0 ? options.length - 1 : (currentIndex - 1 + options.length) % options.length;
    else if (current && event.key === 'Home') nextIndex = 0;
    else if (current && event.key === 'End') nextIndex = options.length - 1;
    if (nextIndex === null) return;
    event.preventDefault();
    options[nextIndex]?.focus();
  }

  async function selectSidebarResourceType(resource: ResourceDescriptor) {
    selectedCategory = resource.category;
    sidebarResourceCategory = resource.category;
    sidebarTypeActivePanel = 'resource';
    await navigateTo('Resources');
    await openResource(resource);
    sidebarResourceMenuOpen = true;
  }

  async function selectSidebarWorkloadType(resource: ResourceDescriptor) {
    sidebarTypeActivePanel = 'workload';
    if (activeView !== 'Workloads') {
      workloadResource = resource;
      await navigateTo('Workloads');
      sidebarWorkloadMenuOpen = true;
      return;
    }
    await selectWorkloadResource(resource);
    sidebarWorkloadMenuOpen = true;
  }

  function objectNamespace(object: ResourceObject) {
    return object.namespace || singleNamespace(namespace);
  }

  // Everyday kinds lead their section; everything else follows alphabetically.
  const commonResourceKinds = ['ConfigMap', 'Secret', 'Service', 'Ingress', 'PersistentVolumeClaim', 'ServiceAccount', 'Role', 'RoleBinding', 'NetworkPolicy', 'Gateway', 'HTTPRoute', 'StorageClass', 'PersistentVolume', 'Namespace', 'Node'];
  const recentResourcesStorageKey = 'kuberniva.recent-resources.v1';

  type WorkloadColumnKey = 'name' | 'namespace' | 'node' | 'status' | 'ready' | 'restarts' | 'cpu' | 'memory' | 'age' | `cell:${number}`;

  // Each fact gets its own aligned column; namespace appears only when it varies (all
  // namespaces). With details open (focus mode) the list narrows to name and status.
  /** Columns follow the list's width: compact beside open details, a middle tier when dragged wider, then everything. */
  function buildWorkloadColumns(pod: boolean, allNamespaces: boolean, density: 'compact' | 'medium' | 'full', server: { name: string; index: number }[] = [], widths: Record<string, number> = {}, dragging = false) {
    return columnTracks(buildWorkloadColumnsAuto(pod, allNamespaces, density, server), widths, dragging);
  }

  function buildWorkloadColumnsAuto(pod: boolean, allNamespaces: boolean, density: 'compact' | 'medium' | 'full', server: { name: string; index: number }[]) {
    const columns: { key: WorkloadColumnKey; label: string; width: string }[] = [{ key: 'name', label: 'Name', width: 'minmax(130px, 2fr)' }];
    if (!pod && server.length) {
      // Deployments, StatefulSets, Jobs…: the server's own columns (Ready, Up-to-date, Completions…).
      const shown = density === 'compact' ? server.slice(0, 1) : density === 'medium' ? server.slice(0, 3) : server;
      if (density !== 'full') columns[0].width = 'minmax(0, 1fr)';
      if (allNamespaces && density === 'full') columns.push({ key: 'namespace', label: 'Namespace', width: 'minmax(90px, .7fr)' });
      for (const column of shown) columns.push({ key: `cell:${column.index}`, label: column.name, width: 'minmax(72px, .7fr)' });
      if (density !== 'compact') columns.push({ key: 'age', label: 'Age', width: '44px' });
      return columns;
    }
    if (density === 'compact') return [{ key: 'name', label: 'Name', width: 'minmax(0, 1fr)' }, { key: 'status', label: 'Status', width: '88px' }] as typeof columns;
    if (density === 'medium') {
      columns[0].width = 'minmax(0, 1fr)';
      columns.push({ key: 'status', label: 'Status', width: '92px' });
      if (pod) columns.push({ key: 'ready', label: 'Ready', width: '52px' }, { key: 'restarts', label: 'Restarts', width: '64px' });
      columns.push({ key: 'age', label: 'Age', width: '44px' });
      return columns;
    }
    if (allNamespaces) columns.push({ key: 'namespace', label: 'Namespace', width: 'minmax(90px, .7fr)' });
    if (pod) columns.push({ key: 'node', label: 'Node', width: 'minmax(80px, 1.1fr)' });
    columns.push({ key: 'status', label: 'Status', width: 'minmax(84px, .5fr)' });
    if (pod) {
      columns.push({ key: 'ready', label: 'Ready', width: 'minmax(48px, .3fr)' }, { key: 'restarts', label: 'Restarts', width: 'minmax(58px, .35fr)' });
      columns.push({ key: 'cpu', label: 'CPU', width: 'minmax(64px, .45fr)' }, { key: 'memory', label: 'Memory', width: 'minmax(64px, .45fr)' });
    }
    columns.push({ key: 'age', label: 'Age', width: 'minmax(44px, .3fr)' });
    return columns;
  }

  const shortKindLabels: Record<string, string> = { HorizontalPodAutoscaler: 'HPAs', ReplicationController: 'RCs', PodDisruptionBudget: 'PDBs' };

  function kindTabLabel(resource: ResourceDescriptor) {
    return shortKindLabels[resource.kind] || kindLabel(resource);
  }

  // Cluster tiles: a stable color and monogram per cluster, plus an environment tag
  // inferred from its name, make similar context names easy to tell apart.
  function clusterHue(name: string) {
    let hash = 0;
    for (const character of name) hash = (hash * 31 + character.charCodeAt(0)) >>> 0;
    return hash % 360;
  }

  function clusterMonogram(name: string) {
    const words = name.split(/[^a-zA-Z0-9]+/).filter(Boolean);
    return (words.length > 1 ? `${words[0][0]}${words[1][0]}` : (words[0] || 'K').slice(0, 2)).toUpperCase();
  }

  function clusterEnvironment(name: string): { label: string; tone: string } | null {
    const lower = name.toLowerCase();
    if (/(^|[^a-z])(prod|production|prd)([^a-z]|$)/.test(lower)) return { label: 'Production', tone: 'prod' };
    if (/(^|[^a-z])(stag|staging|stg|uat|preprod)([^a-z]|$)/.test(lower)) return { label: 'Staging', tone: 'staging' };
    if (/(^|[^a-z])(test|qa|tst)([^a-z]|$)/.test(lower)) return { label: 'Test', tone: 'test' };
    if (/(^|[^a-z])(dev|development|sandbox|local|kind|minikube)([^a-z]|$)/.test(lower)) return { label: 'Dev', tone: 'dev' };
    return null;
  }

  function cellText(value?: string) {
    return !value || value === '<none>' || value === '<unset>' ? '—' : value;
  }

  function usageTone(percent?: number) {
    if (percent === undefined) return 'none';
    return percent >= 85 ? 'high' : percent >= 70 ? 'warn' : 'ok';
  }

  // One headline status per node: not ready > pressure > cordoned > ready.
  function nodeStatus(node: NodeOverview): { label: string; tone: 'ok' | 'warn' | 'bad' } {
    if (!node.ready) return { label: 'Not ready', tone: 'bad' };
    const pressure = node.conditions.find((condition) => condition.type.endsWith('Pressure') && condition.status === 'True');
    if (pressure) return { label: pressure.type.replace('Pressure', ' pressure'), tone: 'warn' };
    if (node.unschedulable) return { label: 'Cordoned', tone: 'warn' };
    return { label: 'Ready', tone: 'ok' };
  }

  // Events about the same object read better together; objects with warnings come first.
  function groupEventsByObject(events: ClusterEvent[]) {
    const groups = new Map<string, { key: string; kind: string; name: string; namespace: string; events: ClusterEvent[]; warnings: number; latest: number }>();
    for (const event of events) {
      const key = `${event.involvedKind || 'Cluster'}\u0000${event.namespace || ''}\u0000${event.involvedName || ''}`;
      const group = groups.get(key) || { key, kind: event.involvedKind || 'Cluster', name: event.involvedName || 'cluster', namespace: event.namespace || '', events: [], warnings: 0, latest: 0 };
      group.events.push(event);
      if (event.eventType === 'Warning') group.warnings += 1;
      group.latest = Math.max(group.latest, new Date(event.lastObserved || event.firstObserved || 0).getTime());
      groups.set(key, group);
    }
    return [...groups.values()].sort((left, right) => Number(right.warnings > 0) - Number(left.warnings > 0) || right.latest - left.latest);
  }

  function eventAge(event: ClusterEvent) {
    const stamp = event.lastObserved || event.firstObserved;
    return stamp ? resourceAge(stamp) : '—';
  }

  function kindLabel(resource: ResourceDescriptor) {
    const kind = resource.kind;
    if (resource.plural.toLowerCase() === kind.toLowerCase()) return kind;
    if (/(s|x|ch|sh)$/i.test(kind)) return `${kind}es`;
    if (/[^aeiou]y$/i.test(kind)) return `${kind.slice(0, -1)}ies`;
    return `${kind}s`;
  }

  function sortResourcesForBrowsing(resources: ResourceDescriptor[]) {
    const rank = (resource: ResourceDescriptor) => {
      const index = commonResourceKinds.indexOf(resource.kind);
      return index === -1 ? commonResourceKinds.length : index;
    };
    return [...resources].sort((left, right) => rank(left) - rank(right) || left.kind.localeCompare(right.kind));
  }

  function buildResourceDirectory(resources: ResourceDescriptor[], search: string, custom: boolean) {
    const query = search.trim().toLowerCase();
    const matches = query
      ? resources.filter((resource) => [resource.kind, resource.plural, resource.group, resource.apiVersion].some((value) => value.toLowerCase().includes(query)))
      : resources;
    const sections = new Map<string, ResourceDescriptor[]>();
    for (const resource of matches) {
      // Custom resources read best by owning API group; built-ins by operational area.
      const section = custom ? resource.group || 'core' : resource.category;
      sections.set(section, [...(sections.get(section) || []), resource]);
    }
    const order = custom ? [...sections.keys()].sort() : resourceTreeCategories.filter((category) => sections.has(category));
    return order.map((title) => ({ title, resources: sortResourcesForBrowsing(sections.get(title) || []) }));
  }

  function loadRecentResourceKeys() {
    try {
      const parsed = JSON.parse(window.localStorage.getItem(recentResourcesStorageKey) || '[]');
      return Array.isArray(parsed) ? parsed.filter((key): key is string => typeof key === 'string').slice(0, 12) : [];
    } catch {
      return [];
    }
  }

  function rememberRecentResource(resource: ResourceDescriptor) {
    const key = resourceKey(resource);
    recentResourceKeys = [key, ...recentResourceKeys.filter((candidate) => candidate !== key)].slice(0, 12);
    try {
      window.localStorage.setItem(recentResourcesStorageKey, JSON.stringify(recentResourceKeys));
    } catch {
      // Recent types are a convenience only.
    }
  }

  type TreeSection = { title: string; resources: ResourceDescriptor[] };

  const sidebarAreaIcons: Record<string, typeof Database> = {
    Configuration: SlidersHorizontal,
    Network: Network,
    'Gateway APIs': Globe,
    Storage: HardDrive,
    'Access Control': Shield,
    'Admission Policies': ShieldCheck,
    Cluster: Server,
  };

  function currentSidebarType(view: View, selected: ResourceDescriptor | null, workload: ResourceDescriptor | null) {
    return view === 'Resources' ? selected : view === 'Workloads' ? workload : null;
  }

  /** Links, search, and history can land on any type; the sidebar opens the area it is in. */
  function followSidebarArea(type: ResourceDescriptor | null) {
    const key = type ? resourceKey(type) : '';
    if (key === sidebarFollowKey) return;
    sidebarFollowKey = key;
    if (type) sidebarOpenArea = type.category;
    if (type?.group === ESO_GROUP) esoNavOpen = true;
  }

  /** Opens an area without choosing a type for you, or folds it when nothing in it is chosen. */
  async function openSidebarArea(title: string) {
    if (areaPage === title || (title === 'Custom Resources' && customApiWorkspace && !selectedResource)) {
      sidebarOpenArea = sidebarOpenArea === title ? '' : title;
      return;
    }
    if (title === 'Custom Resources') await openResourcesHome(true);
    else await openAreaPage(title);
  }

  /** Empty sidebar space moves the window; its scrollbar must still scroll. */
  function keepSidebarScrollbar(event: MouseEvent) {
    const nav = event.currentTarget as HTMLElement;
    if (event.target === nav && nav.scrollHeight > nav.clientHeight && event.clientX > nav.getBoundingClientRect().right - 14) event.stopPropagation();
  }

  async function openAreaPage(title: string) {
    const opening = activeView === 'Resources' ? null : navigateTo('Resources');
    selectedCategory = title === 'Workloads' ? 'All resources' : title === ESO_AREA ? 'Configuration' : title as ResourceCategory;
    sidebarResourceCategory = selectedCategory;
    showResourceDirectory();
    areaHome = title;
    sidebarOpenArea = title === ESO_AREA ? 'Configuration' : title;
    if (title === ESO_AREA) esoNavOpen = true;
    await opening;
  }

  async function openSidebarType(resource: ResourceDescriptor) {
    if (resource.category !== 'Workloads') return openTreeResource(resource);
    if (activeView === 'Workloads') return selectWorkloadResource(resource);
    workloadResource = resource;
    await navigateTo('Workloads');
  }

  async function openResourcesHome(custom: boolean) {
    const category: ResourceCategory | 'All resources' = custom ? 'Custom Resources' : 'All resources';
    sidebarOpenArea = custom ? 'Custom Resources' : '';
    if (activeView !== 'Resources') await navigateTo('Resources');
    selectedCategory = category;
    sidebarResourceCategory = category;
    resourceDirectorySearch = '';
    showResourceDirectory();
  }

  async function openTreeResource(resource: ResourceDescriptor) {
    if (activeView !== 'Resources') await navigateTo('Resources');
    await openDirectoryResource(resource);
  }

  async function openDirectoryResource(resource: ResourceDescriptor) {
    selectedCategory = resource.category;
    sidebarResourceCategory = resource.category;
    await openResource(resource);
  }

  function showResourceDirectory() {
    resourceRequestGeneration += 1;
    stopLiveObjectRefresh();
    clearResourceObjectSelection();
    closeEditor();
    closeYamlEditor();
    selectedResource = null;
    areaHome = '';
    resourceObjects = [];
    loadingObjects = false;
  }

  function resourceKey(resource: ResourceDescriptor) {
    return `${resource.group}\u0000${resource.version}\u0000${resource.plural}`;
  }

  function resourceIcon(resource: ResourceDescriptor) {
    if (resource.kind === 'Secret') return KeyRound;
    if (resource.category === 'Configuration') return FileText;
    if (resource.category === 'Access Control') return Shield;
    if (resource.category === 'Admission Policies') return ShieldCheck;
    if (resource.category === 'Network' || resource.category === 'Gateway APIs') return Network;
    if (resource.category === 'Storage') return HardDrive;
    if (resource.category === 'Cluster') return Server;
    if (resource.category === 'Custom Resources') return Blocks;
    return resource.kind === 'Pod' ? Container : Boxes;
  }

  function permissionNamespace(resource: ResourceDescriptor, object?: ResourceObject | null) {
    if (!resource.namespaced) return undefined;
    return object?.namespace || (namespace === 'all namespaces' ? undefined : namespace);
  }

  function accessReviewKey(check: Omit<AccessReviewCheck, 'key'>) {
    return [
      activeClusterId,
      activeKubeconfigPath || kubeconfigPath,
      activeCluster,
      check.group,
      check.version,
      check.resource,
      check.subresource || '',
      check.verb,
      check.namespace || '',
      check.name || '',
    ].join('\u0000');
  }

  function resourceAccessCheck(resource: ResourceDescriptor, verb: string, object?: ResourceObject | null): AccessReviewCheck {
    const check = {
      group: resource.group,
      version: resource.version,
      resource: resource.plural,
      verb,
      namespace: permissionNamespace(resource, object),
      name: object?.name,
    };
    return { key: accessReviewKey(check), ...check };
  }

  function podSubresourceAccessCheck(verb: 'get' | 'create', subresource: 'log' | 'exec', object?: ResourceObject | null): AccessReviewCheck {
    const check = {
      group: '',
      version: 'v1',
      resource: 'pods',
      verb,
      namespace: object?.namespace || (namespace === 'all namespaces' ? undefined : namespace),
      name: object?.name,
      subresource,
    };
    return { key: accessReviewKey(check), ...check };
  }

  function accessDecision(check: AccessReviewCheck, decisions: Record<string, AccessReviewDecision>) {
    const direct = decisions[check.key];
    if (direct || !check.name) return direct;
    const generic = { ...check, name: undefined };
    generic.key = accessReviewKey(generic);
    return decisions[generic.key];
  }

  function accessAllowed(check: AccessReviewCheck, decisions: Record<string, AccessReviewDecision>) {
    return accessDecision(check, decisions)?.allowed === true;
  }

  function resourcePermissionSet(resource: ResourceDescriptor | null, object: ResourceObject | null, decisions: Record<string, AccessReviewDecision>): ResourcePermissionSet {
    if (!resource) return { resolved: false, canList: false, canWatch: false, canGet: false, canCreate: false, canUpdate: false, canPatch: false, canDelete: false, canViewLogs: false, canExec: false };
    const checks = {
      list: resourceAccessCheck(resource, 'list'),
      watch: resourceAccessCheck(resource, 'watch'),
      get: resourceAccessCheck(resource, 'get', object),
      create: resourceAccessCheck(resource, 'create'),
      update: resourceAccessCheck(resource, 'update', object),
      patch: resourceAccessCheck(resource, 'patch', object),
      delete: resourceAccessCheck(resource, 'delete', object),
      logs: podSubresourceAccessCheck('get', 'log', resource.kind === 'Pod' ? object : null),
      exec: podSubresourceAccessCheck('create', 'exec', resource.kind === 'Pod' ? object : null),
    };
    return {
      resolved: Boolean(accessDecision(checks.get, decisions) || accessDecision(checks.list, decisions)),
      canList: accessAllowed(checks.list, decisions),
      canWatch: accessAllowed(checks.watch, decisions),
      canGet: accessAllowed(checks.get, decisions),
      canCreate: accessAllowed(checks.create, decisions),
      canUpdate: accessAllowed(checks.update, decisions),
      canPatch: accessAllowed(checks.patch, decisions),
      canDelete: accessAllowed(checks.delete, decisions),
      canViewLogs: accessAllowed(checks.logs, decisions),
      canExec: accessAllowed(checks.exec, decisions),
    };
  }

  function resourceVisibleForCurrentScope(resource: ResourceDescriptor, decisions: Record<string, AccessReviewDecision>, ready: boolean) {
    if (!ready) return true;
    const decision = decisions[resourceAccessCheck(resource, 'list').key];
    if (!decision || decision.evaluationError) return true;
    return decision.allowed;
  }

  async function reviewAccess(checks: AccessReviewCheck[], force = false) {
    const uniqueChecks = [...new Map(checks.map((check) => [check.key, check])).values()];
    const askedChecks = force ? uniqueChecks : uniqueChecks.filter((check) => !accessDecisions[check.key]);
    if (!askedChecks.length || !activeClusterId) return accessDecisions;
    if (!('__TAURI_INTERNALS__' in window) && !visualQaRecoveryEnabled) return accessDecisions;
    const requestClusterId = activeClusterId;
    const requestNamespace = namespace;
    permissionRequestsInFlight += 1;
    loadingPermissions = true;
    permissionError = '';
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const review = async (pendingChecks: AccessReviewCheck[]) => (await Promise.all(
        Array.from({ length: Math.ceil(pendingChecks.length / 200) }, (_, chunkIndex) => pendingChecks.slice(chunkIndex * 200, (chunkIndex + 1) * 200))
          .map((checks) => invokeRead<AccessReviewDecision[]>('check_resource_permissions', {
            request: {
              kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
              context: activeCluster,
              checks,
            },
          })),
      )).flat();
      // Kubernetes answers for one namespace or for all. For several, whole-cluster access
      // settles it in one question; only the rest are asked namespace by namespace.
      const spansNamespaces = (check: AccessReviewCheck) => namespaceNames(check.namespace || '').length > 1;
      const wide = askedChecks.filter(spansNamespaces);
      const response = await review([...askedChecks.filter((check) => !spansNamespaces(check)), ...wide.map((check) => ({ ...check, namespace: undefined }))]);
      const answered = new Map(response.map((decision) => [decision.key, decision]));
      const split = wide.filter((check) => !answered.get(check.key)?.allowed)
        .map((check) => ({ key: check.key, parts: namespaceNames(check.namespace || '').map((name) => ({ ...check, namespace: name, key: `${check.key}\u0000${name}` })) }));
      if (split.length) {
        const byKey = new Map((await review(split.flatMap(({ parts }) => parts))).map((decision) => [decision.key, decision]));
        for (const { key, parts } of split) answered.set(key, combineAccess(key, parts.map((part) => ({ namespace: part.namespace, decision: byKey.get(part.key) }))));
      }
      const merged = { ...accessDecisions };
      answered.forEach((decision) => (merged[decision.key] = decision));
      accessDecisions = merged;
      return merged;
    } catch (error) {
      if (requestClusterId === activeClusterId && requestNamespace === namespace) permissionError = String(error);
      return accessDecisions;
    } finally {
      permissionRequestsInFlight = Math.max(0, permissionRequestsInFlight - 1);
      loadingPermissions = permissionRequestsInFlight > 0;
    }
  }

  async function loadCatalogPermissions(force = false) {
    if (!activeClusterId || !catalog.resources.length) return;
    const clusterId = activeClusterId;
    const requestedNamespace = namespace;
    catalogPermissionsReady = false;
    await reviewAccess(catalog.resources.map((resource) => resourceAccessCheck(resource, 'list')), force);
    if (clusterId !== activeClusterId || requestedNamespace !== namespace) return;
    catalogPermissionsReady = true;
    if (selectedResource && !resourceVisibleForCurrentScope(selectedResource, accessDecisions, true)) {
      selectedResource = null;
      resourceObjects = [];
      clearResourceObjectSelection();
      closeEditor();
      closeYamlEditor();
    }
    if (workloadResource && !resourceVisibleForCurrentScope(workloadResource, accessDecisions, true)) {
      workloadResource = null;
      workloadObjects = [];
      clearWorkloadObjectSelection();
      closeWorkloadLogs();
      closeEditor();
    }
  }

  async function loadResourcePermissions(resource: ResourceDescriptor, object?: ResourceObject | null, force = false) {
    const checks = ['list', 'watch', 'get', 'create', 'update', 'patch', 'delete']
      .map((verb) => resourceAccessCheck(resource, verb, object));
    if (resource.category === 'Workloads') {
      checks.push(podSubresourceAccessCheck('get', 'log', resource.kind === 'Pod' ? object : null));
      checks.push(podSubresourceAccessCheck('create', 'exec', resource.kind === 'Pod' ? object : null));
    }
    return reviewAccess(checks, force);
  }

  async function mayListResource(resource: ResourceDescriptor) {
    const decisions = await loadResourcePermissions(resource);
    const decision = decisions[resourceAccessCheck(resource, 'list').key];
    if (!decision || decision.evaluationError) return true;
    if (decision.allowed) return true;
    catalogPermissionsReady = true;
    notify(`Your current Kubernetes identity cannot list ${resource.kind} in ${permissionNamespace(resource) || 'all namespaces'}.${decision.reason?.startsWith('Not allowed in ') ? ` ${decision.reason}.` : ''}`);
    return false;
  }

  async function mayGetResource(resource: ResourceDescriptor, object: ResourceObject) {
    const decisions = await loadResourcePermissions(resource, object);
    const decision = decisions[resourceAccessCheck(resource, 'get', object).key];
    if (!decision || decision.evaluationError) return true;
    if (decision.allowed) return true;
    notify(`Your current Kubernetes identity cannot open ${resource.kind} ${object.name}.`);
    return false;
  }

  async function mayUsePodSubresource(verb: 'get' | 'create', subresource: 'log' | 'exec', pod: ResourceObject) {
    const check = podSubresourceAccessCheck(verb, subresource, pod);
    const decisions = await reviewAccess([check]);
    const decision = decisions[check.key];
    if (decision?.allowed) return true;
    notify(`Your current Kubernetes identity cannot ${subresource === 'log' ? 'read logs from' : 'open a terminal in'} Pod ${pod.name}.`);
    return false;
  }

  function invalidateCurrentAccessDecisions() {
    const prefix = `${activeClusterId}\u0000`;
    accessDecisions = Object.fromEntries(Object.entries(accessDecisions).filter(([key]) => !key.startsWith(prefix)));
    catalogPermissionsReady = false;
    permissionError = '';
    permissionRequestsInFlight = 0;
    loadingPermissions = false;
  }

  function permissionFailure(error: unknown) {
    const message = String(error);
    return /forbidden|authorization|not allow|permission/i.test(message);
  }

  function refreshPermissionsAfterFailure(error: unknown, resource?: ResourceDescriptor | null, object?: ResourceObject | null) {
    if (!permissionFailure(error)) return;
    invalidateCurrentAccessDecisions();
    void loadCatalogPermissions(true);
    if (resource) void loadResourcePermissions(resource, object, true);
  }

  function seedVisualQaPermissions(resources: ResourceDescriptor[], readOnly = false) {
    const decisions: Record<string, AccessReviewDecision> = {};
    resources.forEach((resource) => {
      ['list', 'watch', 'get', 'create', 'update', 'patch', 'delete'].forEach((verb) => {
        const check = resourceAccessCheck(resource, verb);
        const allowed = readOnly ? ['list', 'watch', 'get'].includes(verb) : true;
        decisions[check.key] = { key: check.key, allowed, denied: !allowed, reason: allowed ? 'Visual QA permission granted' : 'Visual QA read-only profile' };
      });
    });
    const podResource = resources.find((resource) => resource.kind === 'Pod');
    if (podResource) {
      const logCheck = podSubresourceAccessCheck('get', 'log');
      const execCheck = podSubresourceAccessCheck('create', 'exec');
      decisions[logCheck.key] = { key: logCheck.key, allowed: true, denied: false };
      decisions[execCheck.key] = { key: execCheck.key, allowed: !readOnly, denied: readOnly };
    }
    accessDecisions = decisions;
    catalogPermissionsReady = true;
  }

  function resourceSearchText(resource: ResourceDescriptor) {
    return `${resource.kind} ${resource.plural} ${resource.group} ${resource.version} ${resource.apiVersion} ${resource.category}`.toLowerCase();
  }

  function buildGlobalSearchResults(
    query: string,
    resources: ResourceDescriptor[],
    currentResource: ResourceDescriptor | null,
    currentObjects: ResourceObject[],
    currentWorkloadResource: ResourceDescriptor | null,
    currentWorkloadObjects: ResourceObject[],
  ): GlobalSearchResult[] {
    const normalized = query.trim().toLowerCase();
    if (!normalized) return [];
    const results: GlobalSearchResult[] = [];
    for (const resource of resources) {
      if (!resourceSearchText(resource).includes(normalized)) continue;
      results.push({
        type: 'resource',
        resource,
        title: resource.kind,
        detail: `${resource.apiVersion} · ${resource.category}${resource.namespaced ? ' · namespaced' : ' · cluster-wide'}`,
      });
    }
    const objectCandidates: Array<{ resource: ResourceDescriptor; object: ResourceObject }> = [];
    if (currentResource) currentObjects.forEach((object) => objectCandidates.push({ resource: currentResource!, object }));
    if (currentWorkloadResource) currentWorkloadObjects.forEach((object) => objectCandidates.push({ resource: currentWorkloadResource!, object }));
    const seenObjects = new Set<string>();
    for (const { resource, object } of objectCandidates) {
      const key = `${resourceKey(resource)}\u0000${object.namespace || ''}\u0000${object.name}`;
      if (seenObjects.has(key)) continue;
      seenObjects.add(key);
      const objectText = `${object.name} ${object.namespace || ''} ${resource.kind} ${resource.apiVersion}`.toLowerCase();
      if (!objectText.includes(normalized)) continue;
      results.push({
        type: 'object',
        resource,
        object,
        title: object.name,
        detail: `${resource.kind} · ${object.namespace || 'cluster-scoped'} · ${resource.apiVersion}`,
      });
    }
    return results
      .sort((left, right) => {
        const leftExact = left.title.toLowerCase() === normalized ? 0 : 1;
        const rightExact = right.title.toLowerCase() === normalized ? 0 : 1;
        return leftExact - rightExact || left.title.localeCompare(right.title);
      })
      .slice(0, 28);
  }

  function decodeSecret(value: string) {
    try {
      const bytes = Uint8Array.from(atob(value), (character) => character.charCodeAt(0));
      return new TextDecoder().decode(bytes);
    } catch {
      return value;
    }
  }

  function isBase64(value: string) {
    return /^[A-Za-z0-9+/]*={0,2}$/.test(value) && value.length % 4 === 0;
  }

  function encodeSecret(value: string) {
    const bytes = new TextEncoder().encode(value);
    let binary = '';
    bytes.forEach((byte) => (binary += String.fromCharCode(byte)));
    return btoa(binary);
  }

  function updateEditorEntryKey(index: number, key: string) {
    editorEntries = editorEntries.map((entry, entryIndex) => entryIndex === index ? { ...entry, key } : entry);
  }

  function updateEditorEntryValue(index: number, value: string) {
    editorEntries = editorEntries.map((entry, entryIndex) => entryIndex === index
      ? { ...entry, value: editorResource?.kind === 'Secret' && revealSecret ? encodeSecret(value) : value }
      : entry,
    );
  }

  function editorEntryDisplayValue(entry: EditorEntry, showDecoded = revealSecret) {
    return editorResource?.kind === 'Secret' && showDecoded ? decodeSecret(entry.value) : entry.value;
  }

  function editorEntryFormat(entry: EditorEntry, showDecoded = revealSecret) {
    const key = entry.key.toLowerCase();
    const value = editorEntryDisplayValue(entry, showDecoded).trim();
    if (/\.(crt|pem|cer|key)$/.test(key)) return { short: 'CRT', label: 'Certificate', tone: 'certificate' };
    if (editorResource?.kind === 'Secret' && !showDecoded) return { short: 'B64', label: 'Base64', tone: 'base64' };
    if (/\.json$/.test(key) || ((value.startsWith('{') || value.startsWith('[')) && value.endsWith(value.startsWith('{') ? '}' : ']'))) return { short: 'JSN', label: 'JSON', tone: 'json' };
    if (/\.(yaml|yml)$/.test(key) || (/^[\w.-]+:\s/m.test(value) && value.includes('\n'))) return { short: 'YML', label: 'YAML', tone: 'yaml' };
    const environmentLines = value.split('\n').filter(Boolean);
    if (environmentLines.length && environmentLines.every((line) => /^[A-Za-z_][A-Za-z0-9_]*=/.test(line))) return { short: 'ENV', label: 'Environment', tone: 'environment' };
    return { short: 'TXT', label: 'Plain text', tone: 'text' };
  }

  function editorEntryPreview(entry: EditorEntry, showDecoded = revealSecret) {
    const value = editorEntryDisplayValue(entry, showDecoded).replace(/\s+/g, ' ').trim();
    return value.length > 110 ? `${value.slice(0, 107)}…` : value || 'Empty value';
  }

  function toggleEditorEntry(index: number) {
    expandedEditorEntryIndex = expandedEditorEntryIndex === index ? -1 : index;
  }

  function addEditorEntry() {
    const value = editorResource?.kind === 'Secret' && revealSecret ? encodeSecret('') : '';
    editorEntrySearch = '';
    editorEntries = [...editorEntries, { key: 'new-key', value }];
    expandedEditorEntryIndex = editorEntries.length - 1;
  }

  function removeEditorEntry(index: number) {
    editorEntries = editorEntries.filter((_, entryIndex) => entryIndex !== index);
    if (!editorEntries.length) expandedEditorEntryIndex = -1;
    else if (expandedEditorEntryIndex >= editorEntries.length) expandedEditorEntryIndex = editorEntries.length - 1;
    else if (index < expandedEditorEntryIndex) expandedEditorEntryIndex -= 1;
  }

  function asRecord(value: unknown): Record<string, unknown> {
    return value && typeof value === 'object' && !Array.isArray(value) ? value as Record<string, unknown> : {};
  }

  function asString(value: unknown): string | undefined {
    return typeof value === 'string' && value.trim() ? value : undefined;
  }

  function asArray(value: unknown): unknown[] {
    return Array.isArray(value) ? value : [];
  }

  function resourceLabels(manifest: Record<string, unknown> | null) {
    const labels = asRecord(asRecord(manifest).metadata).labels;
    return Object.entries(asRecord(labels)).slice(0, 16);
  }

  function networkAddressFacts(manifest: Record<string, unknown> | null): NetworkFact[] {
    const facts: NetworkFact[] = [];
    const seen = new Set<string>();
    const resource = asRecord(manifest);
    const spec = asRecord(resource.spec);
    const status = asRecord(resource.status);
    const add = (label: string, value: unknown, tone: NetworkFact['tone'] = 'neutral') => {
      const text = asString(value);
      if (!text || text.toLowerCase() === '<none>') return;
      const key = `${label}\u0000${text}`;
      if (!seen.has(key)) {
        seen.add(key);
        facts.push({ label, value: text, tone });
      }
    };
    asArray(spec.clusterIPs).forEach((value) => add('Cluster IP', value, 'primary'));
    if (!asArray(spec.clusterIPs).length) add('Cluster IP', spec.clusterIP, 'primary');
    asArray(spec.externalIPs).forEach((value) => add('External IP', value, 'external'));
    add('External hostname', spec.externalName, 'external');
    add('Load balancer IP', spec.loadBalancerIP, 'external');
    asArray(spec.rules).forEach((rule) => add('Host', asRecord(rule).host, 'primary'));
    asArray(spec.hostnames).forEach((hostname) => add('Host', hostname, 'primary'));
    asArray(spec.tls).forEach((entry) => asArray(asRecord(entry).hosts).forEach((value) => add('TLS host', value, 'primary')));
    asArray(spec.listeners).forEach((listener) => add('Listener host', asRecord(listener).hostname, 'primary'));
    asArray(spec.addresses).forEach((entry) => {
      if (typeof entry === 'string') add('Address', entry, 'primary');
      else {
        const address = asRecord(entry);
        add(asString(address.type) || 'Address', address.address ?? address.value, 'primary');
      }
    });
    asArray(spec.endpoints).forEach((entry) => {
      if (typeof entry === 'string') add('Endpoint', entry, 'primary');
      else {
        const endpoint = asRecord(entry);
        asArray(endpoint.addresses).forEach((address) => add('Endpoint', address, 'primary'));
        add('Endpoint', endpoint.address, 'primary');
      }
    });
    // Legacy Endpoints objects store backend addresses in root-level subsets,
    // rather than in spec or status. EndpointSlice uses root-level endpoints.
    // Handle both shapes so the inspector never hides live backend addresses.
    asArray(resource.subsets).forEach((entry) => {
      const subset = asRecord(entry);
      asArray(subset.addresses).forEach((address) => {
        const endpoint = asRecord(address);
        add('Endpoint IP', endpoint.ip, 'primary');
        add('Endpoint host', endpoint.hostname, 'primary');
      });
      asArray(subset.notReadyAddresses).forEach((address) => {
        const endpoint = asRecord(address);
        add('Not ready endpoint', endpoint.ip, 'neutral');
        add('Not ready host', endpoint.hostname, 'neutral');
      });
    });
    asArray(resource.endpoints).forEach((entry) => {
      const endpoint = asRecord(entry);
      asArray(endpoint.addresses).forEach((address) => add('Endpoint IP', address, 'primary'));
      add('Endpoint host', endpoint.hostname, 'primary');
    });
    asArray(asRecord(status.loadBalancer).ingress).forEach((entry) => {
      const ingress = asRecord(entry);
      add('Load balancer', ingress.hostname, 'external');
      add('Load balancer', ingress.ip, 'external');
    });
    asArray(status.addresses).forEach((entry) => {
      if (typeof entry === 'string') add('Address', entry, 'primary');
      else {
        const address = asRecord(entry);
        add(asString(address.type) || 'Address', address.address ?? address.value, 'primary');
      }
    });
    return facts;
  }

  function networkHosts(manifest: Record<string, unknown> | null) {
    return networkAddressFacts(manifest).map((fact) => `${fact.label} · ${fact.value}`);
  }

  function networkPortFacts(manifest: Record<string, unknown> | null): NetworkFact[] {
    const resource = asRecord(manifest);
    const spec = asRecord(resource.spec);
    const facts: NetworkFact[] = [];
    const seen = new Set<string>();
    const add = (label: string, value: string, tone: NetworkFact['tone'] = 'neutral') => {
      const key = `${label}\u0000${value}`;
      if (!seen.has(key)) {
        seen.add(key);
        facts.push({ label, value, tone });
      }
    };
    const addPort = (entry: unknown, fallbackLabel = 'Port') => {
      const port = asRecord(entry);
      const number = port.port ?? port.targetPort ?? port.containerPort;
      const target = port.targetPort && port.port !== port.targetPort ? ` → ${port.targetPort}` : '';
      const nodePort = port.nodePort ? ` · node ${port.nodePort}` : '';
      add(asString(port.name) || fallbackLabel, `${number ?? '—'}${target}${port.protocol ? `/${port.protocol}` : ''}${nodePort}`, port.nodePort ? 'external' : 'neutral');
    };
    asArray(spec.ports).forEach((entry) => addPort(entry));
    // Endpoints uses subsets[].ports; EndpointSlice publishes ports at the
    // object root. Both are backend listener facts, not service spec fields.
    asArray(resource.subsets).forEach((entry) => asArray(asRecord(entry).ports).forEach((port) => addPort(port, 'Endpoint port')));
    asArray(resource.ports).forEach((port) => addPort(port, 'Endpoint port'));
    asArray(spec.listeners).forEach((entry) => {
      const listener = asRecord(entry);
      const number = listener.port ?? listener.targetPort ?? '—';
      const host = asString(listener.hostname) ? ` · ${listener.hostname}` : '';
      add(asString(listener.name) || 'Listener', `${number}${listener.protocol ? `/${listener.protocol}` : ''}${host}`, 'primary');
    });
    asArray(spec.rules).forEach((rule) => {
      asArray(asRecord(rule).backendRefs).forEach((entry) => {
        const backend = asRecord(entry);
        const name = asString(backend.name) || 'Backend';
        const port = backend.port;
        if (port !== undefined && port !== null) add(`Backend · ${name}`, `${port}`, 'primary');
      });
    });
    return facts;
  }

  function networkPorts(manifest: Record<string, unknown> | null) {
    return networkPortFacts(manifest).map((fact) => `${fact.label} · ${fact.value}`);
  }

  function networkServiceType(manifest: Record<string, unknown> | null) {
    return asString(asRecord(asRecord(manifest).spec).type) || 'ClusterIP';
  }

  function networkServiceClusterIp(manifest: Record<string, unknown> | null) {
    const spec = asRecord(asRecord(manifest).spec);
    const clusterIps = asArray(spec.clusterIPs)
      .map(asString)
      .filter((value): value is string => Boolean(value));
    return clusterIps[0] || asString(spec.clusterIP) || 'Assigned by Kubernetes';
  }

  function networkServiceExternalEndpoints(manifest: Record<string, unknown> | null) {
    const endpoints = new Set<string>();
    const resource = asRecord(manifest);
    const spec = asRecord(resource.spec);
    const status = asRecord(resource.status);
    const add = (value: unknown) => {
      const endpoint = asString(value);
      if (endpoint && endpoint.toLowerCase() !== '<none>') endpoints.add(endpoint);
    };
    asArray(spec.externalIPs).forEach(add);
    add(spec.externalName);
    add(spec.loadBalancerIP);
    asArray(asRecord(status.loadBalancer).ingress).forEach((entry) => {
      add(asRecord(entry).ip);
      add(asRecord(entry).hostname);
    });
    return [...endpoints];
  }

  function networkServiceTrafficPolicy(manifest: Record<string, unknown> | null) {
    const spec = asRecord(asRecord(manifest).spec);
    return asString(spec.externalTrafficPolicy) || asString(spec.internalTrafficPolicy) || 'Cluster routing';
  }

  function networkServiceExposure(manifest: Record<string, unknown> | null) {
    const type = networkServiceType(manifest);
    const external = networkServiceExternalEndpoints(manifest);
    if (external.length) return 'Reachable outside the cluster';
    if (type === 'LoadBalancer') return 'Waiting for an external address';
    if (type === 'NodePort') return 'Exposed through node ports';
    if (type === 'ExternalName') return 'Routes to an external hostname';
    return 'Internal cluster service';
  }

  function genericResourcePreview(manifest: Record<string, unknown> | null) {
    const resource = asRecord(manifest);
    const preview = resource.spec || resource.status || {};
    return JSON.stringify(preview, null, 2);
  }

  function workloadPodSpec(manifest: Record<string, unknown> | null) {
    const resource = asRecord(manifest);
    const spec = asRecord(resource.spec);
    return resource.kind === 'Pod' ? spec : asRecord(asRecord(spec.template).spec);
  }

  // ── Port forwarding, from a Pod's container ports or a Service's ports ──────────────────
  type PortForward = { id: string; clusterId?: string; context?: string; localAddress: string; localPort: number; remotePort: number; namespace: string; pod: string };
  type ForwardablePort = { key: string; label: string; detail: string; port: number; target?: number | string; protocol: string };
  let portForwards: PortForward[] = [];
  let portForwardBusy = '';
  let portForwardError: Record<string, string> = {};
  let portForwardLocal: Record<string, string> = {};
  // A Pod port typed by hand, for containers that do not declare their ports.
  let portForwardCustom = '';
  $: editorObject, (portForwardCustom = '');
  // Service rows remember which forward they started (forwards themselves point at a Pod).
  let serviceForwardIds: Record<string, string> = {};
  // Re-read live forwards whenever a Pod or Service is opened, so the rows show what is running.
  $: if (editorObject && (editorResource?.kind === 'Pod' || editorResource?.kind === 'Service')) void refreshPortForwards();

  function forwardablePorts(kind: string, manifest: Record<string, unknown> | null): ForwardablePort[] {
    const spec = (manifest?.spec || {}) as Record<string, unknown>;
    if (kind === 'Service') {
      return ((spec.ports as Record<string, unknown>[] | undefined) || []).filter((port) => Number(port.port) > 0 && String(port.protocol || 'TCP') === 'TCP').map((port) => ({
        key: `svc:${port.port}`,
        label: String(port.name || `port ${port.port}`),
        detail: `${port.port} → ${port.targetPort ?? port.port}`,
        port: Number(port.port),
        target: (port.targetPort ?? port.port) as number | string,
        protocol: String(port.protocol || 'TCP'),
      }));
    }
    const containers = (spec.containers as Record<string, unknown>[] | undefined) || [];
    return containers.flatMap((container) => ((container.ports as Record<string, unknown>[] | undefined) || []).filter((port) => Number(port.containerPort) > 0 && String(port.protocol || 'TCP') === 'TCP').map((port) => ({
      key: `pod:${container.name}:${port.containerPort}`,
      label: String(port.name || container.name),
      detail: `${container.name} · ${port.containerPort}`,
      port: Number(port.containerPort),
      protocol: String(port.protocol || 'TCP'),
    })));
  }

  function forwardRowKey(port: ForwardablePort) {
    return `${activeClusterId}|${editorObject?.namespace || ''}|${editorResource?.kind}/${editorObject?.name}|${port.key}`;
  }

  /** The live forward for a row: by Pod and port for Pods, by the id it started for Services. */
  function activeForward(port: ForwardablePort, forwards: PortForward[], serviceIds: Record<string, string>) {
    if (editorResource?.kind === 'Service') return forwards.find((forward) => forward.id === serviceIds[forwardRowKey(port)]);
    return forwards.find((forward) => forward.pod === editorObject?.name && forward.namespace === (editorObject?.namespace || '') && forward.remotePort === port.port && (!forward.clusterId || forward.clusterId === activeClusterId));
  }

  async function refreshPortForwards() {
    if (!('__TAURI_INTERNALS__' in window)) return;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      portForwards = await invoke<PortForward[]>('list_port_forwards');
    } catch {
      // Forwards are best-effort; the next action refreshes them again.
    }
  }

  async function startPortForward(port: ForwardablePort) {
    if (!editorResource || !editorObject || portForwardBusy) return;
    const rowKey = forwardRowKey(port);
    const podNamespace = editorObject.namespace || singleNamespace(namespace);
    const localText = (portForwardLocal[rowKey] || '').trim();
    const localPort = localText ? Number(localText) : port.port;
    if (!Number.isInteger(localPort) || localPort < 1 || localPort > 65535) {
      portForwardError = { ...portForwardError, [rowKey]: 'Choose a local port between 1 and 65535' };
      return;
    }
    portForwardBusy = rowKey;
    portForwardError = { ...portForwardError, [rowKey]: '' };
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      let pod = editorObject.name;
      let remotePort = port.port;
      if (editorResource.kind === 'Service') {
        // Forward to a running Pod behind the Service, on the Service's target port.
        const pods = await invoke<ResourceObject[]>('list_workload_pods', { request: { kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, context: activeCluster, group: '', version: 'v1', kind: 'Service', plural: 'services', namespace: podNamespace, name: editorObject.name } });
        const target = pods.find((candidate) => /running/i.test(candidate.status || '')) || pods[0];
        if (!target) throw new Error('No Pods are behind this Service right now');
        pod = target.name;
        if (typeof port.target === 'number' || /^\d+$/.test(String(port.target))) {
          remotePort = Number(port.target);
        } else {
          const detail = await invokeRead<ResourceDetail>('get_resource_detail', { request: { kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, context: activeCluster, group: '', version: 'v1', kind: 'Pod', plural: 'pods', namespaced: true, namespace: podNamespace, name: pod } });
          const named = forwardablePorts('Pod', detail.manifest).find((candidate) => candidate.label === port.target);
          if (!named) throw new Error(`Pod ${pod} has no container port named ${port.target}`);
          remotePort = named.port;
        }
      }
      const forward = await invoke<PortForward>('start_port_forward', { request: { kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, clusterId: activeClusterId, context: activeCluster, namespace: podNamespace, pod, remotePort, localPort } });
      if (editorResource?.kind === 'Service') serviceForwardIds = { ...serviceForwardIds, [rowKey]: forward.id };
      await refreshPortForwards();
      notify(`Forwarding localhost:${forward.localPort} → ${pod}:${remotePort}`);
    } catch (error) {
      const message = String(error).replace(/^Error:\s*/, '');
      portForwardError = { ...portForwardError, [rowKey]: /address already in use|in use/i.test(message) ? `Local port ${localPort} is in use. Pick another local port.` : message };
    } finally {
      portForwardBusy = '';
    }
  }

  async function stopPortForward(id: string) {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('stop_port_forward', { request: { id } });
    } catch (error) {
      notify(`Could not stop the port forward: ${String(error)}`);
    }
    await refreshPortForwards();
  }

  function openForward(forward: PortForward) {
    const url = `http://localhost:${forward.localPort}`;
    void import('@tauri-apps/plugin-opener').then(({ openUrl }) => openUrl(url)).catch(() => notify(`Open ${url} in your browser`));
  }

  function workloadImages(manifest: Record<string, unknown> | null) {
    const podSpec = workloadPodSpec(manifest);
    return [...asArray(podSpec.initContainers), ...asArray(podSpec.containers)]
      .map((container) => {
        const entry = asRecord(container);
        return { name: asString(entry.name) || 'container', image: asString(entry.image) || 'image unavailable', init: asArray(podSpec.initContainers).includes(container) };
      });
  }

  function workloadAttachments(manifest: Record<string, unknown> | null) {
    const configMaps = new Set<string>();
    const secrets = new Set<string>();
    const podSpec = workloadPodSpec(manifest);
    const addName = (target: Set<string>, value: unknown) => { const name = asString(value); if (name) target.add(name); };
    const scanContainer = (container: unknown) => {
      const entry = asRecord(container);
      asArray(entry.envFrom).forEach((source) => {
        const ref = asRecord(source);
        addName(configMaps, asRecord(ref.configMapRef).name);
        addName(secrets, asRecord(ref.secretRef).name);
      });
      asArray(entry.env).forEach((variable) => {
        const valueFrom = asRecord(asRecord(variable).valueFrom);
        addName(configMaps, asRecord(valueFrom.configMapKeyRef).name);
        addName(secrets, asRecord(valueFrom.secretKeyRef).name);
      });
    };
    [...asArray(podSpec.initContainers), ...asArray(podSpec.containers)].forEach(scanContainer);
    asArray(podSpec.imagePullSecrets).forEach((entry) => addName(secrets, asRecord(entry).name));
    asArray(podSpec.volumes).forEach((volume) => {
      const entry = asRecord(volume);
      addName(configMaps, asRecord(entry.configMap).name);
      addName(secrets, asRecord(entry.secret).secretName);
      asArray(asRecord(entry.projected).sources).forEach((source) => {
        addName(configMaps, asRecord(asRecord(source).configMap).name);
        addName(secrets, asRecord(asRecord(source).secret).name);
      });
    });
    return { configMaps: [...configMaps], secrets: [...secrets] };
  }

  function workloadVolumes(manifest: Record<string, unknown> | null) {
    const podSpec = workloadPodSpec(manifest);
    const mountsByVolume = new Map<string, string[]>();
    const addMount = (volumeName: unknown, location: unknown, readOnly = false) => {
      const name = asString(volumeName);
      const path = asString(location);
      if (!name || !path) return;
      const mounts = mountsByVolume.get(name) || [];
      mounts.push(`${path}${readOnly ? ' · read-only' : ''}`);
      mountsByVolume.set(name, mounts);
    };
    [...asArray(podSpec.initContainers), ...asArray(podSpec.containers)].forEach((container) => {
      const entry = asRecord(container);
      asArray(entry.volumeMounts).forEach((mount) => {
        const volumeMount = asRecord(mount);
        addMount(volumeMount.name, volumeMount.mountPath, volumeMount.readOnly === true);
      });
      asArray(entry.volumeDevices).forEach((device) => {
        const volumeDevice = asRecord(device);
        addMount(volumeDevice.name, volumeDevice.devicePath);
      });
    });
    return asArray(podSpec.volumes).map((volume, index) => {
      const entry = asRecord(volume);
      const name = asString(entry.name) || `volume-${index + 1}`;
      const configMap = asRecord(entry.configMap);
      const secret = asRecord(entry.secret);
      const claim = asRecord(entry.persistentVolumeClaim);
      const hostPath = asRecord(entry.hostPath);
      const csi = asRecord(entry.csi);
      const nfs = asRecord(entry.nfs);
      const projectedSources = asArray(asRecord(entry.projected).sources);
      const configMapName = asString(configMap.name);
      const secretName = asString(secret.secretName);
      const claimName = asString(claim.claimName);
      const hostPathName = asString(hostPath.path);
      const csiDriver = asString(csi.driver);
      const nfsServer = asString(nfs.server);
      let type = 'Volume';
      let source = 'Kubernetes-managed source';
      if (configMapName) {
        type = 'ConfigMap';
        source = configMapName;
      } else if (secretName) {
        type = 'Secret';
        source = secretName;
      } else if (claimName) {
        type = 'PersistentVolumeClaim';
        source = claimName;
      } else if (entry.emptyDir !== undefined) {
        type = 'EmptyDir';
        source = asString(asRecord(entry.emptyDir).medium) || 'Node-backed ephemeral storage';
      } else if (hostPathName) {
        type = 'HostPath';
        source = hostPathName;
      } else if (csiDriver) {
        type = 'CSI';
        source = csiDriver;
      } else if (nfsServer) {
        type = 'NFS';
        source = `${nfsServer}:${asString(nfs.path) || '/'}`;
      } else if (projectedSources.length) {
        type = 'Projected';
        source = `${projectedSources.length} projected source${projectedSources.length === 1 ? '' : 's'}`;
      } else if (entry.downwardAPI !== undefined) {
        type = 'Downward API';
        source = 'Pod metadata';
      } else if (entry.ephemeral !== undefined) {
        type = 'Ephemeral claim';
        source = 'Generated from a volume claim template';
      }
      return { name, type, source, mounts: mountsByVolume.get(name) || [] };
    });
  }

  function podConditionDiagnostics(manifest: Record<string, unknown> | null) {
    const status = asRecord(asRecord(manifest).status);
    return asArray(status.conditions).map((condition) => {
      const entry = asRecord(condition);
      return {
        type: asString(entry.type) || 'Condition',
        status: asString(entry.status) || 'Unknown',
        reason: asString(entry.reason) || '',
        message: asString(entry.message) || '',
      };
    });
  }

  function podContainerDiagnostics(manifest: Record<string, unknown> | null) {
    const status = asRecord(asRecord(manifest).status);
    return [...asArray(status.initContainerStatuses), ...asArray(status.containerStatuses), ...asArray(status.ephemeralContainerStatuses)].map((container) => {
      const entry = asRecord(container);
      const state = asRecord(entry.state);
      const waiting = asRecord(state.waiting);
      const terminated = asRecord(state.terminated);
      const running = asRecord(state.running);
      const stateName = Object.keys(waiting).length ? 'Waiting'
        : Object.keys(terminated).length ? 'Terminated'
          : Object.keys(running).length ? 'Running'
            : 'Unknown';
      return {
        name: asString(entry.name) || 'container',
        image: asString(entry.image) || '',
        ready: entry.ready === true,
        restarts: typeof entry.restartCount === 'number' ? entry.restartCount : 0,
        state: stateName,
        reason: asString(waiting.reason) || asString(terminated.reason) || '',
        message: asString(waiting.message) || asString(terminated.message) || '',
      };
    });
  }

  function workloadReplicaSummary(manifest: Record<string, unknown> | null) {
    const spec = asRecord(asRecord(manifest).spec);
    const status = asRecord(asRecord(manifest).status);
    const desired = spec.replicas;
    const ready = status.readyReplicas ?? status.availableReplicas;
    return desired === undefined && ready === undefined ? 'Managed by Kubernetes' : `${ready ?? 0} ready · ${desired ?? '—'} desired`;
  }

  function resetWorkloadTerminal() {
    workloadDetailMode = 'overview';
    terminalPods = [];
    terminalTarget = null;
    terminalContainers = [];
    terminalPorts = [];
    selectedTerminalContainer = '';
    terminalOutput = '';
    loadingTerminalPods = false;
    loadingTerminalRuntime = false;
    runningTerminalCommand = false;
    resetTerminalAccess();
    schedulePendingResumeRecovery();
  }

  function loadDebugImage() {
    try {
      return window.localStorage.getItem(debugImageStorageKey) || 'busybox:1.36';
    } catch {
      return 'busybox:1.36';
    }
  }

  function rememberDebugImage(image: string) {
    try {
      window.localStorage.setItem(debugImageStorageKey, image);
    } catch {
      // Only a convenience; the field keeps its value for this session.
    }
  }

  function resetTerminalAccess() {
    shellInspectGeneration += 1;
    terminalAccess = 'shell';
    terminalShell = null;
    inspectingShell = false;
    terminalShellChecked = false;
    terminalDebugContainers = [];
    activeDebugContainer = null;
    debugShell = null;
    startingDebugContainer = false;
  }

  function terminalRequestBase() {
    return {
      kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
      context: activeCluster,
      namespace: terminalTarget?.namespace || '',
      pod: terminalTarget?.pod || '',
    };
  }

  async function inspectTerminalShell() {
    if (!terminalTarget) return;
    const generation = ++shellInspectGeneration;
    const container = selectedTerminalContainer;
    inspectingShell = true;
    terminalShellChecked = false;
    terminalShell = null;
    activeDebugContainer = null;
    debugShell = null;
    try {
      const info = await invokeRead<ContainerShellInfo>('inspect_container_shell', { request: { ...terminalRequestBase(), container: container || null } });
      if (generation !== shellInspectGeneration) return;
      terminalShell = info.shell || null;
      terminalDebugContainers = info.debugContainers;
      const reusable = info.debugContainers.find((candidate) => candidate.running && (!candidate.target || candidate.target === container));
      if (reusable) {
        activeDebugContainer = reusable;
        debugShell = '/bin/sh';
      }
      terminalAccess = terminalShell ? 'shell' : reusable ? 'debug' : 'direct';
      terminalOutput = '';
    } catch (error) {
      if (generation !== shellInspectGeneration) return;
      // Detection is best effort; keep the classic /bin/sh behaviour if it fails.
      terminalShell = '/bin/sh';
      terminalAccess = 'shell';
      terminalOutput = `Could not detect a shell: ${String(error).replace(/^Error:\s*/, '')}`;
    } finally {
      if (generation === shellInspectGeneration) {
        inspectingShell = false;
        terminalShellChecked = true;
      }
    }
  }

  async function startDebugContainer() {
    const image = debugImage.trim();
    if (!terminalTarget || !image || startingDebugContainer) return;
    startingDebugContainer = true;
    rememberDebugImage(image);
    terminalOutput = `Adding debug container (${image}) to ${terminalTarget.pod}… pulling the image can take a minute.`;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const info = await invoke<DebugContainerInfo>('start_debug_container', {
        request: { ...terminalRequestBase(), targetContainer: selectedTerminalContainer || null, image },
      });
      activeDebugContainer = info;
      terminalDebugContainers = [...terminalDebugContainers.filter((candidate) => candidate.name !== info.name), info];
      const shellInfo = await invokeRead<ContainerShellInfo>('inspect_container_shell', { request: { ...terminalRequestBase(), container: info.name } });
      debugShell = shellInfo.shell || '/bin/sh';
      terminalAccess = 'debug';
      terminalCommand = 'ps aux; ls /proc/1/root';
      terminalOutput = `Debug container ${info.name} is running${info.target ? ` and shares ${info.target}'s processes` : ''}.\nThe target's filesystem is visible under /proc/<pid>/root (usually /proc/1/root).`;
    } catch (error) {
      terminalOutput = `Could not start a debug container: ${String(error).replace(/^Error:\s*/, '')}`;
    } finally {
      startingDebugContainer = false;
    }
  }

  async function listWorkloadPods(resource: ResourceDescriptor, object: ResourceObject) {
    const resourceNamespace = objectNamespace(object);
    if (!resourceNamespace) throw new Error('A namespace is required to find workload Pods');
    const { invoke } = await import('@tauri-apps/api/core');
    return invokeRead<ResourceObject[]>('list_workload_pods', {
      request: {
        kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
        context: activeCluster,
        group: resource.group,
        version: resource.version,
        kind: resource.kind,
        plural: resource.plural,
        namespace: resourceNamespace,
        name: object.name,
      },
    });
  }

  async function openWorkloadLogs(resource: ResourceDescriptor, object: ResourceObject) {
    if (openingLogsTarget) return;
    const openingKey = logOpeningKey(resource.kind, object);
    const openingGeneration = logWorkspaceGeneration;
    openingLogsTarget = { key: openingKey, label: `${resource.kind} · ${object.name}` };
    await tick();
    try {
      const pods = resource.kind === 'Pod' ? [object] : await listWorkloadPods(resource, object);
      if (openingGeneration !== logWorkspaceGeneration || openingLogsTarget?.key !== openingKey) return;
      if (!pods.length) {
        notify(`No live Pods match ${resource.kind} ${object.name}`);
        return;
      }
      if (!await mayUsePodSubresource('get', 'log', pods[0])) return;
      const podNamespace = objectNamespace(pods[0]);
      const podsInNamespace = podNamespace ? await namespacePodIndex(podNamespace, pods) : pods;
      if (openingGeneration !== logWorkspaceGeneration || openingLogsTarget?.key !== openingKey) return;
      await openPodLogsWorkspace(pods[0], podsInNamespace, `${resource.kind} · ${object.name}`, pods);
    } catch (error) {
      if (openingLogsTarget?.key === openingKey) notify(`Could not open logs for ${object.name}: ${String(error)}`);
    } finally {
      if (openingLogsTarget?.key === openingKey) openingLogsTarget = null;
    }
  }

  async function selectTerminalPod(object: ResourceObject) {
    const podNamespace = objectNamespace(object);
    if (!podNamespace) {
      notify('A namespace is required to open a Pod terminal');
      return;
    }
    if (!await mayUsePodSubresource('create', 'exec', object)) return;
    terminalTarget = { pod: object.name, namespace: podNamespace };
    resetTerminalAccess();
    terminalContainers = [];
    terminalPorts = [];
    selectedTerminalContainer = '';
    terminalOutput = '';
    loadingTerminalRuntime = true;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const runtime = await invokeRead<PodRuntime>('get_pod_runtime', {
        request: { kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null, context: activeCluster, namespace: podNamespace, pod: object.name },
      });
      terminalContainers = runtime.containers;
      terminalPorts = runtime.ports || [];
      selectedTerminalContainer = runtime.containers[0] || '';
    } catch (error) {
      notify(`Could not inspect ${object.name}: ${String(error)}`);
      terminalTarget = null;
    } finally {
      loadingTerminalRuntime = false;
    }
    if (terminalTarget) void inspectTerminalShell();
  }

  async function openWorkloadTerminal(resource: ResourceDescriptor, object: ResourceObject) {
    resetWorkloadTerminal();
    workloadDetailMode = 'terminal';
    loadingTerminalPods = true;
    try {
      terminalPods = resource.kind === 'Pod' ? [object] : await listWorkloadPods(resource, object);
      if (!terminalPods.length) {
        notify(`No live Pods match ${resource.kind} ${object.name}`);
        return;
      }
      if (!await mayUsePodSubresource('create', 'exec', terminalPods[0])) return;
      await selectTerminalPod(terminalPods[0]);
    } catch (error) {
      notify(`Could not prepare a terminal for ${object.name}: ${String(error)}`);
    } finally {
      loadingTerminalPods = false;
    }
  }

  function terminalPrompt() {
    return terminalAccess === 'direct' ? 'exec' : terminalAccess === 'debug' ? `debug$` : '$';
  }

  async function runTerminalCommand() {
    if (!terminalTarget || !terminalCommand.trim()) return;
    runningTerminalCommand = true;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const response = await invoke<PodExecResponse>('exec_pod_command', {
        request: {
          ...terminalRequestBase(),
          container: (terminalAccess === 'debug' ? activeDebugContainer?.name : selectedTerminalContainer) || null,
          command: terminalCommand,
          mode: terminalAccess === 'direct' ? 'direct' : 'shell',
          shell: terminalAccess === 'debug' ? debugShell : terminalShell,
        },
      });
      const output = `${response.stdout || ''}${response.stderr ? `${response.stdout ? '\n' : ''}${response.stderr}` : ''}`.trimEnd();
      const exit = response.exitCode ? `\n[exit code ${response.exitCode}]` : '';
      terminalOutput = `${terminalPrompt()} ${terminalCommand}\n${output || '(command completed without output)'}${exit}`;
    } catch (error) {
      refreshPermissionsAfterFailure(error, workloadResource);
      terminalOutput = `${terminalPrompt()} ${terminalCommand}\n${String(error).replace(/^Error:\s*/, '')}`;
    } finally {
      runningTerminalCommand = false;
    }
  }

  async function openResourceEditor(resource: ResourceDescriptor, object: ResourceObject) {
    const resourceNamespace = objectNamespace(object);
    if (resource.namespaced && !resourceNamespace) {
      notify('A namespace is required to open this resource');
      return;
    }
    const ticket = ++editorTicket;
    if (!await mayGetResource(resource, object) || ticket !== editorTicket) return;
    // Stepping quickly through a list starts several reads; only the latest may land.
    const load = ++editorLoad;
    resetWorkloadTerminal();
    editorResource = resource;
    editorObject = object;
    editorManifest = null;
    editorEntries = [];
    expandedEditorEntryIndex = 0;
    editorEntrySearch = '';
    editorCertificate = undefined;
    revealSecret = false;
    configDiscardPrompt = false;
    loadingEditor = true;
    if (resource.kind === 'Pod') void loadClusterEvents();
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const detail = await invokeRead<ResourceDetail>('get_resource_detail', {
        request: {
          kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
          context: activeCluster,
          group: resource.group,
          version: resource.version,
          kind: resource.kind,
          plural: resource.plural,
          namespaced: resource.namespaced,
          namespace: resourceNamespace || null,
          name: object.name,
        },
      });
      if (load !== editorLoad) return;
      editorManifest = detail.manifest;
      editorCertificate = detail.certificate;
      loadEditorEntries(detail.manifest);
    } catch (error) {
      if (load !== editorLoad) return;
      notify(`Could not open ${resource.kind}: ${String(error)}`);
      editorResource = null;
      editorObject = null;
    } finally {
      if (load === editorLoad) {
        loadingEditor = false;
        flushPendingResourceWatchRefresh();
      }
    }
  }

  function loadEditorEntries(manifest: Record<string, unknown>) {
    const data = manifest.data;
    editorEntries = data && typeof data === 'object' && !Array.isArray(data)
      ? Object.entries(data).map(([key, value]) => ({ key, value: String(value) }))
      : [];
    expandedEditorEntryIndex = editorEntries.length > 8 ? -1 : 0;
  }

  function editorEntriesSignature(entries: EditorEntry[]) {
    return JSON.stringify(entries.map((entry) => [entry.key.trim(), entry.value]));
  }

  function editorDataSignature(manifest: Record<string, unknown>) {
    const data = manifest.data;
    return JSON.stringify(data && typeof data === 'object' && !Array.isArray(data) ? Object.entries(data).map(([key, value]) => [key, String(value)]) : []);
  }

  function requestCloseConfigEditor() {
    if (savingEditor) return;
    if (configEditorDirty) {
      configDiscardPrompt = true;
      return;
    }
    discardConfigEditor();
  }

  function discardConfigEditor() {
    configDiscardPrompt = false;
    closeEditor();
  }

  async function saveEditor() {
    if (!editorResource || !editorObject || !editorManifest) return;
    const normalizedKeys = editorEntries.map((entry) => entry.key.trim());
    if (normalizedKeys.some((key) => !key)) {
      notify('Every entry needs a key before saving');
      return;
    }
    if (new Set(normalizedKeys).size !== normalizedKeys.length) {
      notify('Keys must be unique before saving');
      return;
    }
    if (editorResource.kind === 'Secret') {
      // Secret data must be base64; values are edited decoded and encoded on input.
      const invalid = editorEntries.findIndex((entry) => !isBase64(entry.value));
      if (invalid >= 0) {
        notify(`The value of ${normalizedKeys[invalid]} could not be encoded. Reveal decoded values and edit it as plain text`);
        return;
      }
    }
    savingEditor = true;
    try {
      const resourceNamespace = objectNamespace(editorObject);
      const manifest = { ...editorManifest, data: Object.fromEntries(editorEntries.map((entry, index) => [normalizedKeys[index], entry.value])) };
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('save_resource_detail', {
        request: {
          kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
          context: activeCluster,
          group: editorResource.group,
          version: editorResource.version,
          kind: editorResource.kind,
          plural: editorResource.plural,
          namespaced: editorResource.namespaced,
          namespace: resourceNamespace || null,
          name: editorObject.name,
          manifest,
        },
      });
      // Values are always stored base64-encoded; decoded Secret text never outlives a save.
      const hidDecodedValues = editorResource.kind === 'Secret' && revealSecret;
      revealSecret = false;
      configDiscardPrompt = false;
      notify(hidDecodedValues
        ? `Secret saved to ${activeCluster} as base64 · decoded values hidden again`
        : `${editorResource.kind} saved to ${activeCluster}`);
      editorManifest = manifest;
      editorEntries = editorEntries.map((entry, index) => ({ ...entry, key: normalizedKeys[index] }));
    } catch (error) {
      refreshPermissionsAfterFailure(error, editorResource, editorObject);
      notify(`Could not save ${editorResource.kind}: ${String(error)}`);
    } finally {
      savingEditor = false;
      flushPendingResourceWatchRefresh();
    }
  }

  async function invokeDeleteResourceObject(target: ResourceDeletionTarget, object: ResourceObject) {
    const resourceNamespace = object.namespace || singleNamespace(target.namespaceScope);
    if (target.resource.namespaced && !resourceNamespace) {
      throw new Error('A namespace is required to delete this resource');
    }
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('delete_resource_object', {
      request: {
        kubeconfigPath: target.kubeconfigPath || null,
        context: target.cluster,
        group: target.resource.group,
        version: target.resource.version,
        kind: target.resource.kind,
        plural: target.resource.plural,
        namespaced: target.resource.namespaced,
        namespace: resourceNamespace || null,
        name: object.name,
        uid: object.uid || null,
        // UID prevents a same-name replacement from being deleted after review.
        // Resource versions change frequently for live workloads, so they are
        // intentionally not used as a destructive precondition.
        resourceVersion: null,
      },
    });
  }

  type ResourceDeletionTarget = Extract<DeletionTarget, { type: 'resource' }> | Extract<DeletionTarget, { type: 'bulk-resource' }>;

  function deletionTargetContextMatches(target: ResourceDeletionTarget) {
    const currentResource = target.view === 'Resources' ? selectedResource : workloadResource;
    const currentKubeconfigPath = activeKubeconfigPath || kubeconfigPath || undefined;
    return activeClusterId === target.clusterId
      && activeCluster === target.cluster
      && currentKubeconfigPath === target.kubeconfigPath
      && activeView === target.view
      && namespace === target.namespaceScope
      && Boolean(currentResource && resourceKey(currentResource) === resourceKey(target.resource));
  }

  async function deleteResourceTarget(target: Extract<DeletionTarget, { type: 'resource' }>) {
    if (!deletionTargetContextMatches(target)) {
      notify('Deletion canceled because the active cluster, namespace, or resource changed.');
      return;
    }
    deletingResource = true;
    try {
      await invokeDeleteResourceObject(target, target.object);
      if (!deletionTargetContextMatches(target)) {
        notify('Deletion completed, but the workspace changed before its list could be updated. Refresh the current view to verify.');
        return;
      }
      clearClusterObjectCache(target.clusterId);
      if (target.view === 'Resources' && selectedResource && resourceKey(selectedResource) === resourceKey(target.resource)) {
        resourceObjects = resourceObjects.filter((candidate) => resourceObjectSelectionKey(candidate) !== resourceObjectSelectionKey(target.object));
        selectedResourceObjectKeys = selectedResourceObjectKeys.filter((key) => key !== resourceObjectSelectionKey(target.object));
      }
      if (target.view === 'Workloads' && workloadResource && resourceKey(workloadResource) === resourceKey(target.resource)) {
        workloadObjects = workloadObjects.filter((candidate) => resourceObjectSelectionKey(candidate) !== resourceObjectSelectionKey(target.object));
        selectedWorkloadObjectKeys = selectedWorkloadObjectKeys.filter((key) => key !== resourceObjectSelectionKey(target.object));
      }
      markResourceWatchRefreshPending();
      closeEditor();
      closeYamlEditor();
      notify(`${target.resource.kind} ${target.object.name} was deleted from ${target.cluster}`);
    } catch (error) {
      refreshPermissionsAfterFailure(error, target.resource, target.object);
      notify(`Could not delete ${target.resource.kind} ${target.object.name}: ${String(error)}`);
    } finally {
      deletingResource = false;
      deletionTarget = null;
      deletionStep = 1;
      restoreDeletionFocus();
      schedulePendingResumeRecovery();
    }
  }

  async function deleteBulkResourceObjects(target: Extract<DeletionTarget, { type: 'bulk-resource' }>) {
    deletingResource = true;
    bulkDeleteProgress = { completed: 0, total: target.objects.length, failed: 0 };
    const failed: Array<{ object: ResourceObject; error: string }> = [];
    const successfulKeys = new Set<string>();
    let successfulCount = 0;
    let completed = 0;
    try {
      for (const object of target.objects) {
        if (!deletionTargetContextMatches(target)) {
          failed.push({ object, error: 'Workspace context changed before this object was deleted' });
        } else {
          try {
            await invokeDeleteResourceObject(target, object);
            successfulKeys.add(resourceObjectSelectionKey(object));
            successfulCount += 1;
          } catch (error) {
            failed.push({ object, error: String(error) });
          }
        }
        completed += 1;
        bulkDeleteProgress = { completed, total: target.objects.length, failed: failed.length };
      }
      const targetContextStillCurrent = deletionTargetContextMatches(target);
      if (targetContextStillCurrent) markResourceWatchRefreshPending();
      if (successfulCount && targetContextStillCurrent) {
        clearClusterObjectCache(target.clusterId);
        if (target.view === 'Resources' && selectedResource && resourceKey(selectedResource) === resourceKey(target.resource)) {
          resourceObjects = resourceObjects.filter((object) => !successfulKeys.has(resourceObjectSelectionKey(object)));
          selectedResourceObjectKeys = selectedResourceObjectKeys.filter((key) => !successfulKeys.has(key));
          reconcileResourceObjectSelection(resourceObjects);
        }
        if (target.view === 'Workloads' && workloadResource && resourceKey(workloadResource) === resourceKey(target.resource)) {
          workloadObjects = workloadObjects.filter((object) => !successfulKeys.has(resourceObjectSelectionKey(object)));
          selectedWorkloadObjectKeys = selectedWorkloadObjectKeys.filter((key) => !successfulKeys.has(key));
          reconcileWorkloadObjectSelection(workloadObjects);
        }
        if (
          editorResource
          && editorObject
          && resourceKey(editorResource) === resourceKey(target.resource)
          && successfulKeys.has(resourceObjectSelectionKey(editorObject))
        ) {
          closeEditor();
          closeYamlEditor();
        }
        if (
          yamlResource
          && yamlObject
          && resourceKey(yamlResource) === resourceKey(target.resource)
          && successfulKeys.has(resourceObjectSelectionKey(yamlObject))
        ) closeYamlEditor();
      }
      if (successfulCount && !targetContextStillCurrent) {
        const remainingNames = failed.slice(0, 4).map(({ object }) => bulkDeletionObjectLabel(target, object)).join(', ');
        const remainingSuffix = failed.length > 4 ? `, +${failed.length - 4} more` : '';
        notify(`${successfulCount} deletion${successfulCount === 1 ? '' : 's'} completed; ${failed.length} failed or skipped (${remainingNames}${remainingSuffix}). Workspace changed, so refresh to verify.`);
      } else if (failed.length) {
        if (failed.some(({ error }) => permissionFailure(error))) refreshPermissionsAfterFailure(failed[0]?.error, target.resource);
        const failedNames = failed.slice(0, 4).map(({ object }) => bulkDeletionObjectLabel(target, object)).join(', ');
        const suffix = failed.length > 4 ? `, +${failed.length - 4} more` : '';
        const reason = failed[0]?.error ? ` Reason: ${failed[0].error.slice(0, 120)}` : '';
        notify(`${successfulCount} deleted; ${failed.length} failed (${failedNames}${suffix}). Failed items remain selected.${reason}`);
      } else {
        notify(`Deleted ${successfulCount} ${target.resource.kind}${successfulCount === 1 ? '' : 's'} from ${target.cluster}`);
      }
    } finally {
      deletingResource = false;
      bulkDeleteProgress = null;
      deletionTarget = null;
      deletionStep = 1;
      restoreDeletionFocus();
      schedulePendingResumeRecovery();
    }
  }

  function closeEditor(cancelOpeningLogs = true) {
    if (savingEditor) return;
    if (cancelOpeningLogs && openingLogsTarget) {
      openingLogsTarget = null;
      logWorkspaceGeneration += 1;
    }
    if (workloadDetailMode === 'logs') {
      closeLogs(false);
      workloadDetailMode = 'overview';
    }
    resetWorkloadTerminal();
    revealSecret = false;
    editorResource = null;
    editorObject = null;
    editorManifest = null;
    editorEntries = [];
    expandedEditorEntryIndex = 0;
    editorEntrySearch = '';
    schedulePendingResumeRecovery();
  }

  // The YAML is editable as soon as it opens; the first change starts an edit, and undoing
  // every change ends it so live updates resume.
  $: if (yamlResource && !loadingYaml && !savingYaml) yamlMode = yamlText === yamlOriginal ? 'view' : 'edit';

  function yamlRequest(resource: ResourceDescriptor, object: ResourceObject) {
    return {
      kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
      context: activeCluster,
      group: resource.group,
      version: resource.version,
      kind: resource.kind,
      plural: resource.plural,
      namespaced: resource.namespaced,
      namespace: objectNamespace(object) || null,
      name: object.name,
    };
  }

  function showYaml(raw: string) {
    yamlRaw = raw;
    yamlOriginal = yamlShowManaged ? raw : hideManagedFields(raw);
    yamlText = yamlOriginal;
  }

  function toggleYamlManaged() {
    if (yamlText !== yamlOriginal) return;
    yamlShowManaged = !yamlShowManaged;
    showYaml(yamlRaw);
  }

  async function openYamlEditor(resource: ResourceDescriptor, object: ResourceObject) {
    if (resource.namespaced && !objectNamespace(object)) {
      notify('A namespace is required to view this resource');
      return;
    }
    const ticket = ++yamlTicket;
    if (!await mayGetResource(resource, object) || ticket !== yamlTicket) return;
    stashYamlDraft();
    yamlResource = resource;
    yamlObject = object;
    yamlText = '';
    yamlOriginal = '';
    yamlRaw = '';
    yamlMode = 'view';
    yamlError = '';
    yamlRestored = false;
    yamlDraftKey = `${activeClusterId}|${resourceKey(resource)}|${objectNamespace(object) || ''}|${object.name}`;
    const draft = yamlDrafts.get(yamlDraftKey);
    if (draft) {
      yamlShowManaged = draft.showManaged;
      showYaml(draft.raw);
      yamlText = draft.text;
      yamlRestored = true;
      loadingYaml = false;
      return;
    }
    loadingYaml = true;
    try {
      const detail = await invokeRead<ResourceDetail>('get_resource_detail', { request: yamlRequest(resource, object) });
      if (ticket === yamlTicket) showYaml(detail.yaml);
    } catch (error) {
      if (ticket !== yamlTicket) return;
      notify(`Could not load YAML for ${object.name}: ${String(error)}`);
      yamlResource = null;
      yamlObject = null;
    } finally {
      if (ticket === yamlTicket) {
        loadingYaml = false;
        flushPendingResourceWatchRefresh();
      }
    }
  }

  function reloadYaml() {
    if (!yamlResource || !yamlObject) return;
    yamlDrafts.delete(yamlDraftKey);
    yamlText = yamlOriginal;
    void openYamlEditor(yamlResource, yamlObject);
  }

  /** Keeps unsaved YAML when you leave it, and forgets the draft once nothing differs. */
  function stashYamlDraft() {
    if (!yamlResource || !yamlDraftKey || loadingYaml) return;
    if (yamlText !== yamlOriginal) {
      yamlDrafts.set(yamlDraftKey, { text: yamlText, raw: yamlRaw, showManaged: yamlShowManaged });
      if (!savingYaml) notify(`Unsaved YAML for ${yamlObject?.name} is kept until you return`);
    } else yamlDrafts.delete(yamlDraftKey);
  }

  async function saveYamlEditor() {
    if (!yamlResource || !yamlObject || !yamlText.trim() || savingYaml) return;
    const resource = yamlResource;
    const object = yamlObject;
    const ticket = yamlTicket;
    const draftKey = yamlDraftKey;
    const request = yamlRequest(resource, object);
    savingYaml = true;
    yamlError = '';
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const write = import.meta.env.DEV && visualQaRecoveryEnabled ? invokeRead : invoke;
      await write('save_resource_yaml', { request: { ...request, yaml: yamlText } });
      yamlDrafts.delete(draftKey);
      notify(`${resource.kind} ${object.name} saved`);
      if (ticket === yamlTicket) {
        yamlOriginal = yamlText;
        yamlRestored = false;
      }
    } catch (error) {
      refreshPermissionsAfterFailure(error, resource, object);
      const message = String(error).replace(/^Error:\s*/, '');
      if (ticket === yamlTicket && yamlResource) yamlError = message;
      else notify(`Could not save ${object.name}: ${message}`);
      return;
    } finally {
      savingYaml = false;
      flushPendingResourceWatchRefresh();
    }
    // The saved object has a new resource version; without it the next save would conflict.
    try {
      const detail = await invokeRead<ResourceDetail>('get_resource_detail', { request });
      if (ticket !== yamlTicket || !yamlResource) return;
      if (yamlText === yamlOriginal) showYaml(detail.yaml);
      if (yamlDocked && !configEditorDirty) {
        editorManifest = detail.manifest;
        editorCertificate = detail.certificate;
        if (configModalOpen) loadEditorEntries(detail.manifest);
      }
    } catch {
      // The save went through; the live watch or the next open brings the new version.
    }
  }

  function closeYamlEditor() {
    yamlTicket += 1;
    stashYamlDraft();
    loadingYaml = false;
    yamlResource = null;
    yamlObject = null;
    yamlText = '';
    yamlOriginal = '';
    yamlRaw = '';
    yamlDraftKey = '';
    yamlError = '';
    yamlRestored = false;
    yamlMode = 'view';
    schedulePendingResumeRecovery();
  }

  // ── Moving between objects ──────────────────────────────────────────────

  function rowKey(object: ResourceObject | undefined) {
    return object ? `${object.namespace || ''}/${object.name}` : '';
  }

  async function selectDetailTab(tab: DetailTab) {
    if (!editorResource || !editorObject || tab === detailTab) return;
    const resource = editorResource;
    const object = editorObject;
    if (tab === 'yaml') {
      await openYamlEditor(resource, object);
      if (yamlResource && workloadDetailMode === 'logs') closeWorkloadLogs();
      else if (yamlResource && workloadDetailMode === 'terminal') resetWorkloadTerminal();
      return;
    }
    closeYamlEditor();
    if (workloadDetailMode === 'logs') closeWorkloadLogs();
    if (workloadDetailMode === 'terminal') resetWorkloadTerminal();
    if (tab === 'logs') await openWorkloadLogs(resource, object);
    else if (tab === 'terminal') await openWorkloadTerminal(resource, object);
    else if (tab === 'files') workloadDetailMode = 'files';
    else workloadDetailMode = 'overview';
  }

  function closeDetails() {
    if (configModalOpen) { requestCloseConfigEditor(); return; }
    closeYamlEditor();
    if (workloadDetailMode === 'logs') closeWorkloadLogs();
    closeEditor();
  }

  /** Moves through the visible list; `now` skips the pause that lets held arrow keys run ahead. */
  function stepObject(delta: number, now = false) {
    if (!listedResource || !listedObjects.length || (configModalOpen && configEditorDirty) || savingEditor) return;
    const at = rowCursor ? listedObjects.findIndex((object) => rowKey(object) === rowCursor) : openRowIndex;
    const next = at < 0 ? (delta > 0 ? 0 : listedObjects.length - 1) : Math.min(listedObjects.length - 1, Math.max(0, at + delta));
    if (next === at) return;
    const resource = listedResource;
    const object = listedObjects[next];
    rowCursor = rowKey(object);
    if (activeView === 'Workloads') workloadRenderLimit = Math.max(workloadRenderLimit, next + LIST_RENDER_BATCH);
    else resourceRenderLimit = Math.max(resourceRenderLimit, next + LIST_RENDER_BATCH);
    void tick().then(() => document.querySelector('.resource-object-row.row-open')?.scrollIntoView({ block: 'nearest' }));
    window.clearTimeout(rowOpenTimer);
    // With details open, moving the cursor opens the next object; otherwise ↩ does.
    if (openRowIndex >= 0) rowOpenTimer = window.setTimeout(() => void openObject(resource, object), now ? 0 : 140);
  }

  function canOpenReference(kind: string, group?: string) {
    return catalog.resources.some((candidate) => candidate.kind === kind && (group === undefined || candidate.group === group));
  }

  /** Opens any object by kind and name: its list on the left, its details on the right. */
  async function openReference(reference: Pick<ObjectReference, 'kind' | 'name' | 'group' | 'namespace'>, tab: DetailTab = 'overview') {
    const descriptor = catalog.resources.find((candidate) => candidate.kind === reference.kind && (reference.group === undefined || candidate.group === reference.group));
    if (!descriptor) {
      notify(`${reference.kind} is not available to your identity in this cluster`);
      return;
    }
    await showObject(descriptor, { name: reference.name, namespace: descriptor.namespaced ? reference.namespace : undefined }, tab);
  }

  async function showObject(resource: ResourceDescriptor, object: ResourceObject | null, tab: DetailTab = 'overview') {
    navBusy += 1;
    const ticket = ++navTicket;
    const clusterId = activeClusterId;
    try {
      // A filter would hide the object, and a list without it closes its details.
      if (object?.namespace && !inNamespaceScope(namespace, object.namespace)) await chooseNamespace(singleNamespace(namespace) ? object.namespace : toggleNamespace(namespace, object.namespace));
      if (resource.category === 'Workloads') {
        workloadSearch = '';
        if (activeView === 'Workloads') {
          if (!workloadResource || resourceKey(workloadResource) !== resourceKey(resource) || !object) await selectWorkloadResource(resource);
        } else {
          workloadResource = resource;
          await navigateTo('Workloads');
        }
      } else {
        resourceObjectSearch = '';
        if (activeView !== 'Resources' || !selectedResource || resourceKey(selectedResource) !== resourceKey(resource) || !object) await openTreeResource(resource);
      }
      // Another click while the list loaded wins over this one.
      const listed = currentSidebarType(activeView, selectedResource, workloadResource);
      if (!object || ticket !== navTicket || clusterId !== activeClusterId || !listed || resourceKey(listed) !== resourceKey(resource)) return;
      const rows = resource.category === 'Workloads' ? workloadObjects : resourceObjects;
      const row = rows.find((candidate) => candidate.name === object.name && (candidate.namespace || '') === (object.namespace || ''));
      await openObject(resource, row || object, tab);
      void tick().then(() => document.querySelector('.resource-object-row.row-open')?.scrollIntoView({ block: 'nearest' }));
    } finally {
      await tick();
      navBusy -= 1;
      if (activeClusterId === clusterId) visitCurrentPlace();
    }
  }

  function currentPlace(): Place | null {
    if (!activeClusterId || activeView === 'Logs') return null;
    const listView = activeView === 'Workloads' || activeView === 'Resources';
    const object = listView && editorResource ? editorObject : null;
    const resource = object ? editorResource : listView ? listedResource : null;
    const label = object ? `${resource?.kind} ${object.name}` : resource ? resource.kind : activeView === 'Argo CD' && selectedArgoKey ? `Argo CD · ${selectedArgoKey.split('/').pop()}` : activeView;
    return { view: activeView, resource, object, tab: object ? detailTab : 'overview', argoKey: activeView === 'Argo CD' ? selectedArgoKey : '', custom: customApiWorkspace, area: areaPage, label: areaPage || (!resource && customApiWorkspace ? 'Custom Resources' : label) };
  }

  function placeKey(place: Place) {
    return [activeClusterId, place.view, place.resource ? resourceKey(place.resource) : '', place.object ? rowKey(place.object) : '', place.argoKey, place.custom ? 'custom' : '', place.area].join('|');
  }

  function visitCurrentPlace() {
    const place = currentPlace();
    if (!place || navBusy) return;
    const key = placeKey(place);
    // Entries belong to one cluster; switching clusters starts over.
    if (navHistory.entries.length && !navHistory.entries[0].key.startsWith(`${activeClusterId}|`)) navHistory = emptyHistory();
    navHistory = visit(navHistory, key, place);
    // Coming back returns to the tab you were last on.
    const here = placeAt(navHistory, 0);
    if (here) here.tab = place.tab;
  }

  /** Records where you are once things settle, so passing states do not become history. */
  function scheduleVisit(..._changed: unknown[]) {
    // A tab switch on the same object counts at once, even if you leave right after it.
    const place = navBusy ? null : currentPlace();
    const here = navHistory.entries[navHistory.index];
    if (place && here?.key === placeKey(place)) here.place.tab = place.tab;
    window.clearTimeout(navTimer);
    navTimer = window.setTimeout(visitCurrentPlace, 500);
  }

  async function goHistory(delta: number) {
    if (savingEditor) return;
    if (configModalOpen && configEditorDirty) { configDiscardPrompt = true; return; }
    visitCurrentPlace();
    const place = placeAt(navHistory, delta);
    if (!place) return;
    navHistory = moveHistory(navHistory, delta);
    navTicket += 1;
    if (place.resource) {
      await showObject(place.resource, place.object, place.tab);
      return;
    }
    navBusy += 1;
    try {
      if (place.view === 'Argo CD') selectedArgoKey = place.argoKey;
      if (place.area) await openAreaPage(place.area);
      else if (place.view === 'Resources') await openResourcesHome(place.custom);
      else if (activeView !== place.view) await navigateTo(place.view);
      if (place.view === 'Argo CD') selectedArgoKey = place.argoKey;
      await tick();
    } finally {
      navBusy -= 1;
    }
  }

  const POD_OWNER_KINDS = new Set(['Deployment', 'StatefulSet', 'DaemonSet', 'ReplicaSet', 'ReplicationController', 'Job']);

  /** The Pods a workload runs, listed in its details. */
  async function loadDetailPods(resource: ResourceDescriptor | null, object: ResourceObject | null, manifest: Record<string, unknown> | null) {
    const key = resource && object && manifest && POD_OWNER_KINDS.has(resource.kind) ? `${activeClusterId}|${resource.kind}|${rowKey(object)}` : '';
    if (key === detailPodsKey) return;
    const sameObject = detailPods.length && key && detailPodsLoadedKey === key;
    detailPodsKey = key;
    if (!sameObject) { detailPods = []; detailPodsState = 'loading'; }
    if (!key || !resource || !object) return;
    try {
      const pods = await listWorkloadPods(resource, object);
      if (detailPodsKey !== key) return;
      detailPods = pods;
      detailPodsLoadedKey = key;
      detailPodsState = 'ready';
    } catch {
      if (detailPodsKey === key && !sameObject) detailPodsState = 'error';
    }
  }

  function closeLogs(clearOpening = true) {
    stopLogStream();
    if (logRefreshTimer) window.clearInterval(logRefreshTimer);
    if (logCopyResetTimer) window.clearTimeout(logCopyResetTimer);
    logRefreshTimer = undefined;
    logCopyResetTimer = undefined;
    logsCopied = false;
    logWorkspaceGeneration += 1;
    logRequestGeneration += 1;
    if (clearOpening) openingLogsTarget = null;
    loadingLogs = false;
    logTarget = null;
    logPods = [];
    logPorts = [];
    logScopeLabel = '';
    logWorkloadPods = [];
    logAllPods = false;
    logPrevious = false;
    logLines = [];
    logSearch = '';
    logSinceTime = '';
    logContainers = [];
    selectedLogContainer = undefined;
    schedulePendingResumeRecovery();
  }

  function closeWorkloadLogs() {
    closeLogs();
    workloadDetailMode = 'overview';
    schedulePendingResumeRecovery();
  }

  function logLineTimestamp(line: string) {
    const match = line.match(/^(\d{4}-\d{2}-\d{2}T\S+)/);
    if (!match) return '';
    const timestamp = Date.parse(match[1]);
    return Number.isFinite(timestamp) ? new Date(timestamp).toISOString() : '';
  }

  function appendLogSnapshot(existing: string[], incoming: string[]) {
    if (!existing.length) return incoming.slice(-5_000);
    if (!incoming.length) return existing.slice(-5_000);
    const prefix = new Array<number>(incoming.length).fill(0);
    for (let index = 1, matched = 0; index < incoming.length; index += 1) {
      while (matched > 0 && incoming[index] !== incoming[matched]) matched = prefix[matched - 1];
      if (incoming[index] === incoming[matched]) matched += 1;
      prefix[index] = matched;
    }
    let overlap = 0;
    for (let index = 0, matched = 0; index < existing.length; index += 1) {
      while (matched > 0 && existing[index] !== incoming[matched]) matched = prefix[matched - 1];
      if (existing[index] === incoming[matched]) matched += 1;
      if (matched === incoming.length) {
        overlap = matched;
        if (index < existing.length - 1) matched = prefix[matched - 1];
      }
    }
    return [...existing, ...incoming.slice(overlap)].slice(-5_000);
  }

  /**
   * Follows the selected container's log like `kubectl logs -f`, continuing after the last
   * line already shown. The backend reconnects on its own and never repeats a line.
   */
  async function startLogStream() {
    stopLogStream();
    if (!logTarget || !('__TAURI_INTERNALS__' in window)) return;
    const streamId = `logs-${++logStreamSerial}`;
    logStreamId = streamId;
    logStreamStatus = 'reconnecting';
    try {
      const [{ invoke }, { listen }] = await Promise.all([import('@tauri-apps/api/core'), import('@tauri-apps/api/event')]);
      logStreamUnlisten ??= await listen<LogStreamSignal>('kuberniva://log-stream', ({ payload }) => handleLogStreamSignal(payload));
      if (logStreamId !== streamId) return;
      await invoke('start_log_stream', {
        request: {
          streamId,
          kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
          context: activeCluster,
          namespace: logTarget.namespace,
          pod: logTarget.pod,
          container: selectedLogContainer || null,
          sinceTime: logSinceTime || new Date().toISOString(),
        },
      });
    } catch (error) {
      if (logStreamId !== streamId) return;
      // Fall back to periodic reads when the stream cannot start.
      logStreamId = '';
      logStreamStatus = 'off';
      if (!logRefreshTimer) logRefreshTimer = window.setInterval(() => loadLogs(), 30_000);
      notify(`Live log streaming is unavailable, refreshing every 30 seconds instead: ${String(error)}`);
    }
  }

  function stopLogStream() {
    if (!logStreamId) return;
    const streamId = logStreamId;
    logStreamId = '';
    logStreamStatus = 'off';
    void import('@tauri-apps/api/core').then(({ invoke }) => invoke('stop_log_stream', { streamId })).catch(() => undefined);
  }

  async function handleLogStreamSignal(signal: LogStreamSignal) {
    if (signal.streamId === argoLogStreamId) {
      void handleArgoLogSignal(signal);
      return;
    }
    if (signal.streamId !== logStreamId) return;
    logStreamStatus = signal.status;
    if (!signal.lines.length) return;
    const wasAtBottom = !logViewport || logViewport.scrollHeight - logViewport.scrollTop - logViewport.clientHeight < 24;
    const previousHeight = logViewport?.scrollHeight || 0;
    const combined = [...logLines, ...signal.lines];
    logLines = combined.length > 5_000 ? combined.slice(-5_000) : combined;
    const lastTimestamp = [...signal.lines].reverse().map(logLineTimestamp).find(Boolean);
    if (lastTimestamp) logSinceTime = lastTimestamp;
    await tick();
    if (!logViewport) return;
    if (wasAtBottom) logViewport.scrollTop = logViewport.scrollHeight;
    else if (combined.length > 5_000) logViewport.scrollTop -= previousHeight - logViewport.scrollHeight;
  }

  async function loadLogs(reset = false) {
    // The last run is finished, so there is nothing newer to ask for.
    if (!logTarget || loadingLogs || (logPrevious && !reset)) return;
    const requestGeneration = ++logRequestGeneration;
    const target = { ...logTarget };
    const clusterId = activeClusterId;
    const context = activeCluster;
    loadingLogs = true;
    const wasAtBottom = !logViewport || logViewport.scrollHeight - logViewport.scrollTop - logViewport.clientHeight < 24;
    const previousHeight = logViewport?.scrollHeight || 0;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const response = await invokeRead<PodLogResponse>('read_pod_logs', {
        request: {
          kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
          context,
          namespace: target.namespace,
          pod: target.pod,
          container: selectedLogContainer || null,
          sinceTime: reset ? null : logSinceTime || null,
          tailLines: reset || !logSinceTime ? 750 : null,
          previous: logPrevious,
        },
      });
      const isStillActive = requestGeneration === logRequestGeneration
        && clusterId === activeClusterId
        && context === activeCluster
        && logTarget?.pod === target.pod
        && logTarget?.namespace === target.namespace;
      if (!isStillActive) return;
      logContainers = response.containers;
      logPorts = response.ports || [];
      selectedLogContainer = response.selectedContainer;
      if (reset) {
        logLines = response.lines;
      } else {
        logLines = appendLogSnapshot(logLines, response.lines);
      }
      const lastTimestamp = [...response.lines].reverse().map(logLineTimestamp).find(Boolean);
      if (lastTimestamp) logSinceTime = lastTimestamp;
      else if (reset) logSinceTime = '';
      if (reset && !logPrevious) void startLogStream();
      await tick();
      if (logViewport) {
        if (wasAtBottom) logViewport.scrollTop = logViewport.scrollHeight;
        else logViewport.scrollTop += logViewport.scrollHeight - previousHeight;
      }
    } catch (error) {
      if (requestGeneration === logRequestGeneration && clusterId === activeClusterId) {
        refreshPermissionsAfterFailure(error, workloadResource);
        if (logPrevious) {
          logPrevious = false;
          notify(/previous terminated container/i.test(String(error)) ? `${target.pod} has not restarted, so there is no earlier run` : `Could not read the previous run: ${plainError(error)}`);
          void startLogStream();
        } else notify(`Could not read logs for ${target.pod}: ${String(error)}`);
      }
    } finally {
      if (requestGeneration === logRequestGeneration) loadingLogs = false;
    }
  }

  $: logStatusLabel = logAllPods ? `All ${logWorkloadPods.length} Pods` : logPrevious ? 'Before the last restart' : logStreamStatus === 'live' ? 'Streaming' : logStreamStatus === 'reconnecting' ? 'Connecting…' : logStreamStatus === 'ended' ? 'Container stopped' : 'Refreshes every 30 seconds';

  /** Switches between the running container and the run before its last restart. */
  function togglePreviousLogs() {
    if (loadingLogs) return;
    logPrevious = !logPrevious;
    if (logPrevious) stopLogStream();
    void loadLogs(true);
  }

  function showAllPodLogs() {
    stopLogStream();
    logAllPods = true;
  }

  function showOnePodLogs() {
    logAllPods = false;
    void loadLogs(true);
  }

  async function copyLogs() {
    const text = logLines.join('\n');
    if (!text) {
      notify('There are no log lines to copy yet');
      return;
    }
    try {
      let copied = false;
      if ('__TAURI_INTERNALS__' in window) {
        const { writeText } = await import('@tauri-apps/plugin-clipboard-manager');
        await writeText(text, { label: 'Kuberniva logs' });
        copied = true;
      } else if (navigator.clipboard?.writeText) {
        try {
          await navigator.clipboard.writeText(text);
          copied = true;
        } catch {
          // Browser previews can deny clipboard access; keep a selection fallback.
        }
      }
      if (!copied) {
        const textarea = document.createElement('textarea');
        textarea.value = text;
        textarea.setAttribute('readonly', '');
        textarea.style.position = 'fixed';
        textarea.style.opacity = '0';
        textarea.style.pointerEvents = 'none';
        document.body.appendChild(textarea);
        textarea.select();
        copied = document.execCommand('copy');
        textarea.remove();
      }
      if (!copied) throw new Error('The system clipboard did not accept the text');
      logsCopied = true;
      if (logCopyResetTimer) window.clearTimeout(logCopyResetTimer);
      logCopyResetTimer = window.setTimeout(() => {
        logsCopied = false;
        logCopyResetTimer = undefined;
      }, 1_800);
      notify(`${logLines.length} log line${logLines.length === 1 ? '' : 's'} copied`);
    } catch (error) {
      notify(`Could not copy logs: ${String(error)}`);
    }
  }

  function logDownloadFilename() {
    const pod = (logTarget?.pod || 'pod').replace(/[^a-zA-Z0-9._-]+/g, '-');
    const container = (selectedLogContainer || 'default').replace(/[^a-zA-Z0-9._-]+/g, '-');
    const timestamp = new Date().toISOString().replace(/[:.]/g, '-');
    return `${pod}_${container}_${timestamp}.log`;
  }

  async function downloadLogs() {
    if (!logLines.length || downloadingLogs) return;
    const content = `${logLines.join('\n')}\n`;
    const lineCount = logLines.length;
    downloadingLogs = true;
    try {
      const { save } = await import('@tauri-apps/plugin-dialog');
      const path = await save({
        defaultPath: logDownloadFilename(),
        filters: [{ name: 'Log file', extensions: ['log', 'txt'] }],
      });
      if (!path) return;
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('save_log_file', { request: { path, content } });
      notify(`Saved ${lineCount} log line${lineCount === 1 ? '' : 's'}`);
    } catch (error) {
      notify(`Could not download logs: ${String(error)}`);
    } finally {
      downloadingLogs = false;
    }
  }

  function logPodKey(object: ResourceObject) {
    return `${object.namespace || singleNamespace(namespace)}\u0000${object.name}`;
  }

  function logTargetKey(target: LogTarget) {
    return `${target.namespace}\u0000${target.pod}`;
  }

  function availableLogPods(primary: ResourceObject, candidates: ResourceObject[]) {
    const pods = new Map<string, ResourceObject>();
    [...candidates, primary].forEach((pod) => pods.set(logPodKey(pod), pod));
    return [...pods.values()].sort((left, right) => logPodKey(left).localeCompare(logPodKey(right)));
  }

  async function namespacePodIndex(resourceNamespace: string, fallback: ResourceObject[]) {
    const podResource = catalog.resources.find((resource) => resource.kind === 'Pod' && resource.namespaced);
    if (!podResource) return fallback;
    const cacheKey = resourceObjectCacheKey(activeClusterId, podResource, resourceNamespace);
    const cachedPods = resourceObjectCache.get(cacheKey);
    if (cachedPods) return cachedPods;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const pods = await invokeRead<ResourceObject[]>('list_resource_objects', {
        request: {
          kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
          context: activeCluster,
          group: podResource.group,
          version: podResource.version,
          kind: podResource.kind,
          plural: podResource.plural,
          namespaced: true,
          namespace: resourceNamespace,
        },
      });
      resourceObjectCache.set(cacheKey, pods);
      return pods.length ? pods : fallback;
    } catch {
      // The selected workload still has its authoritative Pod match list available.
      return fallback;
    }
  }

  async function selectLogPod(object: ResourceObject) {
    const objectNamespace = object.namespace || singleNamespace(namespace);
    if (!objectNamespace) {
      notify('A namespace is required to read pod logs');
      return;
    }
    if (!await mayUsePodSubresource('get', 'log', object)) return;
    logRequestGeneration += 1;
    loadingLogs = false;
    logTarget = { pod: object.name, namespace: objectNamespace };
    logLines = [];
    logSinceTime = '';
    selectedLogContainer = undefined;
    logContainers = [];
    logPorts = [];
    logsCopied = false;
    if (logCopyResetTimer) window.clearTimeout(logCopyResetTimer);
    logCopyResetTimer = undefined;
    await loadLogs(true);
  }

  function selectLogPodByKey(key: string) {
    const pod = logPods.find((candidate) => logPodKey(candidate) === key);
    if (pod) void selectLogPod(pod);
  }

  async function openPodLogsWorkspace(object: ResourceObject, candidates: ResourceObject[] = [], scopeLabel = 'Pod', workloadPods: ResourceObject[] = []) {
    closeLogs(false);
    const workspaceGeneration = logWorkspaceGeneration;
    stopOverviewRefresh();
    // Logs live in the Workloads inspector so the workload-type rail and the
    // selected object list remain available while an operator follows a stream.
    closeYamlEditor();
    logPods = availableLogPods(object, candidates);
    logScopeLabel = scopeLabel;
    logWorkloadPods = workloadPods;
    selectedResource = null;
    relatedPods = null;
    relatedObject = null;
    clusterPickerOpen = false;
    namespaceOpen = false;
    if (activeView !== 'Workloads') {
      const podResource = catalog.resources.find((resource) => resource.category === 'Workloads' && resource.kind === 'Pod');
      if (podResource) {
        workloadResource = podResource;
        workloadObjects = logPods;
        clearWorkloadObjectSelection();
        workloadSearch = '';
      }
      closeEditor(false);
      activeView = 'Workloads';
      if (podResource && activeClusterId) {
        resourceObjectCache.set(resourceObjectCacheKey(activeClusterId, podResource, namespace), logPods);
        markLiveDataAvailable(podResource, activeClusterId, namespace, 'Workloads');
        startLiveObjectRefresh();
      }
    }
    workloadDetailMode = 'logs';
    await selectLogPod(object);
    if (workspaceGeneration !== logWorkspaceGeneration || activeView !== 'Workloads' || !logTarget) return;
    // The desktop app streams logs live; the browser preview has no stream and polls instead.
    if (!('__TAURI_INTERNALS__' in window)) logRefreshTimer = window.setInterval(() => loadLogs(), 30_000);
  }

  async function openPodLogs(object: ResourceObject, candidates: ResourceObject[] = [], scopeLabel = 'Pod') {
    if (openingLogsTarget) return;
    const openingKey = logOpeningKey('Pod', object);
    openingLogsTarget = { key: openingKey, label: `Pod · ${object.name}` };
    await tick();
    try {
      if (openingLogsTarget?.key !== openingKey) return;
      await openPodLogsWorkspace(object, candidates, scopeLabel);
    } finally {
      if (openingLogsTarget?.key === openingKey) openingLogsTarget = null;
    }
  }

  /** Opens an object's details; history waits until they are in place. */
  async function openObject(resource: ResourceDescriptor, object: ResourceObject, tab?: DetailTab) {
    navBusy += 1;
    try {
      await openObjectDetails(resource, object, tab);
      await tick();
    } finally {
      navBusy -= 1;
      scheduleVisit();
    }
  }

  async function openObjectDetails(resource: ResourceDescriptor, object: ResourceObject, tab?: DetailTab) {
    window.clearTimeout(rowOpenTimer);
    // The tab you are on stays when you move to the next object of the same kind.
    const nextTab = tab ?? (editorResource && resourceKey(editorResource) === resourceKey(resource) ? detailTab : 'overview');
    rowCursor = '';
    if (activeView === 'Workloads' || activeView === 'Resources') {
      if (editorObject && rowKey(editorObject) === rowKey(object) && editorResource && resourceKey(editorResource) === resourceKey(resource) && !loadingEditor) {
        if (tab) await selectDetailTab(tab);
        return;
      }
      closeYamlEditor();
      if (nextTab === 'yaml') {
        if (workloadDetailMode === 'logs') closeWorkloadLogs();
        await Promise.all([openResourceEditor(resource, object), openYamlEditor(resource, object)]);
        return;
      }
    }
    if (resource.kind === 'Secret' || resource.kind === 'ConfigMap' || resource.kind === 'Certificate') {
      await openResourceEditor(resource, object);
      return;
    }
    // In the Workloads workspace every object first opens its live detail pane.
    // Logs and terminal access are deliberate actions from there; a Deployment
    // is never itself a log source.
    if (activeView === 'Workloads' && resource.category === 'Workloads') {
      closeWorkloadLogs();
      await openResourceEditor(resource, object);
      const stillHere = editorResource === resource && editorObject && rowKey(editorObject) === rowKey(object);
      if (stillHere && nextTab === 'logs' && editorPermissionSet.canViewLogs) await openWorkloadLogs(resource, object);
      if (stillHere && nextTab === 'terminal' && editorPermissionSet.canExec) await openWorkloadTerminal(resource, object);
      if (stillHere && nextTab === 'files' && editorPermissionSet.canExec && (resource.kind === 'Pod' || POD_OWNER_KINDS.has(resource.kind))) workloadDetailMode = 'files';
      return;
    }
    if (resource.kind === 'Pod') {
      const candidatePods = workloadObjects.some((candidate) => logPodKey(candidate) === logPodKey(object))
        ? workloadObjects
        : resourceObjects;
      await openPodLogs(object, candidatePods, 'Pod');
      return;
    }
    const workloadKindsWithPodSelectors = new Set(['Deployment', 'StatefulSet', 'DaemonSet', 'ReplicaSet', 'ReplicationController', 'Job']);
    if (resource.category !== 'Workloads' || !workloadKindsWithPodSelectors.has(resource.kind)) {
      if (activeView === 'Resources') {
        await openResourceEditor(resource, object);
        return;
      }
      await openYamlEditor(resource, object);
      return;
    }
    await openResourceEditor(resource, object);
  }

  onDestroy(() => {
    stopWorkloadPaneResize?.();
    removeVisualQaRecoveryControl?.();
    rememberActiveClusterSession();
    persistWorkspace();
    closeLogs();
    stopOverviewRefresh();
    stopLiveObjectRefresh();
    resourceWatchUnlisten?.();
    liveFeedUnlisten?.();
    logStreamUnlisten?.();
    stopLogStream();
    stopUpdateMenuListening?.();
    window.removeEventListener('focus', maybeCheckForUpdates);
    document.removeEventListener('visibilitychange', maybeCheckForUpdates);
    if (argoTreeTimer) window.clearInterval(argoTreeTimer);
    if (topologyTimer) window.clearInterval(topologyTimer);
    if (updatePollTimer) window.clearInterval(updatePollTimer);
    if (overviewClockTimer) window.clearInterval(overviewClockTimer);
    stopLiveFeed();
    resourceWatchUnlisten = undefined;
    stopWindowFocusListening?.();
    stopWindowFocusListening = undefined;
  });

  onMount(() => {
    if (import.meta.env.DEV && visualQaRecoveryEnabled) {
      void import('./dev/visual-qa-fixtures').then((fixtures) => {
        const statusbar = document.querySelector<HTMLElement>('.workspace-statusbar');
        if (statusbar) removeVisualQaRecoveryControl = fixtures.installRecoveryControl(statusbar, () => handleSystemResumed());
      });
    }
    applyTheme(loadThemePreference());
    // The native window starts hidden; reveal it once the zoomed first frame is painted.
    void applyUiScale(loadUiScalePreference(), false).finally(revealWindow);
    recentResourceKeys = loadRecentResourceKeys();
    cliHistory = loadCliHistory();
    void loadAppVersion();
    updateCheckTimer = window.setTimeout(() => void checkForUpdates(true), 8_000);
    void setupUpdateChecks();
    resourceNavigatorWidth = loadPaneSize(resourceNavigatorWidthStorageKey, 272, 220, 440);
    resourceObjectPaneWidth = loadPaneSize(resourceObjectPaneWidthStorageKey, 300, 180, 520);
    workloadListPercent = loadPaneSize(workloadPaneStorageKey, 38, 25, 70);
    logSidebarWidth = loadPaneSize(layoutStorageKeys.logSidebar, 258, 180, 520);
    argoListPercent = loadPaneSize(layoutStorageKeys.argoList, 60, 30, 75);
    columnWidths = loadColumnWidths();
    void restoreWorkspace();
    void refreshPortForwards();
    void setupWindowFocusListener();
    resourceWatchListenerReady = setupResourceWatchListener();
    void setupLiveFeedListener();
    const closeFloatingMenus = (event: PointerEvent) => {
      const target = event.target instanceof Element ? event.target : null;
      if (!target?.closest('.cluster-selector')) clusterPickerOpen = false;
      if (!target?.closest('.namespace-picker')) namespaceOpen = false;
      if (!target?.closest('.favorite-context-menu, .favorite-shortcut, .cluster-rail-item, .favorite-card-open')) favoriteContextMenu = null;
      if (!target?.closest('.object-more')) objectMenuOpen = false;
    };
    const closeFloatingMenusOnEscape = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        openCommandSearch();
        return;
      }
      if (event.ctrlKey && !event.metaKey && event.key === 'Tab') {
        event.preventDefault();
        cycleClusterTab(event.shiftKey ? -1 : 1);
        return;
      }
      if ((event.metaKey || event.ctrlKey) && !event.shiftKey && !event.altKey && /^[1-9]$/.test(event.key)) {
        const favorite = favoriteClusters[Number(event.key) - 1];
        if (favorite) {
          event.preventDefault();
          favoriteContextMenu = null;
          if (favorite.id !== activeClusterId) void selectCluster(favorite.id);
          return;
        }
      }
      if (event.metaKey || event.ctrlKey) {
        if (event.key === '+' || event.key === '=') {
          event.preventDefault();
          adjustUiScale(0.05);
          return;
        }
        if (event.key === '-') {
          event.preventDefault();
          adjustUiScale(-0.05);
          return;
        }
        if (event.key === '0') {
          event.preventDefault();
          void applyUiScale(1);
          return;
        }
      }
      const target = event.target instanceof HTMLElement ? event.target : null;
      const typing = Boolean(target?.closest('input, textarea, select, [contenteditable="true"]'));
      const blocked = commandOpen || kubeconfigOpen || Boolean(deletionTarget) || Boolean(argoDialog) || updateDialogOpen || clusterPickerOpen || namespaceOpen;
      if ((event.metaKey || event.ctrlKey) && !event.shiftKey && !event.altKey && (event.key === '[' || event.key === ']') && !blocked) {
        event.preventDefault();
        void goHistory(event.key === '[' ? -1 : 1);
        return;
      }
      const inList = (activeView === 'Workloads' || activeView === 'Resources') && !blocked && !typing && !configModalOpen && !event.metaKey && !event.ctrlKey && !event.altKey;
      if (inList && (event.key === 'ArrowDown' || event.key === 'ArrowUp') && !target?.closest('[role="separator"], [role="menu"], [role="listbox"], .workload-inspector, .resource-inspector, .sidebar')) {
        event.preventDefault();
        stepObject(event.key === 'ArrowDown' ? 1 : -1);
        return;
      }
      if (inList && event.key === 'Enter' && rowCursor && listedResource) {
        const object = listedObjects.find((candidate) => rowKey(candidate) === rowCursor);
        if (object) {
          event.preventDefault();
          void openObject(listedResource, object);
        }
        return;
      }
      if (event.key !== 'Escape') return;
      if (inList && editorObject && !objectMenuOpen && !favoriteContextMenu && !target?.closest('.cli-drawer')) {
        closeDetails();
        return;
      }
      if (favoriteContextMenu) {
        favoriteContextMenu = null;
        return;
      }
      if (configModalOpen && !commandOpen && !deletionTarget && !(typing && yamlDocked)) {
        requestCloseConfigEditor();
        return;
      }
      if (commandOpen) {
        commandOpen = false;
        commandQuery = '';
      }
      closeSidebarTypeMenus();
    };
    const schedulePendingAfterClick = () => {
      if (resumeRecoveryPending || resourceWatchRefreshPending) schedulePendingResumeRecovery();
    };
    window.addEventListener('pointerdown', closeFloatingMenus);
    window.addEventListener('keydown', closeFloatingMenusOnEscape);
    window.addEventListener('click', schedulePendingAfterClick);
    const handleVisibilityChange = () => {
      if (document.visibilityState === 'hidden') {
        lastHiddenAt = Date.now();
        return;
      }
      const hiddenDuration = lastHiddenAt ? Date.now() - lastHiddenAt : 0;
      lastHiddenAt = 0;
      resumeBackendAfterAway(hiddenDuration);
      queueLiveResumeRecovery(hiddenDuration);
    };
    const handleWindowFocus = () => {
      const hiddenDuration = lastHiddenAt ? Date.now() - lastHiddenAt : 0;
      lastHiddenAt = 0;
      resumeBackendAfterAway(hiddenDuration);
      queueLiveResumeRecovery(hiddenDuration);
    };
    const handleNetworkOnline = () => {
      if ('__TAURI_INTERNALS__' in window) void import('@tauri-apps/api/core').then(({ invoke }) => invoke('resume_live_connections')).catch(() => undefined);
      queueLiveResumeRecovery();
    };
    // Sleep is detected by the backend from its clocks; a throttled background
    // webview timer would report false wake-ups.
    let stopSystemResumeListening: (() => void) | undefined;
    if ('__TAURI_INTERNALS__' in window) {
      void import('@tauri-apps/api/event')
        .then(({ listen }) => listen('kuberniva://system-resumed', () => handleSystemResumed()))
        .then((unlisten) => (stopSystemResumeListening = unlisten))
        .catch(() => undefined);
    }
    document.addEventListener('visibilitychange', handleVisibilityChange);
    window.addEventListener('focus', handleWindowFocus);
    window.addEventListener('online', handleNetworkOnline);
    return () => {
      window.removeEventListener('pointerdown', closeFloatingMenus);
      window.removeEventListener('keydown', closeFloatingMenusOnEscape);
      window.removeEventListener('click', schedulePendingAfterClick);
      document.removeEventListener('visibilitychange', handleVisibilityChange);
      window.removeEventListener('focus', handleWindowFocus);
      window.removeEventListener('online', handleNetworkOnline);
      stopSystemResumeListening?.();
      if (resumeRecoveryTimer) window.clearTimeout(resumeRecoveryTimer);
      resumeRecoveryTimer = undefined;
      if (updateCheckTimer) window.clearTimeout(updateCheckTimer);
      if (workspaceActivityTimer) clearTimeout(workspaceActivityTimer);
      clearSignInHint();
      if (toastTimer) clearTimeout(toastTimer);
    };
  });

  function readStoredCatalogs(): Record<string, ClusterCatalog> {
    try {
      const parsed = JSON.parse(window.localStorage.getItem(catalogStorageKey) || '{}');
      return parsed && typeof parsed === 'object' ? parsed : {};
    } catch {
      return {};
    }
  }

  function loadStoredCatalog(clusterId: string) {
    const stored = readStoredCatalogs()[clusterId];
    return stored && Array.isArray(stored.resources) && Array.isArray(stored.namespaces) ? stored : null;
  }

  function storeCatalog(clusterId: string, value: ClusterCatalog | null) {
    const { [clusterId]: _previous, ...others } = readStoredCatalogs();
    const entries = Object.entries(others).slice(-(storedCatalogLimit - 1));
    if (value) entries.push([clusterId, value]);
    try {
      window.localStorage.setItem(catalogStorageKey, JSON.stringify(Object.fromEntries(entries)));
    } catch {
      // The cache only speeds up the next launch; live discovery remains authoritative.
    }
  }

  function startClusterViewLoads() {
    const liveFeeds = '__TAURI_INTERNALS__' in window;
    if (activeView === 'Overview') {
      if (liveFeeds) {
        loadingOverview = !clusterOverview;
        void syncLiveFeed();
      } else {
        void loadClusterOverview();
        startOverviewRefresh();
      }
    } else if (activeView === 'Events') {
      if (liveFeeds) void syncLiveFeed();
      else void loadClusterEvents(true);
    } else if (activeView === 'Argo CD') {
      void loadArgoApps(true).then(() => syncLiveFeed());
    } else if (activeView === 'Helm') {
      void loadHelmReleases(true);
    } else if (activeView === 'Topology') {
      void loadTopology(true);
    } else if (activeView === 'OCM') {
      void loadOcm(true).then(() => syncLiveFeed());
    }
  }

  async function loadCluster(cluster: Cluster, force = false) {
    stopLiveFeed();
    const connectionGeneration = ++connectionRequestGeneration;
    refreshViewGeneration += 1;
    refreshingCluster = false;
    // A Pod name belongs to exactly one cluster context. Never carry its stream across a switch.
    resourceRequestGeneration += 1;
    workloadRequestGeneration += 1;
    overviewRequestGeneration += 1;
    eventsRequestGeneration += 1;
    loadingOverview = false;
    loadingEvents = false;
    stopLiveObjectRefresh();
    clearLiveDataFreshness();
    clearResourceObjectSelection();
    resourceObjects = [];
    workloadObjects = [];
    relatedPods = null;
    relatedObject = null;
    selectedResource = null;
    loadingObjects = false;
    loadingWorkloads = false;
    closeLogs();
    closeEditor();
    closeYamlEditor();
    clusterPickerOpen = false;
    namespaceOpen = false;
    catalogPermissionsReady = false;
    permissionError = '';
    permissionRequestsInFlight = 0;
    loadingPermissions = false;
    activeClusterId = cluster.id;
    activeCluster = cluster.name;
    activeKubeconfigPath = cluster.kubeconfigPath;
    liveDataStatus = 'loading';
    liveDataStatusMessage = 'Waiting for live data';
    resumeRecoveryPending = false;
    resumeRecoveryContext = null;
    if (eventsClusterId !== cluster.id) {
      clusterEvents = [];
      eventsObservedAt = '';
      eventsError = '';
      eventsClusterId = '';
    }
    restoreClusterSession(cluster);
    catalogError = '';
    overviewError = '';
    selectedResource = null;
    const cachedCatalog = catalogCache.get(cluster.id);
    if (cachedCatalog && !force) {
      catalog = cachedCatalog;
      void loadCatalogPermissions();
      updateCluster(cluster.id, { status: 'Connected', tone: 'green' });
      notify(`Switched to ${cluster.name} · ${catalog.resources.length} resources`);
      startClusterViewLoads();
      return;
    }

    // Show the last known catalog immediately; discovery below confirms or replaces it.
    const storedCatalog = force ? null : loadStoredCatalog(cluster.id);
    catalog = storedCatalog || { context: cluster.name, namespaces: [], resources: [] };
    loadingCatalog = !storedCatalog;
    updateCluster(cluster.id, { status: 'Connecting', tone: 'blue' });
    if (storedCatalog) {
      void loadCatalogPermissions();
      startClusterViewLoads();
    }
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const sourcePath = cluster.kubeconfigPath || kubeconfigPath || null;
      const discovered = await invokeRead<ClusterCatalog>('discover_cluster_catalog', { kubeconfigPath: sourcePath, context: cluster.name });
      if (activeClusterId !== cluster.id || connectionGeneration !== connectionRequestGeneration) return;
      catalogCache.set(cluster.id, discovered);
      storeCatalog(cluster.id, discovered);
      updateCluster(cluster.id, { status: 'Connected', tone: 'green' });
      if (storedCatalog && JSON.stringify(storedCatalog) === JSON.stringify(discovered)) return;
      catalog = discovered;
      void loadCatalogPermissions();
      notify(`Connected to ${cluster.name} · ${catalog.resources.length} resources discovered`);
      if (!storedCatalog) startClusterViewLoads();
    } catch (error) {
      if (activeClusterId !== cluster.id || connectionGeneration !== connectionRequestGeneration) return;
      catalogError = String(error);
      updateCluster(cluster.id, { status: 'Connection failed', tone: 'red' });
      notify(`Could not connect to ${cluster.name}: ${catalogError}`);
    } finally {
      if (activeClusterId === cluster.id && connectionGeneration === connectionRequestGeneration) loadingCatalog = false;
    }
  }

  // ── Cluster tabs: every opened cluster gets a tab that remembers its page ───────────────
  type ClusterTab = { clusterId: string; view: View; type?: string; label?: string };
  const clusterTabsKey = 'kuberniva.cluster-tabs.v1';
  const TAB_VIEWS = new Set<View>(['Overview', 'Topology', 'Events', 'Argo CD', 'Helm', 'OCM', 'Workloads', 'Resources']);
  let clusterTabs: ClusterTab[] = (() => {
    try {
      const saved = JSON.parse(window.localStorage.getItem(clusterTabsKey) || '[]');
      return Array.isArray(saved) ? saved.filter((tab) => tab && typeof tab.clusterId === 'string') : [];
    } catch { return []; }
  })();
  let switchingTab = false;

  function saveClusterTabs() {
    try { window.localStorage.setItem(clusterTabsKey, JSON.stringify(clusterTabs)); } catch { /* Optional layout preference. */ }
  }

  // The cluster on screen always has a tab, and its tab follows the page you are on.
  $: if (activeClusterId && clusters.some((cluster) => cluster.id === activeClusterId) && !clusterTabs.some((tab) => tab.clusterId === activeClusterId)) {
    clusterTabs = [...clusterTabs, { clusterId: activeClusterId, view: TAB_VIEWS.has(activeView) ? activeView : 'Overview' }];
    saveClusterTabs();
  }
  $: tabType = sidebarCurrentType ? resourceKey(sidebarCurrentType) : areaPage;
  $: tabLabel = areaPage || (sidebarCurrentType ? kindLabel(sidebarCurrentType) : activeViewTitle);
  $: if (!switchingTab && activeClusterId && TAB_VIEWS.has(activeView) && clusterTabs.some((tab) => tab.clusterId === activeClusterId && (tab.view !== activeView || tab.type !== tabType || tab.label !== tabLabel))) {
    clusterTabs = clusterTabs.map((tab) => (tab.clusterId === activeClusterId ? { ...tab, view: activeView, type: tabType, label: tabLabel } : tab));
    saveClusterTabs();
  }
  // Tabs for clusters that were removed from the workspace disappear.
  $: visibleClusterTabs = clusterTabs.filter((tab) => clusters.some((cluster) => cluster.id === tab.clusterId));

  async function switchClusterTab(tab: ClusterTab) {
    if (tab.clusterId === activeClusterId || switchingTab) return;
    switchingTab = true;
    try {
      await selectCluster(tab.clusterId);
      if (tab.view === 'Overview' || activeClusterId !== tab.clusterId) return;
      await tick();
      const type = tab.type ? accessibleCatalogResources.find((resource) => resourceKey(resource) === tab.type) : null;
      if (type) await openSidebarType(type);
      else if (tab.view === 'Resources' && tab.type && (tab.type === 'Workloads' || (tab.type === ESO_AREA && esoResources.length > 0) || resourceTreeSections.some((section) => section.title === tab.type))) await openAreaPage(tab.type);
      else if (tab.view === 'Resources' && tab.label === 'Custom Resources') await openResourcesHome(true);
      else await navigateTo(tab.view);
    } finally {
      switchingTab = false;
    }
  }

  function closeClusterTab(clusterId: string) {
    const index = visibleClusterTabs.findIndex((tab) => tab.clusterId === clusterId);
    const remaining = visibleClusterTabs.filter((tab) => tab.clusterId !== clusterId);
    clusterTabs = clusterTabs.filter((tab) => tab.clusterId !== clusterId);
    saveClusterTabs();
    if (clusterId === activeClusterId && remaining.length) void switchClusterTab(remaining[Math.min(index, remaining.length - 1)]);
  }

  /** ⌃Tab / ⌃⇧Tab move between tabs, like a browser. */
  function cycleClusterTab(direction: 1 | -1) {
    if (visibleClusterTabs.length < 2) return;
    const index = Math.max(0, visibleClusterTabs.findIndex((tab) => tab.clusterId === activeClusterId));
    void switchClusterTab(visibleClusterTabs[(index + direction + visibleClusterTabs.length) % visibleClusterTabs.length]);
  }

  async function selectCluster(id: string) {
    const cluster = clusters.find((candidate) => candidate.id === id);
    if (!cluster) return;
    rememberActiveClusterSession();
    clusterPickerOpen = false;
    stopOverviewRefresh();
    closeEditor();
    closeYamlEditor();
    selectedResource = null;
    nodeDetailTab = 'Overview';
    activeView = 'Overview';
    await loadCluster(cluster);
  }

  function deletionTargetName(target = deletionTarget) {
    if (!target) return '';
    if (target.type === 'resource') return target.object.name;
    if (target.type === 'bulk-resource') return `${target.objects.length} ${target.resource.kind} objects`;
    return target.cluster.name;
  }

  function bulkDeletionObjectLabel(target: DeletionTarget | null, object: ResourceObject) {
    if (!target || target.type !== 'bulk-resource') return object.name;
    const objectNamespace = object.namespace || singleNamespace(target.namespaceScope);
    return objectNamespace ? `${objectNamespace}/${object.name}` : object.name;
  }

  function beginDeletionFocus() {
    deletionReturnFocus = typeof document !== 'undefined' && document.activeElement instanceof HTMLElement
      ? document.activeElement
      : null;
    void tick().then(() => deletionDialog?.focus());
  }

  function restoreDeletionFocus() {
    const previous = deletionReturnFocus;
    deletionReturnFocus = null;
    void tick().then(() => {
      if (previous?.isConnected) {
        previous.focus();
        return;
      }
      document.querySelector<HTMLElement>('.resource-object-columns input, .workload-object-list-header input')?.focus();
    });
  }

  function requestResourceDeletion(resource: ResourceDescriptor, object: ResourceObject) {
    if (savingEditor || loadingEditor) return;
    const view = activeView === 'Resources' || activeView === 'Workloads' ? activeView : null;
    if (!activeClusterId || !view) return;
    deletionTarget = {
      type: 'resource',
      resource,
      object: { ...object },
      clusterId: activeClusterId,
      cluster: activeCluster,
      kubeconfigPath: activeKubeconfigPath || kubeconfigPath || undefined,
      namespaceScope: namespace,
      view,
    };
    bulkDeleteProgress = null;
    deletionStep = 1;
    beginDeletionFocus();
  }

  function requestBulkResourceDeletion(resource: ResourceDescriptor, objects = selectedResourceObjects) {
    if (deletingResource || loadingEditor || savingEditor || loadingYaml || savingYaml || objects.length < 1) return;
    const view = activeView === 'Resources' || activeView === 'Workloads' ? activeView : null;
    if (!activeClusterId || !view) return;
    deletionTarget = {
      type: 'bulk-resource',
      resource,
      objects: objects.map((object) => ({ ...object })),
      namespaceScope: namespace,
      clusterId: activeClusterId,
      cluster: activeCluster,
      kubeconfigPath: activeKubeconfigPath || kubeconfigPath || undefined,
      view,
    };
    bulkDeleteProgress = null;
    deletionStep = 1;
    beginDeletionFocus();
  }

  function requestClusterRemoval(cluster: Cluster) {
    deletionTarget = { type: 'cluster', cluster };
    deletionStep = 1;
    beginDeletionFocus();
  }

  function removeCluster(id: string) {
    const cluster = clusters.find((candidate) => candidate.id === id);
    if (cluster) requestClusterRemoval(cluster);
  }

  function cancelDeletion() {
    if (deletingResource) return;
    deletionTarget = null;
    bulkDeleteProgress = null;
    deletionStep = 1;
    restoreDeletionFocus();
    schedulePendingResumeRecovery();
  }

  function continueDeletion() {
    deletionStep = 2;
    void tick().then(() => deletionConfirmButton?.focus());
  }

  function handleDeletionDialogKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      cancelDeletion();
      return;
    }
    if (event.key !== 'Tab' || !deletionDialog) return;
    const focusable = [...deletionDialog.querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled), [tabindex]:not([tabindex="-1"])')];
    if (!focusable.length) return;
    const first = focusable[0];
    const last = focusable[focusable.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }

  async function confirmDeletion() {
    const target = deletionTarget;
    if (!target || deletionStep !== 2 || deletingResource) return;
    if (target.type === 'resource') await deleteResourceTarget(target);
    else if (target.type === 'bulk-resource') await deleteBulkResourceObjects(target);
    else await removeClusterContext(target.cluster);
  }

  async function removeClusterContext(cluster: Cluster) {
    const currentCluster = clusters.find((candidate) => candidate.id === cluster.id);
    if (!currentCluster || currentCluster.name !== cluster.name || currentCluster.kubeconfigPath !== cluster.kubeconfigPath) {
      notify('Context removal canceled because the tracked cluster changed.');
      deletionTarget = null;
      deletionStep = 1;
      restoreDeletionFocus();
      return;
    }
    deletingResource = true;
    try {
      const wasActive = activeClusterId === cluster.id;
      clusters = clusters.filter((candidate) => candidate.id !== cluster.id);
      catalogCache.delete(cluster.id);
      storeCatalog(cluster.id, null);
      clusterSessionCache.delete(cluster.id);
      const { [cluster.id]: _removedNamespace, ...remainingNamespaces } = persistedClusterNamespaces;
      persistedClusterNamespaces = remainingNamespaces;
      favoriteClusterIds = favoriteClusterIds.filter((id) => id !== cluster.id);
      const { [cluster.id]: _removedFavoriteName, ...remainingFavoriteNames } = favoriteClusterNames;
      favoriteClusterNames = remainingFavoriteNames;
      clearClusterObjectCache(cluster.id);
      cliTabs.filter((tab) => tab.clusterId === cluster.id).forEach((tab) => void stopCliRun(tab.runId));
      cliTabs = cliTabs.filter((tab) => tab.clusterId !== cluster.id);
      if (wasActive) {
        resourceRequestGeneration += 1;
        workloadRequestGeneration += 1;
        loadingObjects = false;
        loadingWorkloads = false;
        stopOverviewRefresh();
        stopLiveObjectRefresh();
        clearLiveDataFreshness();
        resourceObjects = [];
        workloadObjects = [];
        relatedPods = null;
        relatedObject = null;
        clearResourceObjectSelection();
        closeLogs();
        activeClusterId = '';
        activeCluster = clusters.length ? 'Select a cluster' : 'No cluster connected';
        activeKubeconfigPath = undefined;
        catalog = { context: '', namespaces: [], resources: [] };
        clusterOverview = null;
        clusterEvents = [];
        eventsObservedAt = '';
        eventsError = '';
        eventsClusterId = '';
        selectedResource = null;
        clearResourceObjectSelection();
        closeEditor();
        closeYamlEditor();
        activeView = clusters.length ? 'Clusters' : 'Overview';
      }
      if (!clusters.length) {
        connectedKubeconfig = false;
        sourceConfigured = kubeconfigSources.length > 0;
        if (!kubeconfigSources.length) kubeconfigPath = '';
      }
      persistWorkspace();
      notify(`Removed ${cluster.name}. The source kubeconfig was not changed.`);
    } catch (error) {
      notify(`Could not remove ${cluster.name}: ${String(error)}`);
    } finally {
      deletingResource = false;
      deletionTarget = null;
      deletionStep = 1;
      restoreDeletionFocus();
      schedulePendingResumeRecovery();
    }
  }

  async function refreshActiveCluster() {
    await refreshCurrentView();
  }

  async function connectKubeconfig() {
    loadingCatalog = true;
    try {
      if (!('__TAURI_INTERNALS__' in window)) {
        throw new Error('Kubeconfig connections are available in the desktop app');
      } else {
        const { invoke } = await import('@tauri-apps/api/core');
        const summary = await invoke<KubeconfigSummary>('read_kubeconfig_contexts', { kubeconfigPath: kubeconfigPath || null });
        if (!summary.contexts.length) throw new Error('No contexts found in this kubeconfig');
        const clusterCountBeforeAdd = clusters.length;
        rememberKubeconfigSource(kubeconfigPath);
        applyKubeconfigSummary(summary, kubeconfigPath);
        sourceConfigured = true;
        persistWorkspace();
        await navigateTo('Clusters');
        closeKubeconfigModal(true);
        const addedCount = clusters.length - clusterCountBeforeAdd;
        notify(`${addedCount > 0 ? `${addedCount} new context${addedCount === 1 ? '' : 's'} added` : 'Source refreshed'} · ${clusters.length} context${clusters.length === 1 ? '' : 's'} tracked locally.`);
      }
    } catch (error) {
      notify(`Could not connect: ${String(error)}`);
    } finally {
      loadingCatalog = false;
    }
  }

  async function importPastedKubeconfig() {
    const content = pastedKubeconfig.trim();
    if (!content) {
      notify('Paste kubeconfig YAML before importing');
      return;
    }
    loadingCatalog = true;
    try {
      if (!('__TAURI_INTERNALS__' in window)) {
        throw new Error('Pasted kubeconfig import is available in the desktop app');
      }
      const { invoke } = await import('@tauri-apps/api/core');
      const summary = await invoke<KubeconfigSummary>('import_pasted_kubeconfig', { content });
      if (!summary.contexts.length) throw new Error('No contexts found in the pasted kubeconfig');
      const savedSource = summary.contexts[0]?.sourcePath;
      if (!savedSource) throw new Error('The pasted kubeconfig could not be saved locally');

      const clusterCountBeforeAdd = clusters.length;
      kubeconfigPath = savedSource;
      rememberKubeconfigSource(savedSource);
      applyKubeconfigSummary(summary, savedSource);
      sourceConfigured = true;
      persistWorkspace();
      await navigateTo('Clusters');
      closeKubeconfigModal(true);
      const addedCount = clusters.length - clusterCountBeforeAdd;
      notify(`${addedCount > 0 ? `${addedCount} new context${addedCount === 1 ? '' : 's'} imported` : 'Pasted source refreshed'} · ${clusters.length} context${clusters.length === 1 ? '' : 's'} tracked locally.`);
    } catch (error) {
      notify(`Could not import kubeconfig: ${String(error)}`);
    } finally {
      loadingCatalog = false;
    }
  }

  async function syncKubeconfigSources() {
    if (!kubeconfigSources.length) {
      notify('Add a kubeconfig file or folder before syncing');
      return;
    }
    loadingCatalog = true;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const results = await Promise.allSettled(kubeconfigSources.map((source) =>
        invoke<KubeconfigSummary>('read_kubeconfig_contexts', { kubeconfigPath: source || null }),
      ));
      let syncedSourceCount = 0;
      results.forEach((result, index) => {
        if (result.status !== 'fulfilled') return;
        applyKubeconfigSummary(result.value, kubeconfigSources[index], true);
        syncedSourceCount += 1;
      });
      if (!syncedSourceCount) {
        const firstFailure = results.find((result) => result.status === 'rejected');
        throw new Error(firstFailure && firstFailure.status === 'rejected' ? String(firstFailure.reason) : 'No source could be read');
      }
      sourceConfigured = true;
      persistWorkspace();
      notify(`Synced ${syncedSourceCount} source${syncedSourceCount === 1 ? '' : 's'} · ${clusters.length} context${clusters.length === 1 ? '' : 's'} tracked locally.`);
    } catch (error) {
      notify(`Could not sync kubeconfig sources: ${String(error)}`);
    } finally {
      loadingCatalog = false;
    }
  }

  async function openResource(resource: ResourceDescriptor, options: { silent?: boolean } = {}) {
    const silent = options.silent === true;
    const requestGeneration = ++resourceRequestGeneration;
    const requestClusterId = activeClusterId;
    const requestNamespace = namespace;
    const requestView = activeView;
    const requestResourceKey = resourceKey(resource);
    if (!silent) loadingObjects = true;
    if (!await mayListResource(resource)) {
      if (requestGeneration === resourceRequestGeneration && requestClusterId === activeClusterId && requestNamespace === namespace) {
        selectedResource = null;
        resourceObjects = [];
        loadingObjects = false;
        liveDataStatus = 'loaded';
        liveDataStatusMessage = 'This resource type is not available to the current identity';
      }
      return;
    }
    if (requestGeneration !== resourceRequestGeneration || requestClusterId !== activeClusterId || requestNamespace !== namespace || requestView !== activeView) {
      if (requestGeneration === resourceRequestGeneration && !silent) loadingObjects = false;
      return;
    }
    const previousResourceKey = selectedResource ? resourceKey(selectedResource) : '';
    if (!silent && previousResourceKey !== requestResourceKey) {
      if (activeClusterId && selectedResource) clearLiveDataFreshness(activeClusterId, selectedResource, namespace);
      clearResourceObjectSelection();
    }
    if (!silent) {
      rememberRecentResource(resource);
      closeEditor();
      closeYamlEditor();
    }
    selectedResource = resource;
    if (!silent && activeView === 'Resources') {
      liveDataStatus = 'loading';
      liveDataStatusMessage = 'Loading live data';
    }
    if (!silent) {
      relatedPods = null;
      relatedObject = null;
    }
    const cacheKey = resourceObjectCacheKey(requestClusterId, resource, requestNamespace);
    const cachedObjects = resourceObjectCache.get(cacheKey);
    if (cachedObjects) {
      resourceObjects = cachedObjects;
      reconcileResourceObjectSelection(cachedObjects);
      loadingObjects = false;
      if (requestView === 'Resources') markLiveDataAvailable(resource, requestClusterId, requestNamespace, 'Resources');
      if (!silent && activeView === 'Resources') startLiveObjectRefresh();
      return;
    }
    if (!silent) {
      loadingObjects = true;
      resourceObjects = [];
    }
    try {
      if (!('__TAURI_INTERNALS__' in window) && !visualQaRecoveryEnabled) {
        throw new Error('Resource listing is available in the desktop app');
      } else {
        const { invoke } = await import('@tauri-apps/api/core');
        const snapshot = await invokeRead<ResourceSnapshot>('list_resource_snapshot', {
          request: {
            kubeconfigPath: activeKubeconfigPath || kubeconfigPath || null,
            context: activeCluster,
            group: resource.group,
            version: resource.version,
            kind: resource.kind,
            plural: resource.plural,
            namespaced: resource.namespaced,
            namespace: requestNamespace,
          },
        });
        const response = snapshot.items;
        if (requestGeneration !== resourceRequestGeneration
          || requestClusterId !== activeClusterId
          || requestNamespace !== namespace
          || requestView !== activeView
          || !selectedResource
          || resourceKey(selectedResource) !== requestResourceKey) return;
        resourceObjects = response;
        resourceObjectCache.set(cacheKey, response);
      resourceSnapshotVersions.set(cacheKey, snapshot.resourceVersion);
        rememberTableColumns(cacheKey, snapshot.columns);
        reconcileResourceObjectSelection(response);
        markLiveDataAvailable(resource, requestClusterId, requestNamespace, 'Resources');
        if (!silent && activeView === 'Resources') startLiveObjectRefresh();
        if (
          editorResource
          && editorObject
          && resourceKey(editorResource) === requestResourceKey
          && !response.some((object) => object.name === editorObject?.name && object.namespace === editorObject?.namespace)
        ) {
          if (!hasPreservedLiveState()) {
            const removedName = editorObject.name;
            closeEditor(false);
            closeYamlEditor();
            notify(resource.kind + ' ' + removedName + ' is no longer present in this namespace');
          } else {
            markLiveDataPaused(`${resource.kind} changed while your workflow is open`);
            markResourceWatchRefreshPending();
          }
        }
      }
    } catch (error) {
      if (requestGeneration === resourceRequestGeneration && requestClusterId === activeClusterId && requestView === activeView) {
        markLiveDataUnavailable(`Could not list ${resource.kind}`, liveRefreshContext(requestClusterId, 'Resources', resource, requestNamespace));
        notify(`Could not list ${resource.kind}: ${String(error)}`);
      }
    } finally {
      if (requestGeneration === resourceRequestGeneration && requestClusterId === activeClusterId && requestView === activeView && !silent) loadingObjects = false;
      if (requestGeneration === resourceRequestGeneration && requestClusterId === activeClusterId && requestNamespace === namespace && requestView === activeView && selectedResource && resourceKey(selectedResource) === requestResourceKey) {
        flushPendingResourceWatchRefresh();
      }
    }
  }
</script>

{#snippet refLink(kind: string, name: string, objectNamespaceName: string | undefined, group: string | undefined)}
  {#if canOpenReference(kind, group)}<button type="button" class="ref-link" title={`Open ${kind} ${name}`} on:click={() => openReference({ kind, name, namespace: objectNamespaceName, group })}><span>{name}</span><ArrowRight size={12} /></button>{:else}<span class="ref-text">{name}</span>{/if}
{/snippet}
{#snippet objectStepper()}
  {#if openRowIndex >= 0 && listedObjects.length > 1}<div class="object-stepper" role="group" aria-label="Move through the list"><button type="button" aria-label="Previous object" title={configModalOpen && configEditorDirty ? 'Save or discard your changes first' : 'Previous · ↑'} disabled={openRowIndex === 0 || (configModalOpen && configEditorDirty)} on:click={() => stepObject(-1, true)}><ChevronUp size={15} /></button><button type="button" aria-label="Next object" title={configModalOpen && configEditorDirty ? 'Save or discard your changes first' : 'Next · ↓'} disabled={openRowIndex >= listedObjects.length - 1 || (configModalOpen && configEditorDirty)} on:click={() => stepObject(1, true)}><ChevronDown size={15} /></button></div>{/if}
{/snippet}
{#snippet detailTabs()}
  {#if editorResource && editorObject}
    <div class="detail-tabs" role="tablist" aria-label="Object views">
      <button type="button" role="tab" aria-selected={detailTab === 'overview'} on:click={() => selectDetailTab('overview')}>{configModalOpen ? 'Data' : 'Details'}</button>
      {#if editorResource.category === 'Workloads' && editorPermissionSet.canViewLogs}<button type="button" role="tab" aria-selected={detailTab === 'logs'} aria-busy={editorLogsOpening} disabled={Boolean(openingLogsTarget)} on:click={() => selectDetailTab('logs')}>Logs{#if editorLogsOpening}<LoaderCircle size={13} class="workspace-loading-spinner" />{/if}</button>{/if}
      {#if editorResource.category === 'Workloads' && editorPermissionSet.canExec}<button type="button" role="tab" aria-selected={detailTab === 'terminal'} disabled={loadingTerminalPods || Boolean(openingLogsTarget)} on:click={() => selectDetailTab('terminal')}>Shell</button>{/if}
      {#if (editorResource.kind === 'Pod' || POD_OWNER_KINDS.has(editorResource.kind)) && editorPermissionSet.canExec}<button type="button" role="tab" aria-selected={detailTab === 'files'} disabled={Boolean(openingLogsTarget)} on:click={() => selectDetailTab('files')}>Files</button>{/if}
      {#if editorPermissionSet.canGet}<button type="button" role="tab" aria-selected={detailTab === 'yaml'} on:click={() => selectDetailTab('yaml')}>YAML</button>{/if}
      {@render objectStepper()}
    </div>
  {/if}
{/snippet}
{#snippet yamlPanel()}
  {#if yamlResource && yamlObject}{#key yamlDraftKey}<YamlPanel bind:value={yamlText} original={yamlOriginal} identity={{ apiVersion: yamlResource.apiVersion, kind: yamlResource.kind, name: yamlObject.name, namespace: yamlResource.namespaced ? objectNamespace(yamlObject) || undefined : undefined }} loading={loadingYaml} saving={savingYaml} canUpdate={yamlPermissionSet.canUpdate} error={yamlError} restored={yamlRestored} hasManaged={hasManagedFields(yamlRaw)} showManaged={yamlShowManaged} onSave={saveYamlEditor} onReload={reloadYaml} onToggleManaged={toggleYamlManaged} onCopy={() => void copyText(yamlText, 'YAML')} />{/key}{/if}
{/snippet}
{#snippet relatedCard()}
  {#if editorReferences.length}<section class="workload-detail-card related-card"><div class="workload-detail-card-heading"><strong>Related</strong></div><dl>{#each editorReferences as reference}<div><dt>{reference.label}</dt><dd>{#if reference.label !== reference.kind}<small>{reference.kind}</small>{/if}{@render refLink(reference.kind, reference.name, reference.namespace, reference.group)}</dd></div>{/each}</dl></section>{/if}
{/snippet}
{#snippet objectMoreMenu()}{#if editorResource && editorObject}<div class="object-more"><button type="button" class:object-more-open={objectMenuOpen} class="object-more-trigger" aria-label="More actions" title="More actions" aria-haspopup="menu" aria-expanded={objectMenuOpen} on:click={() => (objectMenuOpen = !objectMenuOpen)}>⋯</button>{#if objectMenuOpen}<div class="object-more-menu" role="menu" aria-label={`Actions for ${editorObject.name}`} tabindex="-1" on:keydown={(event) => event.key === 'Escape' && (objectMenuOpen = false)}><button type="button" role="menuitem" on:click={() => { objectMenuOpen = false; void copyText(editorObject?.name || '', 'name'); }}><Copy size={13} />Copy name</button>{#if editorObject.namespace}<button type="button" role="menuitem" on:click={() => { objectMenuOpen = false; void copyText(`${editorObject?.namespace}/${editorObject?.name}`, 'namespace/name'); }}><Copy size={13} />Copy namespace/name</button>{/if}{#each objectActions(editorResource.kind, editorResource.group, editorObject.name, editorManifest, editorPermissionSet) as action, index (action.id)}{#if index === 0}<hr />{/if}<button type="button" role="menuitem" class:object-more-danger={action.danger} disabled={loadingEditor || savingEditor || Boolean(actionTarget)} on:click={() => chooseObjectAction(action)}>{action.label}</button>{/each}{#if editorPermissionSet.canDelete}<hr /><button type="button" role="menuitem" class="object-more-danger" disabled={loadingEditor || savingEditor} on:click={() => { objectMenuOpen = false; requestResourceDeletion(editorResource!, editorObject!); }}>Delete {editorResource.kind}…</button>{/if}</div>{/if}</div>{/if}{/snippet}
{#snippet portForwardCard()}{#if editorResource && editorObject && editorManifest}{@const ports = forwardablePorts(editorResource.kind, editorManifest)}<section class="port-forward-card" aria-label="Port forwarding"><div class="port-forward-head"><div><strong>Port forwarding</strong><small>{editorResource.kind === 'Service' ? 'Forwards to a running Pod behind this Service' : 'Reach a container port from this Mac'}</small></div>{#if portForwards.length}<b>{portForwards.length} active</b>{/if}</div>{#if ports.length}<div class="port-forward-rows">{#each ports as port (port.key)}{@const rowKey = forwardRowKey(port)}{@const live = activeForward(port, portForwards, serviceForwardIds)}<div class:port-forward-live={Boolean(live)} class="port-forward-row"><div class="port-forward-port"><strong>{port.label}</strong><small>{port.detail}/{port.protocol}</small></div>{#if live}<code class="port-forward-url" title="Forwarded address">localhost:{live.localPort}</code><div class="port-forward-actions"><button type="button" class="log-tool-button" on:click={() => openForward(live)}>Open</button><button type="button" class="log-tool-button" on:click={() => copyText(`http://localhost:${live.localPort}`, 'URL')}><Copy size={12} />Copy</button><button type="button" class="port-forward-stop-button" on:click={() => stopPortForward(live.id)}>Stop</button></div>{:else}<label class="port-forward-local" title="Local port on this Mac">localhost:<input inputmode="numeric" placeholder={String(port.port)} value={portForwardLocal[rowKey] || ''} aria-label={`Local port for ${port.label}`} on:input={(event) => (portForwardLocal = { ...portForwardLocal, [rowKey]: event.currentTarget.value.replace(/[^0-9]/g, '') })} /></label><button type="button" class="port-forward-start" disabled={Boolean(portForwardBusy)} on:click={() => startPortForward(port)}>{portForwardBusy === rowKey ? 'Starting…' : 'Forward'}</button>{/if}</div>{#if portForwardError[rowKey]}<p class="port-forward-error">{portForwardError[rowKey]}</p>{/if}{/each}</div>{:else if editorResource.kind === 'Service'}<p class="port-forward-empty">This Service declares no TCP ports.</p>{/if}{#if editorResource.kind === 'Pod'}{@const customPort = Number(portForwardCustom)}{@const custom = { key: `custom:${customPort}`, label: `Port ${customPort}`, detail: 'typed by hand', port: customPort, protocol: 'TCP' }}{@const customLive = customPort > 0 && !ports.some((port) => port.port === customPort) ? activeForward(custom, portForwards, serviceForwardIds) : undefined}<div class="port-forward-row port-forward-custom"><label class="port-forward-port"><strong>{ports.length ? 'Other port' : 'Container port'}</strong><input class="port-forward-custom-input" inputmode="numeric" placeholder="e.g. 3000" value={portForwardCustom} aria-label="Container port to forward" on:input={(event) => (portForwardCustom = event.currentTarget.value.replace(/[^0-9]/g, '').slice(0, 5))} /></label>{#if customLive}<code class="port-forward-url">localhost:{customLive.localPort}</code><div class="port-forward-actions"><button type="button" class="log-tool-button" on:click={() => openForward(customLive)}>Open</button><button type="button" class="port-forward-stop-button" on:click={() => stopPortForward(customLive.id)}>Stop</button></div>{:else}<label class="port-forward-local" title="Local port on this Mac">localhost:<input inputmode="numeric" placeholder={portForwardCustom || 'same'} value={portForwardLocal[forwardRowKey(custom)] || ''} aria-label="Local port" on:input={(event) => (portForwardLocal = { ...portForwardLocal, [forwardRowKey(custom)]: event.currentTarget.value.replace(/[^0-9]/g, '') })} /></label><button type="button" class="port-forward-start" disabled={Boolean(portForwardBusy) || !(customPort >= 1 && customPort <= 65535)} on:click={() => startPortForward(custom)}>{portForwardBusy === forwardRowKey(custom) ? 'Starting…' : 'Forward'}</button>{/if}</div>{#if portForwardError[forwardRowKey(custom)]}<p class="port-forward-error">{portForwardError[forwardRowKey(custom)]}</p>{/if}{#if !ports.length}<p class="port-forward-empty">No container declares its ports, so type the port the app listens on.</p>{/if}{/if}</section>{/if}{/snippet}
{#snippet resizableHeaderCells(columns: GridColumn[], scope: string)}{#each columns as column (column.key)}<span class="column-cell" data-column={column.key} data-min={trackMinimum(column.width)}><span class="column-label" title={column.label}>{column.label}</span><!-- svelte-ignore a11y_no_noninteractive_tabindex --><i class="column-resizer" role="separator" tabindex="0" aria-orientation="vertical" aria-label={`Resize the ${column.label} column`} title="Drag to resize · double-click to reset" use:dragResize={{ value: columnWidths[scope]?.[column.key] || 0, min: 0, max: 1200, reset: 0, step: 16, onStart: freezeLeftColumns(scope), fromPointer: columnWidthFromDrag, onChange: (value) => setColumnWidth(scope, column.key, value), onCommit: commitColumnWidths(scope) }}></i></span>{/each}{/snippet}

{#snippet noteInline(parts: Inline[])}{#each parts as part}{#if part.bold}<strong>{part.text}</strong>{:else if part.code}<code>{part.text}</code>{:else}{part.text}{/if}{/each}{/snippet}

{#snippet celSection(title: string, subtitle: string, entries: CelEntry[])}
  {#if entries.length}
    <section class="gw-card">
      <div class="gw-card-heading"><div><strong>{title}</strong><small>{subtitle}</small></div><b class="gw-count">{entries.length}</b></div>
      {#each entries as entry}<article class="cel-entry"><span>{entry.title}</span><pre class="cel-code">{#each tokenizeCel(entry.expression) as token}<span class="cel-{token.kind}">{token.text}</span>{/each}</pre>{#if entry.note}<small>{entry.note}</small>{/if}</article>{/each}
    </section>
  {/if}
{/snippet}


<svelte:head>
  <title>Kuberniva — Kubernetes, in focus</title>
  <meta name="description" content="A calm, fast Kubernetes control surface." />
</svelte:head>

<main class:native-titlebar={nativeTitlebar} class:sidebar-collapsed={sidebarHidden} class:rail-left={railSide === 'left'} class:theme-dark={theme === 'dark'} style:--rail-left={railSide === 'left' ? '56px' : '0px'} style:--rail-right={railSide === 'right' ? '56px' : '0px'} style:--sidebar-width={`${sidebarHidden ? 0 : sidebarWidth}px`} style:--navigator-width={`${resourceNavigatorWidth}px`} style:--resource-object-width={`${resourceObjectPaneWidth}px`}>
  {#if railSide !== 'off'}
    <nav class:cluster-rail-right={railSide === 'right'} class:cluster-rail-flipping={railFlipping} class="cluster-rail" aria-label="Favorite clusters" data-tauri-drag-region="deep">
      <div class="cluster-rail-list">
        {#each favoriteClusters as cluster, index (cluster.id)}
          <button class:cluster-rail-active={cluster.id === activeClusterId} class="cluster-rail-item" type="button" style:--favorite-hue={favoriteHue(index)} aria-current={cluster.id === activeClusterId ? 'true' : undefined} aria-label={`${favoriteLabel(cluster)}${index < 9 ? `, Command ${index + 1}` : ''}`} on:click={() => { favoriteContextMenu = null; void selectCluster(cluster.id); }} on:contextmenu={(event) => openFavoriteContextMenu(event, cluster)}>
            <span class="cluster-rail-mark">{favoriteInitials(favoriteLabel(cluster))}<i class="status-dot {cluster.tone}"></i></span>
            {#if index < 9}<b class="cluster-rail-key">⌘{index + 1}</b>{/if}
            <span class="cluster-rail-label" role="presentation"><strong>{favoriteLabel(cluster)}</strong><small>{cluster.status}{index < 9 ? ` · ⌘${index + 1}` : ''} · right-click to rename</small></span>
          </button>
        {/each}
        <button class:active={activeView === 'Favorites'} class="cluster-rail-add" type="button" aria-label={favoriteClusters.length ? 'Manage favorites' : 'Add favorite clusters'} on:click={() => navigateTo('Favorites')}><Plus size={16} /><span class="cluster-rail-label" role="presentation"><strong>{favoriteClusters.length ? 'Manage favorites' : 'Add favorites'}</strong><small>{favoriteClusters.length}/10 pinned</small></span></button>
      </div>
      <button class="cluster-rail-flip" type="button" aria-label={`Move favorites to the ${railSide === 'left' ? 'right' : 'left'} side`} on:click={() => setRailSide(railSide === 'left' ? 'right' : 'left')}><ArrowLeftRight size={14} /><span class="cluster-rail-label" role="presentation"><strong>Move to the {railSide === 'left' ? 'right' : 'left'}</strong><small>Hide it in Settings</small></span></button>
      {#if favoriteRenameId}
        <form class="favorite-rename favorite-rename-grid cluster-rail-rename" on:submit|preventDefault={saveFavoriteRename}><input bind:value={favoriteRenameValue} maxlength="80" aria-label="Rename favorite shortcut" use:focusOnMount /><button type="submit" aria-label="Save shortcut name" title="Save">✓</button><button type="button" aria-label="Cancel shortcut rename" title="Cancel" on:click={cancelFavoriteRename}>×</button></form>
      {/if}
    </nav>
  {/if}
  <aside class:sidebar-hidden={sidebarHidden} class:sidebar-flyout-open={sidebarWorkloadMenuOpen || sidebarResourceMenuOpen} class="sidebar" data-tauri-drag-region="deep" style:width={`${sidebarWidth}px`} style:flex-basis={`${sidebarWidth}px`}>

    {#snippet sidebarType(resource: ResourceDescriptor)}
      {@const current = sidebarCurrentType !== null && resourceKey(sidebarCurrentType) === resourceKey(resource)}
      <button class:nav-sub-active={current} class="nav-sub" type="button" aria-current={current ? 'page' : undefined} title={kindInfo(resource) || resource.apiVersion} on:click={() => openSidebarType(resource)}><span>{kindLabel(resource)}</span></button>
    {/snippet}

    {#snippet sidebarArea(title: string, label: string, Icon: typeof Database, resources: ResourceDescriptor[])}
      {@const open = sidebarOpenArea === title && resources.length > 0}
      <button class:active={areaPage === title || (!open && sidebarCurrentType?.category === title) || (title === 'Custom Resources' && activeView === 'Resources' && customApiWorkspace && !selectedResource)} class:nav-area-open={open} class="nav-item nav-area" type="button" aria-expanded={open} on:click={() => openSidebarArea(title)}><span class="nav-icon"><Icon size={17} strokeWidth={1.8} /></span>{label}<ChevronRight class="nav-area-chevron" size={14} /></button>
      {#if open}
        <div class="nav-subs" role="group" aria-label={`${label} types`}>
          {#if title === 'Custom Resources'}
            {#each customTreeSections as section}<p title={section.title}>{section.title}</p>{#each section.resources as resource (resourceKey(resource))}{@render sidebarType(resource)}{/each}{/each}
          {:else}
            {@const external = resources.filter((resource) => resource.group === ESO_GROUP)}
            {#each resources.filter((resource) => resource.group !== ESO_GROUP) as resource (resourceKey(resource))}{@render sidebarType(resource)}{/each}
            {#if external.length}
              {@const esoCurrent = areaPage === ESO_AREA || sidebarCurrentType?.group === ESO_GROUP}
              <button class:nav-sub-active={esoCurrent && !esoNavOpen} class="nav-sub nav-sub-group" type="button" aria-expanded={esoNavOpen} on:click={() => (esoNavOpen = !esoNavOpen)}><span>{ESO_AREA}</span><ChevronRight class="nav-area-chevron" size={13} /></button>
              {#if esoNavOpen}<div class="nav-subs nav-subs-nested" role="group" aria-label={ESO_AREA}>
              {#if external.some((resource) => resource.kind === 'ExternalSecret')}<button class:nav-sub-active={areaPage === ESO_AREA} class="nav-sub" type="button" aria-current={areaPage === ESO_AREA ? 'page' : undefined} title="What is failing, and which Pods use old values" on:click={() => openAreaPage(ESO_AREA)}><span>Sync status</span></button>{/if}
              {#each [...external].sort((left, right) => Number(right.kind === 'ExternalSecret') - Number(left.kind === 'ExternalSecret')) as resource (resourceKey(resource))}{@render sidebarType(resource)}{/each}
              </div>{/if}
            {/if}
          {/if}
        </div>
      {/if}
    {/snippet}

    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <nav aria-label="Cluster navigation" on:mousedown={keepSidebarScrollbar}>
      <button class:active={activeView === 'Overview'} class="nav-item" type="button" on:click={() => navigateTo('Overview')}><span class="nav-icon"><LayoutDashboard size={17} strokeWidth={1.8} /></span>Overview</button>
      {#if activeClusterId}<button class:active={activeView === 'Topology'} class="nav-item" type="button" on:click={() => navigateTo('Topology')}><span class="nav-icon"><Waypoints size={17} strokeWidth={1.8} /></span>Topology{#if topologyProblems && topologyKey.startsWith(activeClusterId)}<span class="count count-attention" title="Objects that are failing or missing">{topologyProblems}</span>{/if}</button>{/if}
      <button class:active={activeView === 'Events'} class="nav-item" type="button" on:click={() => navigateTo('Events')}><span class="nav-icon"><ScrollText size={17} strokeWidth={1.8} /></span>Events{#if namespaceClusterEvents.length}<span class="count">{namespaceClusterEvents.length}</span>{/if}</button>

      {#if activeClusterId}
        <h2 class="nav-heading">Apps</h2>
        {@render sidebarArea('Workloads', 'Workloads', Workflow, workloadResources)}
        <button class:active={activeView === 'Helm'} class="nav-item" type="button" on:click={() => navigateTo('Helm')}><span class="nav-icon"><Package size={17} strokeWidth={1.8} /></span>Helm{#if helmReleases.length && helmClusterKey.startsWith(activeClusterId)}<span class="count">{helmReleases.length}</span>{/if}</button>
        {#if activeClusterId && argoApplicationResource}<button class:active={activeView === 'Argo CD'} class="nav-item" type="button" on:click={() => navigateTo('Argo CD')}><span class="nav-icon"><GitBranch size={17} strokeWidth={1.8} /></span>Argo CD{#if argoClusterId === activeClusterId && argoSummary.attention.length}<span class="count count-attention" title="Applications that need attention">{argoSummary.attention.length}</span>{/if}</button>{/if}
        {#if activeClusterId && ocmClusterResource}<button class:active={activeView === 'OCM'} class="nav-item" type="button" on:click={() => navigateTo('OCM')}><span class="nav-icon"><Globe size={17} strokeWidth={1.8} /></span>OCM Hub{#if ocmClusterId === activeClusterId && ocmSummary.degraded}<span class="count count-attention" title="Managed clusters that are unavailable">{ocmSummary.degraded}</span>{:else if ocmClusterId === activeClusterId && ocmSummary.total}<span class="count">{ocmSummary.total}</span>{/if}</button>{/if}

        <h2 class="nav-heading">Resources<button class:nav-heading-active={activeView === 'Resources' && !selectedResource && !customApiWorkspace && !areaPage} type="button" title="See every resource type" on:click={() => openResourcesHome(false)}>See all</button></h2>
        {#each resourceTreeSections as section (section.title)}
          {@render sidebarArea(section.title, section.title, sidebarAreaIcons[section.title] || Database, section.resources)}
        {/each}
        {#if customApiResources.length}{@render sidebarArea('Custom Resources', 'Custom Resources', Boxes, customApiResources)}{/if}
      {/if}
    </nav>


    {#if favoriteContextMenu && favoriteContextCluster}
      <div class="favorite-context-menu" style:left={`${favoriteContextMenu.x}px`} style:top={`${favoriteContextMenu.y}px`} role="menu" aria-label={`Actions for ${favoriteLabel(favoriteContextCluster)}`}>
        <strong>{favoriteLabel(favoriteContextCluster)}</strong>
        <button on:click={() => startFavoriteRename(favoriteContextCluster.id)}>Rename shortcut</button>
        <button on:click={() => { toggleFavoriteCluster(favoriteContextCluster); favoriteContextMenu = null; }}>Remove from Favorites</button>
      </div>
    {/if}

    <div class="sidebar-bottom">
      <button class:active={activeView === 'Settings'} class="nav-item" on:click={() => navigateTo('Settings')}><span class="nav-icon"><Settings2 size={17} strokeWidth={1.8} /></span>Settings{#if updateState === 'available' || updateState === 'ready'}<i class="nav-update-dot" aria-label="Update available"></i>{/if}</button>
    </div>
  </aside>
  <div class:sidebar-hidden={sidebarHidden} class="sidebar-resizer" role="separator" aria-orientation="vertical" aria-label="Resize sidebar" on:pointerdown={startSidebarResize}></div>

  <section class="app-shell">
    <header class="topbar" data-tauri-drag-region>
      <div class="toolbar-leading" data-tauri-drag-region>
        <button class:sidebar-toggle-closed={sidebarHidden} class="sidebar-toggle" aria-label={sidebarHidden ? 'Show sidebar' : 'Hide sidebar'} aria-expanded={!sidebarHidden} title={sidebarHidden ? 'Show sidebar' : 'Hide sidebar'} on:click={toggleSidebar}>{#if sidebarHidden}<PanelLeftOpen size={17} strokeWidth={1.9} /><span>Menu</span>{:else}<PanelLeftClose size={17} strokeWidth={1.9} />{/if}</button>
        {#if activeClusterId}<div class="nav-history" role="group" aria-label="History"><button type="button" aria-label="Back" title={placeAt(navHistory, -1) ? `Back to ${placeAt(navHistory, -1)?.label} · ⌘[` : 'Back · ⌘['} disabled={!placeAt(navHistory, -1)} on:click={() => goHistory(-1)}><ArrowLeft size={16} /></button><button type="button" aria-label="Forward" title={placeAt(navHistory, 1) ? `Forward to ${placeAt(navHistory, 1)?.label} · ⌘]` : 'Forward · ⌘]'} disabled={!placeAt(navHistory, 1)} on:click={() => goHistory(1)}><ArrowRight size={16} /></button></div>{/if}
        <div class="cluster-selector topbar-cluster-selector">
          <button class:cluster-picker-open={clusterPickerOpen} class="cluster-picker" aria-expanded={clusterPickerOpen} on:click={() => (clusterPickerOpen = !clusterPickerOpen)}><span class={`cluster-dot ${clusters.find((cluster) => cluster.id === activeClusterId)?.tone || 'gray'}`}></span><span class="cluster-picker-copy"><small>Active cluster</small><span class="cluster-picker-name">{activeCluster}</span></span><span class="chevron">⌄</span></button>
          {#if clusterPickerOpen}
            <div class="cluster-selector-menu" role="menu" aria-label="Select cluster"><div class="cluster-selector-heading"><span>Clusters</span><b>{clusters.length}</b></div>{#if clusters.length}<div class="cluster-selector-items">{#each clusters as cluster}<button class:chosen={cluster.id === activeClusterId} title={`${cluster.authMethod || cluster.provider} · ${cluster.status}`} on:click={() => selectCluster(cluster.id)}><span class="status-dot {cluster.tone}"></span><span><strong>{cluster.name}</strong><small>{cluster.authMethod || cluster.provider}</small></span>{#if cluster.id === activeClusterId}<i>✓</i>{/if}</button>{/each}</div>{:else}<p class="cluster-selector-empty">No kubeconfig contexts added yet.</p>{/if}<button class="cluster-selector-manage" on:click={() => { clusterPickerOpen = false; void navigateTo('Clusters') }}>Manage clusters <span>→</span></button></div>
          {/if}
        </div>
        {#if activeClusterRecord}<button type="button" class:topbar-favorite-on={activeIsFavorite} class="topbar-favorite" aria-pressed={activeIsFavorite} aria-label={activeIsFavorite ? `Remove ${activeClusterRecord.name} from favorites` : `Add ${activeClusterRecord.name} to favorites`} title={activeIsFavorite ? 'Remove from favorites' : 'Add to favorites'} on:click={() => activeClusterRecord && toggleFavoriteCluster(activeClusterRecord)}><Star size={16} strokeWidth={2} fill={activeIsFavorite ? 'currentColor' : 'none'} /></button>{/if}
        {#if showClusterWorkspaceControls}
          <div class="namespace-picker global-namespace-picker">
            <button class="global-namespace-trigger" disabled={namespaceControlBusy} aria-label={`Namespace: ${namespaceLabel(namespace)}`} title={namespaceNames(namespace).join(', ') || 'All namespaces'} aria-expanded={namespaceOpen} on:click={() => (namespaceOpen = !namespaceOpen)}><span class="namespace-dot"></span><span class="global-namespace-copy"><small>Namespace</small><strong>{namespaceLabel(namespace)}</strong></span><span class="chevron">⌄</span></button>
            {#if namespaceOpen}
              <div class="namespace-menu global-namespace-menu" role="group" aria-label="Select namespaces">
                <div class="namespace-row" class:namespace-row-on={!namespaceNames(namespaceDraft).length}><button type="button" class="namespace-only" on:click={() => chooseNamespace('all namespaces')}>All namespaces</button></div>
                {#each namespaceChoices as name (name)}{@const checked = namespaceNames(namespaceDraft).includes(name)}
                  <div class="namespace-row" class:namespace-row-on={checked}><button type="button" class="namespace-check" role="checkbox" aria-checked={checked} aria-label={`Include ${name}`} title={checked ? 'Remove from selection' : 'Add to selection'} on:click={() => pickNamespace(name)}><i>{#if checked}<Check size={11} strokeWidth={3} />{/if}</i></button><button type="button" class="namespace-only" title={`Show only ${name}`} on:click={() => chooseNamespace(name)}>{name}</button></div>
                {/each}
              </div>
            {/if}
          </div>
        {/if}
      </div>
      <div class="top-actions" data-tauri-drag-region>
        {#if (updateState === 'available' || updateState === 'ready' || updateState === 'downloading') && pendingUpdate}<button type="button" class="update-pill" title="A new version is ready" on:click={() => (updateDialogOpen = true)}><CircleArrowUp size={14} /><span>{updateState === 'ready' ? 'Restart to update' : updateState === 'downloading' ? 'Downloading…' : `Update to ${pendingUpdate.version}`}</span></button>{/if}
        {#if connectionState !== 'idle'}
          {#if connectionState === 'attention'}<button type="button" class="connection-pill connection-pill-attention" title={connectionText} on:click={refreshCurrentView}><WifiOff size={13} /><span>Reconnect</span></button>
          {:else}<span class:connection-pill-deferred={connectionState === 'deferred'} class="connection-pill" role="status" aria-live="polite" title={connectionText}>{#if connectionState === 'busy'}<LoaderCircle size={13} class="workspace-loading-spinner" />{/if}<span>{connectionState === 'deferred' ? 'Recovery paused' : connectionText}</span></span>{/if}
        {/if}
        {#if showClusterWorkspaceControls}<button class="topbar-refresh" disabled={refreshingCurrentView || protectedWorkflowOpen} aria-label="Reconnect and refresh current view" title={protectedWorkflowOpen ? 'Refresh paused while the current workflow is open' : 'Reconnect and refresh'} on:click={refreshCurrentView}><RefreshCw size={16} class={refreshingCurrentView ? 'animate-spin' : ''} /></button>{/if}
        <button class="command-button" aria-label="Search resources" title="Search resources · ⌘ K" on:click={openCommandSearch}><Search size={15} strokeWidth={2} /><span>Search resources</span><kbd>⌘ K</kbd></button>
        {#if activeClusterId && !catalogError}<button class="icon-button" aria-label="Create from YAML" title="Create from YAML" on:click={() => (createYamlOpen = true)}><Plus size={18} strokeWidth={1.9} /></button>{/if}
        <button class="icon-button theme-toggle" aria-label={theme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'} title={theme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'} on:click={toggleTheme}>{#if theme === 'dark'}<Sun size={17} strokeWidth={1.9} />{:else}<Moon size={17} strokeWidth={1.9} />{/if}</button>
        {#if notifications.length}
          <button class="icon-button" aria-label={`${notifications.length} notification${notifications.length === 1 ? '' : 's'}`} title="Clear notifications" on:click={() => (notifications = [])}><Bell size={18} strokeWidth={1.9} /><i></i></button>
        {/if}
      </div>
    </header>
    {#if visibleClusterTabs.length}
      <div class="cluster-tabs" role="tablist" aria-label="Open clusters" data-tauri-drag-region>
        {#each visibleClusterTabs as tab (tab.clusterId)}
          {@const cluster = clusters.find((candidate) => candidate.id === tab.clusterId)}
          {#if cluster}
            <div class:cluster-tab-active={tab.clusterId === activeClusterId} class="cluster-tab" role="presentation">
              <button type="button" role="tab" aria-selected={tab.clusterId === activeClusterId} title={`${cluster.name} · ${tab.label || tab.view}`} on:click={() => switchClusterTab(tab)} on:auxclick={(event) => event.button === 1 && closeClusterTab(tab.clusterId)}><i class="status-dot {cluster.tone}"></i><span>{favoriteLabel(cluster)}</span><small>{tab.label || tab.view}</small></button>
              <button type="button" class="cluster-tab-close" aria-label={`Close ${cluster.name}`} title="Close tab" on:click={() => closeClusterTab(tab.clusterId)}><X size={13} /></button>
            </div>
          {/if}
        {/each}
        <button type="button" class="cluster-tab-new" aria-label="Open another cluster" title="Open another cluster" on:click|stopPropagation={() => (clusterPickerOpen = true)}><Plus size={14} /></button>
      </div>
    {/if}


    <div class:settings-content={activeView === 'Settings'} class:resource-workspace-content={activeView === 'Resources'} class:workload-workspace-content={activeView === 'Workloads'} class="content">
      <div class:cluster-page-heading={activeView === 'Clusters'} class:resource-page-heading={activeView === 'Resources'} class="page-heading">
        <div>
          <div class="title-line"><h1>{activeViewTitle}</h1>{#if activeClusterId && !catalogError && pageLive}<span class="live-pill live-state-{pageLive.state}" title={pageLive.tooltip} aria-label={pageLive.tooltip} aria-live="polite"><b></b> {pageLive.text}</span>{/if}</div>
          {#if pageContextCopy}<p>{pageContextCopy}</p>{/if}
        </div>
      </div>

      {#if activeView === 'Settings'}
        <section class="settings-theme-panel panel"><div><p class="eyebrow">Appearance</p><h2>{theme === 'dark' ? 'Dark mode' : 'Light mode'}</h2></div><button class="secondary settings-theme-button" on:click={toggleTheme}>{#if theme === 'dark'}<Sun size={15} /> Switch to light{:else}<Moon size={15} /> Switch to dark{/if}</button></section>
        <section class="settings-theme-panel panel"><div><p class="eyebrow">Favorites</p><h2>{railSide === 'off' ? 'Rail hidden' : `Rail on the ${railSide}`}</h2></div><div class="segmented-control" role="radiogroup" aria-label="Favorites rail position">{#each [['left', 'Left'], ['right', 'Right'], ['off', 'Off']] as [side, label]}<button type="button" role="radio" aria-checked={railSide === side} class:segmented-active={railSide === side} on:click={() => setRailSide(side as RailSide)}>{label}</button>{/each}</div></section>
        <section class="settings-theme-panel settings-update-panel panel" aria-live="polite">
          <div>
            <p class="eyebrow">Updates</p>
            <h2>{updateState === 'available' && pendingUpdate ? `Version ${pendingUpdate.version} is available` : updateState === 'downloading' ? 'Downloading update…' : updateState === 'ready' ? 'Update installed' : `Kuberniva ${appVersion || ''}`.trim()}</h2>
            <p class="settings-update-copy">{#if updateState === 'available'}You have {appVersion || 'an older version'}. It downloads in the background and applies on restart.{:else if updateState === 'ready'}Restart to finish updating.{:else if updateState === 'current'}You're on the latest version. Checked at {updateCheckedAt}.{:else if updateState === 'error'}{updateError}{:else if updateState === 'checking'}Checking GitHub for a newer version…{:else if updateState === 'downloading'}Keep the app open until the download finishes.{:else}Updates are checked at launch and every few hours.{/if}</p>
            {#if updateState === 'available' && pendingUpdate?.body}<section class="update-notes" aria-label={`What's new in ${pendingUpdate.version}`}>{#each parseReleaseNotes(pendingUpdate.body) as block}{#if block.type === 'heading'}<h3>{block.text}</h3>{:else if block.type === 'label'}<h4>{block.text}</h4>{:else if block.type === 'list'}<ul>{#each block.items as item}<li>{@render noteInline(item)}</li>{/each}</ul>{:else}<p>{@render noteInline(block.inline)}</p>{/if}{/each}</section>{/if}
            {#if updateState === 'downloading'}<div class="update-progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={updateProgress === null ? undefined : Math.round(updateProgress * 100)}><i class:update-progress-indeterminate={updateProgress === null} style:width={updateProgress === null ? '35%' : `${Math.round(updateProgress * 100)}%`}></i></div>{/if}
          </div>
          {#if updateState === 'available'}<button class="primary" on:click={installUpdate}><Download size={15} /> Download and install</button>
          {:else if updateState === 'ready'}<button class="primary" on:click={restartToUpdate}><RefreshCw size={15} /> Restart now</button>
          {:else if updateState === 'downloading'}<button class="secondary" disabled>{updateProgress === null ? 'Downloading…' : `${Math.round(updateProgress * 100)}%`}</button>
          {:else}<button class="secondary settings-theme-button" disabled={updateState === 'checking'} on:click={() => checkForUpdates()}><RefreshCw size={15} class={updateState === 'checking' ? 'animate-spin' : ''} /> {updateState === 'checking' ? 'Checking…' : 'Check for updates'}</button>{/if}
        </section>
        <section class="settings-panel panel"><div class="panel-heading"><div><h2>Workspace settings</h2></div></div><div class="settings-row"><div><strong>Kubeconfig sources</strong><small>{kubeconfigSources.length ? `${kubeconfigSources.length} tracked source${kubeconfigSources.length === 1 ? '' : 's'} · newest: ${kubeconfigPath || 'Default: ~/.kube/config'}` : 'No kubeconfig source added'}</small></div><button class="secondary" on:click={() => (kubeconfigOpen = true)}>+ Add source</button></div><div class="settings-row"><div><strong>Manual source sync</strong><small>Rescan saved files and folders</small></div><button class="secondary" disabled={loadingCatalog || !kubeconfigSources.length} on:click={syncKubeconfigSources}>{loadingCatalog ? 'Syncing…' : 'Sync sources'}</button></div><div class="settings-row"><div><strong>Loaded contexts</strong><small>{clusters.length ? `${clusters.length} available` : 'No kubeconfig context is currently available'}</small></div><button class="secondary" on:click={() => activeClusterId ? refreshActiveCluster() : (kubeconfigOpen = true)}>{activeClusterId ? 'Refresh current' : 'Add source'}</button></div></section>
      {:else if restoringWorkspace}
        <section class="overview-loading"><i></i><div><h2>Restoring your workspace…</h2><p>Reading your saved kubeconfig locally.</p></div></section>
      {:else if !connectedKubeconfig}
        <section class="empty-view connect-empty"><div class="explore-orbit"><i></i><i></i><b>⌁</b></div><h2>{kubeconfigSources.length ? 'No cached contexts yet' : 'Your workspace is empty'}</h2><p>{kubeconfigSources.length ? 'Your saved sources are not scanned at startup. Sync them only when you want to discover their current contexts.' : 'Add a kubeconfig to discover the contexts and API resources you can access.'}</p><button class="primary" on:click={() => kubeconfigSources.length ? syncKubeconfigSources() : (kubeconfigOpen = true)}>{kubeconfigSources.length ? 'Sync saved sources' : '+ Add kubeconfig'}</button></section>
        <CloudClusters call={clusterCall} {notify} onConnected={openCloudCluster} onCopy={(text) => void copyText(text, 'text')} />
      {:else if activeView === 'Clusters'}
        <section class="clusters-landing">
          <div class="clusters-landing-heading"><div><p class="eyebrow">Cluster manager</p><h2>{clusters.length} available cluster{clusters.length === 1 ? '' : 's'}</h2></div><button class="secondary" on:click={() => (kubeconfigOpen = true)}>+ Add kubeconfig</button></div>
          {#if clusters.length}
            <div class="cluster-tiles" role="list" aria-label="Tracked clusters">
              {#each clusters as cluster}
                {@const environment = clusterEnvironment(cluster.name)}
                {@const favorite = isFavoriteCluster(cluster.id)}
                <article class:cluster-tile-active={cluster.id === activeClusterId} class="cluster-tile" role="listitem" style:--tile-hue={clusterHue(cluster.name)}>
                  <button class="cluster-tile-open" type="button" title={`Open ${cluster.name}`} on:click={() => selectCluster(cluster.id)}>
                    <span class="cluster-tile-top">
                      <span class="cluster-tile-monogram" aria-hidden="true">{clusterMonogram(cluster.name)}</span>
                      <span class="cluster-tile-badges">{#if cluster.id === activeClusterId}<b class="cluster-tile-current">Current</b>{/if}{#if environment}<b class="cluster-tile-env cluster-tile-env-{environment.tone}">{environment.label}</b>{/if}</span>
                    </span>
                    <strong class="cluster-tile-name">{cluster.name}</strong>
                    <small class="cluster-tile-provider" title={cluster.provider}>{cluster.provider}</small>
                    <span class="cluster-tile-facts">
                      <span><i class="status-dot {cluster.tone}"></i>{cluster.status}</span>
                      <span title={cluster.authMethod || 'Credentials unavailable'}>{cluster.authMethod || 'Credentials unavailable'}</span>
                      <span title={cluster.kubeconfigPath || 'Source path unavailable'}>{cluster.kubeconfigPath ? cluster.kubeconfigPath.split('/').pop() : 'Source unavailable'}</span>
                    </span>
                    <span class="cluster-tile-cta">Open overview →</span>
                  </button>
                  <div class="cluster-tile-actions">
                    <button class:favorite-toggle-active={favorite} class="favorite-toggle" type="button" aria-pressed={favorite} aria-label={`${favorite ? 'Remove' : 'Add'} ${cluster.name} ${favorite ? 'from' : 'to'} Favorites`} title={favorite ? 'Remove from Favorites' : 'Add to Favorites'} on:click|stopPropagation={() => toggleFavoriteCluster(cluster)}><Star size={15} fill={favorite ? 'currentColor' : 'none'} /></button>
                    <button class="cluster-tile-remove" type="button" title={`Remove ${cluster.name} (the kubeconfig file is not changed)`} on:click|stopPropagation={() => removeCluster(cluster.id)}>Remove</button>
                  </div>
                </article>
              {/each}
            </div>
          {:else}
            <div class="cluster-management-empty"><h3>No clusters are currently tracked</h3><p>Connect a kubeconfig source to discover contexts again.</p><button class="primary" on:click={() => (kubeconfigOpen = true)}>Choose kubeconfig source</button></div>
          {/if}
          <CloudClusters call={clusterCall} {notify} onConnected={openCloudCluster} onCopy={(text) => void copyText(text, 'text')} />
        </section>
      {:else if activeView === 'Favorites'}
        <section class="favorites-page">
          <p class="favorites-note">Up to 10 clusters, one click away in the favorites rail. {favoriteClusters.length} of 10 used.</p>
          {#if favoriteClusters.length}
            <div class="favorites-list" role="list" aria-label="Favorite clusters">
              {#each favoriteClusters as cluster}
                <article class:favorite-card-active={cluster.id === activeClusterId} class="favorite-card" role="listitem">
                  <button class="favorite-card-open" title={`Open ${favoriteLabel(cluster)} · right-click to rename`} on:click={() => { favoriteContextMenu = null; void selectCluster(cluster.id); }} on:contextmenu={(event) => openFavoriteContextMenu(event, cluster)}>
                    <span class="favorite-card-mark"><i class="status-dot {cluster.tone}"></i></span>
                    <span class="favorite-card-copy"><strong>{favoriteLabel(cluster)}</strong><small>{cluster.name} · {cluster.provider} · {cluster.authMethod || 'Credentials unavailable'}</small><em class:favorite-connected={cluster.tone === 'green'}>{cluster.status}</em></span>
                    <span class="favorite-card-arrow">Open</span>
                  </button>
                  <button class="favorite-card-remove" aria-label={`Remove ${cluster.name} from Favorites`} title="Remove shortcut" on:click={() => toggleFavoriteCluster(cluster)}><Star size={17} fill="currentColor" /></button>
                </article>
              {/each}
            </div>
          {:else}
            <section class="empty-view favorites-empty"><div class="explore-orbit"><Star size={28} /></div><h2>No favorite clusters yet</h2><p>Open Cluster manager and use the star in a cluster row to create a shortcut here.</p><button class="primary" on:click={() => navigateTo('Clusters')}>Open Cluster manager</button></section>
          {/if}
        </section>
      {:else if activeView === 'Argo CD'}
        <section class="argo-page panel">
          {#if !(argoTab === 'apps' && selectedArgoApp)}
          <header class="argo-heading">
            <div class="argo-tabs" role="tablist" aria-label="Argo CD resources"><button type="button" role="tab" aria-selected={argoTab === 'apps'} on:click={() => (argoTab = 'apps')}>Applications<b>{argoApps.length}</b></button>{#if argoSetResource}<button type="button" role="tab" aria-selected={argoTab === 'sets'} on:click={() => (argoTab = 'sets')}>ApplicationSets<b>{argoSets.length}</b></button>{/if}{#if argoProjectResource}<button type="button" role="tab" aria-selected={argoTab === 'projects'} on:click={() => (argoTab = 'projects')}>Projects<b>{argoProjects.length}</b></button>{/if}</div>
            <div class="argo-heading-controls">
              {#if argoTab === 'apps'}<div class="argo-segmented" role="group" aria-label="Application filter"><button type="button" aria-pressed={argoFilter === 'all'} on:click={() => (argoFilter = 'all')}>All</button><button type="button" aria-pressed={argoFilter === 'attention'} on:click={() => (argoFilter = 'attention')}>Needs attention{#if argoSummary.attention.length}<b>{argoSummary.attention.length}</b>{/if}</button></div>{/if}
              <label class="argo-search"><Search size={13} /><input bind:value={argoSearch} placeholder={argoTab === 'apps' ? 'Filter applications' : argoTab === 'sets' ? 'Filter ApplicationSets' : 'Filter projects'} aria-label="Filter Argo CD resources" spellcheck="false" /></label>
            </div>
          </header>
          {/if}
          {#if argoScopeNote}<p class="terminal-access-note argo-scope-note">{argoScopeNote}</p>{/if}
          {#if argoTab === 'apps' && selectedArgoApp}
            {@const app = selectedArgoApp}
            <div class="argo-app">
              <header class="argo-app-header">
                <button type="button" class="argo-back" on:click={() => (selectedArgoKey = '')}><ArrowLeft size={14} />Applications</button>
                <div class="argo-app-title"><span class="argo-app-mark"><GitBranch size={18} /></span><div><h2>{app.name}</h2><small>{app.project} · {app.namespace}{app.owner ? ` · from ApplicationSet ${app.owner}` : ''}</small></div></div>
                <div class="argo-app-actions">
                  <button type="button" class="secondary" title="Compare with Git again" on:click={() => openArgoDialog({ action: 'refresh', app })}><RefreshCw size={13} />Refresh</button>
                  <button type="button" class="secondary" title={app.automated ? 'Turn auto-sync off' : 'Turn auto-sync on'} on:click={() => openArgoDialog({ action: 'set-auto-sync', app, enable: !app.automated })}><Zap size={13} />{app.automated ? 'Auto-sync on' : 'Auto-sync off'}</button>
                  {#if app.operation === 'Running'}<button type="button" class="destructive" on:click={() => openArgoDialog({ action: 'terminate', app })}><Ban size={13} />Terminate</button>{/if}
                  <button type="button" class="primary" disabled={app.operation === 'Running'} title={app.operation === 'Running' ? 'A sync is already running' : 'Sync to the target revision'} on:click={() => openArgoDialog({ action: 'sync', app })}><GitBranch size={13} />Sync</button>
                </div>
              </header>
              <div class="argo-status-strip">
                <div class="argo-status-card argo-tone-{argoTone(app.health)}"><span class="argo-status-icon"><svelte:component this={argoHealthIcon(app.health)} size={20} /></span><div><small>App health</small><strong>{app.health}</strong><em>{app.resources.find((resource) => resource.healthMessage && resource.health !== 'Healthy')?.healthMessage || `${app.resources.filter((resource) => resource.health === 'Healthy').length} of ${app.resources.filter((resource) => resource.health).length} resources healthy`}</em></div></div>
                <div class="argo-status-card argo-tone-{argoTone(app.sync)}"><span class="argo-status-icon"><svelte:component this={argoSyncIcon(app.sync)} size={20} /></span><div><small>Sync status</small><strong>{app.sync}{#if app.revision}<code>{app.revision}</code>{/if}</strong><em>{app.sync === 'OutOfSync' ? `${app.resources.filter((resource) => resource.sync === 'OutOfSync').length} resources differ from ${app.sources[0]?.targetRevision || 'Git'}` : `Tracking ${app.sources[0]?.targetRevision || 'HEAD'}`} · {app.automated ? 'auto-sync' : 'manual sync'}</em></div></div>
                <div class="argo-status-card argo-tone-{argoTone(app.operation)}"><span class="argo-status-icon">{#if app.operation === 'Running'}<LoaderCircle size={20} class="animate-spin" />{:else}<Clock size={20} />{/if}</span><div><small>Last sync</small><strong>{app.operation || 'Never synced'}</strong><em>{app.lastOperation ? `${app.lastOperation.finishedAt ? `${resourceAge(app.lastOperation.finishedAt)} ago` : 'in progress'} · by ${app.lastOperation.initiatedBy}${app.lastOperation.dryRun ? ' · dry run' : ''}` : 'No operation recorded'}</em></div></div>
              </div>
              <div class="argo-app-tabs" role="tablist" aria-label="Application sections">
                {#each [['overview', 'Overview'], ['graph', 'Graph'], ['parameters', 'Parameters'], ['resources', `Resources ${app.resources.length}`], ['sync', 'Last sync'], ['history', `History ${app.history.length}`], ['events', 'Events']] as [tab, label]}<button type="button" role="tab" aria-selected={argoAppTab === tab} on:click={() => (argoAppTab = tab as ArgoAppTab)}>{label}</button>{/each}
              </div>
              {#if argoLog}
                <section class="argo-log-drawer" aria-label={`Logs for ${argoLog.pod}`}>
                  <header>
                    <span class="argo-graph-icon"><ScrollText size={15} /></span>
                    <div><small>Pod logs · {argoLog.namespace}</small><strong title={argoLog.pod}>{argoLog.pod}</strong></div>
                    <span class="log-stream-state log-stream-{argoLogStatus}">{argoLogLoading ? 'Loading…' : argoLogStatus === 'live' ? 'Live' : argoLogStatus === 'reconnecting' ? 'Connecting…' : argoLogStatus === 'ended' ? 'Container stopped' : 'Snapshot'}</span>
                    <button type="button" class="topology-popup-close" aria-label="Close logs" on:click={closeArgoLogs}>×</button>
                  </header>
                  <div class="argo-log-tools">
                    {#if argoLogContainers.length > 1}<label>Container <select value={argoLogContainer} on:change={(event) => argoLog && openArgoPodLogs(argoLog.pod, argoLog.namespace, event.currentTarget.value)}>{#each argoLogContainers as container}<option value={container}>{container}</option>{/each}</select></label>{/if}
                    <button type="button" class:log-tool-button-active={argoLogFollow} class="log-tool-button" on:click={() => { argoLogFollow = !argoLogFollow; if (argoLogFollow && argoLogViewport) argoLogViewport.scrollTop = argoLogViewport.scrollHeight; }}>{argoLogFollow ? 'Following' : 'Follow'}</button>
                    <button type="button" class="log-tool-button" on:click={() => argoLog && openArgoPodLogs(argoLog.pod, argoLog.namespace, argoLogContainer)}><RefreshCw size={13} />Reload</button>
                    <button type="button" class="log-tool-button" on:click={() => { const target = argoLog; if (target && selectedArgoApp) { closeArgoLogs(); void openPodLogs({ name: target.pod, namespace: target.namespace }, [], `Argo CD · ${selectedArgoApp.name}`); } }}>Open full view</button>
                  </div>
                  {#if argoLogError}<p class="topology-popup-note">{argoLogError}</p>{/if}
                  <pre class="live-log-output argo-log-output" bind:this={argoLogViewport} on:scroll={argoLogScrolled}>{#if argoLogEntries.length}{#each argoLogEntries as entry}<span class="log-line log-level-{entry.level}" class:log-line-multi={entry.lines > 1}><span class="log-time" title={entry.stamp}>{entry.time}</span><span class="log-text">{entry.text}</span></span>{/each}{:else if !argoLogLoading}No log lines yet. New lines appear here as the container writes them.{/if}</pre>
                </section>
              {/if}
              <div class="argo-app-body">
                {#if argoAppTab === 'overview'}
                  <div class="argo-overview-grid">
                    {#if argoProblemResources.length || app.conditions.length}
                      <section class="argo-card argo-card-wide argo-card-attention">
                        <header><strong>Needs attention</strong><small>{argoProblemResources.length} resource{argoProblemResources.length === 1 ? '' : 's'}{app.conditions.length ? ` · ${app.conditions.length} condition${app.conditions.length === 1 ? '' : 's'}` : ''}</small></header>
                        {#each app.conditions as condition}<p class="argo-condition">{condition}</p>{/each}
                        <div class="argo-problem-list">{#each argoProblemResources.slice(0, 8) as resource}<button type="button" on:click={() => { argoAppTab = 'resources'; argoResourceSearch = resource.name; }}><span class="argo-kind">{resource.kind}</span><strong>{resource.name}</strong>{#if resource.sync === 'OutOfSync'}<b class="ov-status ov-status-warn">OutOfSync</b>{/if}{#if ['Degraded', 'Missing'].includes(resource.health)}<b class="ov-status ov-status-bad">{resource.health}</b>{/if}{#if resource.requiresPruning}<b class="ov-status ov-status-none">Prune</b>{/if}{#if resource.healthMessage}<small>{resource.healthMessage}</small>{/if}</button>{/each}</div>
                      </section>
                    {/if}
                    {#each app.sources as source, index}
                      <section class="argo-card">
                        <header><strong>Source{app.sources.length > 1 ? ` ${index + 1}` : ''}</strong><b class="argo-type-badge">{source.type}</b></header>
                        <dl class="argo-facts"><div><dt>Repository</dt><dd class="argo-copyable"><span title={source.repoURL}>{source.repo || '—'}</span>{#if source.repoURL}<button type="button" aria-label="Copy repository URL" on:click={() => copyText(source.repoURL, 'repository URL')}><Copy size={12} /></button>{/if}</dd></div>{#if source.chart}<div><dt>Chart</dt><dd>{source.chart}</dd></div>{:else}<div><dt>Path</dt><dd><code>{source.path || '.'}</code></dd></div>{/if}<div><dt>Target revision</dt><dd><code>{source.targetRevision}</code></dd></div>{#if source.valueFiles.length}<div><dt>Value files</dt><dd>{#each source.valueFiles as file}<code>{file}</code>{/each}</dd></div>{/if}</dl>
                        {#if source.parameters.length}<div class="argo-parameters"><span>Parameters</span>{#each source.parameters as parameter}<div><code>{parameter.name}</code><b title={parameter.value}>{parameter.value}</b></div>{/each}</div>{/if}
                      </section>
                    {/each}
                    <section class="argo-card">
                      <header><strong>Destination</strong>{#if app.inCluster}<b class="argo-type-badge">This cluster</b>{/if}</header>
                      <dl class="argo-facts"><div><dt>Cluster</dt><dd>{app.destination.split(' / ')[0]}</dd></div><div><dt>Namespace</dt><dd>{app.destinationNamespace || '—'}</dd></div><div><dt>Sync policy</dt><dd>{app.automated ? `Automated${app.automated.prune ? ' · prune' : ''}${app.automated.selfHeal ? ' · self-heal' : ''}` : 'Manual'}</dd></div>{#if app.syncOptions.length}<div><dt>Sync options</dt><dd>{#each app.syncOptions as option}<code>{option}</code>{/each}</dd></div>{/if}<div><dt>Created</dt><dd>{app.createdAt ? `${resourceAge(app.createdAt)} ago` : '—'}</dd></div>{#if app.reconciledAt}<div><dt>Reconciled</dt><dd>{resourceAge(app.reconciledAt)} ago</dd></div>{/if}</dl>
                    </section>
                    {#if app.images.length}
                      <section class="argo-card"><header><strong>Images</strong><small>{app.images.length}</small></header><div class="argo-chip-list">{#each app.images as image}<code title={image}>{image}</code>{/each}</div></section>
                    {/if}
                    {#if app.externalURLs.length}
                      <section class="argo-card"><header><strong>Links</strong><small>From Ingress and Service status</small></header><div class="argo-link-list">{#each app.externalURLs as url}<div><span title={url}>{url}</span><button type="button" aria-label={`Copy ${url}`} on:click={() => copyText(url, 'link')}><Copy size={12} /></button></div>{/each}</div></section>
                    {/if}
                    <section class="argo-card">
                      <header><strong>Resources</strong><small>{app.resources.length} managed</small></header>
                      <div class="argo-mini-stats">
                        <div><span>Healthy</span><strong>{app.resources.filter((resource) => resource.health === 'Healthy').length}</strong></div>
                        <div><span>Out of sync</span><strong class:argo-text-warn={app.resources.some((resource) => resource.sync === 'OutOfSync')}>{app.resources.filter((resource) => resource.sync === 'OutOfSync').length}</strong></div>
                        <div><span>Degraded</span><strong class:argo-text-bad={app.resources.some((resource) => ['Degraded', 'Missing'].includes(resource.health))}>{app.resources.filter((resource) => ['Degraded', 'Missing'].includes(resource.health)).length}</strong></div>
                      </div>
                      <button type="button" class="argo-link-button" on:click={() => (argoAppTab = 'resources')}>View resource tree →</button>
                    </section>
                  </div>
                {:else if argoAppTab === 'graph'}
                  {@const summary = argoGraphHealth.summary}
                  <div class="argo-graph-toolbar">
                    <div class="argo-graph-filters" role="radiogroup" aria-label="Show resources">
                      <button type="button" role="radio" aria-checked={argoGraphFilter === 'all'} class:active={argoGraphFilter === 'all'} on:click={() => (argoGraphFilter = 'all')}>All<b>{argoGraphNodes.length - 1}</b></button>
                      {#if summary.failures.length}<button type="button" role="radio" aria-checked={argoGraphFilter === 'problems'} class:active={argoGraphFilter === 'problems'} class="argo-filter-bad" on:click={() => (argoGraphFilter = argoGraphFilter === 'problems' ? 'all' : 'problems')}><HeartCrack size={12} />Problems<b>{summary.failures.length}</b></button>{/if}
                      {#each ['Healthy', 'Progressing', 'Degraded', 'Suspended', 'Missing'] as health}{#if summary.health[health]}<button type="button" role="radio" aria-checked={argoGraphFilter === health} class:active={argoGraphFilter === health} class="argo-tone-{argoTone(health)}" on:click={() => (argoGraphFilter = argoGraphFilter === health ? 'all' : health)}><svelte:component this={argoHealthIcon(health)} size={12} />{health}<b>{summary.health[health]}</b></button>{/if}{/each}
                      {#if summary.outOfSync}<button type="button" role="radio" aria-checked={argoGraphFilter === 'OutOfSync'} class:active={argoGraphFilter === 'OutOfSync'} class="argo-tone-warn" on:click={() => (argoGraphFilter = argoGraphFilter === 'OutOfSync' ? 'all' : 'OutOfSync')}><CircleArrowUp size={12} />Out of sync<b>{summary.outOfSync}</b></button>{/if}
                    </div>
                    <div class="argo-graph-zoom" role="group" aria-label="Zoom"><button type="button" aria-label="Zoom out" on:click={() => zoomArgoGraph(-0.1)}>−</button><output>{Math.round(argoGraphScale * 100)}%</output><button type="button" aria-label="Zoom in" on:click={() => zoomArgoGraph(0.1)}>+</button><button type="button" class="argo-graph-fit" on:click={() => fitArgoGraph()}>Fit</button></div>
                  </div>
                  {#if summary.failures.length}
                    <div class="argo-graph-failures" aria-label="Failing resources">
                      {#each summary.failures.slice(0, 6) as failure (failure.id)}
                        <button type="button" class="argo-tone-{argoTone(failure.health)}" title="Show on the graph" on:click={() => focusArgoGraphNode(failure.id)}><svelte:component this={argoHealthIcon(failure.health)} size={13} /><strong>{failure.kind} {failure.name}</strong><span>{failure.reason}</span></button>
                      {/each}
                      {#if summary.failures.length > 6}<small>+{summary.failures.length - 6} more · use Problems to see them all</small>{/if}
                    </div>
                  {/if}
                  {#if !app.inCluster || argoTreeError || (argoTreeLoading && !argoTreeNodes.length)}<p class="argo-graph-note">{app.inCluster ? (argoTreeError ? `Live Pods and ReplicaSets are unavailable: ${argoTreeError}` : 'Finding ReplicaSets and Pods…') : 'Showing managed resources only; live Pods are shown for apps deployed to this cluster.'}</p>{/if}
                  {#if argoGraph}
                    <!-- svelte-ignore a11y_no_static_element_interactions -->
                    <div class="argo-graph-scroll argo-graph-viewport" bind:this={argoGraphViewport} on:pointerdown={panArgoGraph} on:wheel={argoGraphZoomKeys}>
                      <div class="argo-graph-sizer" style:width={`${argoGraph.width * argoGraphScale + 160}px`} style:height={`${argoGraph.height * argoGraphScale + 120}px`}>
                        <div class="argo-graph" style:width={`${argoGraph.width}px`} style:height={`${argoGraph.height}px`} style:transform={`scale(${argoGraphScale})`}>
                          <svg class="argo-graph-edges" width={argoGraph.width} height={argoGraph.height} aria-hidden="true">{#each argoGraph.edges as edge (edge.to)}{@const tone = argoTone(edge.tone || 'Unknown')}<path d={edge.path} class:argo-edge-flow={tone === 'bad' || tone === 'warn'} class:argo-graph-dim={argoGraphFilter !== 'all' && !matchesFilter(argoGraphFilter === 'problems' ? 'problems' : argoGraphFilter, argoGraph.nodes.find((candidate) => candidate.id === edge.to) ?? { id: '', parent: null, kind: '', name: '' }, argoGraphHealth.nodes.get(edge.to))} class="argo-edge argo-tone-{tone}" />{/each}</svg>
                          {#each argoGraph.nodes as node (node.id)}
                            {@const health = argoGraphHealth.nodes.get(node.id)}
                            {@const own = health?.health || node.health || ''}
                            {@const tone = node.more ? 'none' : argoTone(own || (node.sync === 'OutOfSync' ? 'OutOfSync' : 'Unknown'))}
                            <button type="button" class:argo-graph-root={node.id === 'app'} class:argo-graph-more={Boolean(node.more)} class:argo-graph-dim={argoGraphFilter !== 'all' && node.id !== 'app' && !matchesFilter(argoGraphFilter, node, health)} class:argo-graph-focus={argoGraphFocus === node.id} class:argo-graph-missing={own === 'Missing'} class="argo-graph-node argo-tone-{tone}" style:left={`${node.x}px`} style:top={`${node.y}px`} title={`${node.kind} ${node.namespace ? `${node.namespace}/` : ''}${node.name}${own ? ` · ${own}` : ''}${node.sync ? ` · ${node.sync}` : ''}${node.info ? `\n${node.info}` : ''}`} on:click={() => openArgoGraphNode(node)}>
                              {#if node.more}<strong>{node.name}</strong><small>{health?.problemsBelow ? `${health.problemsBelow} failing · ` : ''}show all {node.kind}s</small>
                              {:else}
                                <span class="argo-graph-icon">{#if node.id === 'app'}<GitBranch size={16} />{:else}<svelte:component this={TOPOLOGY_ICONS[node.kind] || Boxes} size={15} />{/if}</span>
                                <span class="argo-graph-text">
                                  <small>{node.kind}</small>
                                  <strong>{node.name}</strong>
                                  {#if health?.pod}
                                    <em class="argo-pod-line"><span class="argo-pod-containers" aria-label={`${health.pod.ready} of ${health.pod.total} containers ready`}>{#each Array.from({ length: Math.min(health.pod.total, 8) }) as _, index}<i class:ready={index < health.pod.ready}></i>{/each}</span>{health.pod.state}{#if health.pod.restarts}<b class="argo-pod-restarts" title={`${health.pod.restarts} restarts`}>↻ {health.pod.restarts}</b>{/if}</em>
                                  {:else if node.id === 'app'}<em>{own || 'Unknown'} · {node.sync || 'Unknown'}{node.info ? ` · ${node.info}` : ''}</em>
                                  {:else if isProblem(own) && (node.info || own)}<em class="argo-graph-reason">{node.info || own}</em>
                                  {:else if node.info}<em>{node.info}</em>{/if}
                                </span>
                                <span class="argo-graph-status">
                                  {#if own}<span class="argo-graph-health argo-tone-{argoTone(own)}" title={`Health: ${own}`}><svelte:component this={argoHealthIcon(own)} size={14} class={own === 'Progressing' ? 'workspace-loading-spinner' : ''} /></span>{/if}
                                  {#if node.sync}<span class="argo-graph-syncstate argo-tone-{argoTone(node.sync)}" title={`Sync: ${node.sync}`}><svelte:component this={argoSyncIcon(node.sync)} size={14} /></span>{/if}
                                </span>
                                {#if health && health.problemsBelow && !isProblem(own) && node.id !== 'app'}<span class="argo-graph-below" title="Resources below this one are failing">{health.problemsBelow} failing below</span>{/if}
                              {/if}
                            </button>
                          {/each}
                        </div>
                      </div>
                    </div>
                    <small class="argo-graph-hint">{app.inCluster ? 'Live objects refresh every 10 seconds' : 'Managed resources'} · drag to pan · ⌘ + scroll to zoom · click a resource to open it</small>
                  {/if}
                {:else if argoAppTab === 'parameters'}
                  <div class="argo-parameters-page">
                    {#each app.sources as source, index}
                      <section class="argo-card">
                        <header><strong>{source.type}{app.sources.length > 1 ? ` · source ${index + 1}` : ''}</strong><small title={source.repoURL}>{source.repo}{source.chart ? ` · ${source.chart}` : source.path ? ` · ${source.path}` : ''} @ {source.targetRevision}</small></header>
                        {#if source.options.length}<dl class="argo-facts">{#each source.options as item}<div><dt>{item.label}</dt><dd>{item.value}</dd></div>{/each}</dl>{/if}
                        {#if source.valueFiles.length}<div class="argo-parameters"><span>Value files</span>{#each source.valueFiles as file}<div><code>{file}</code><b></b></div>{/each}</div>{/if}
                        {#if source.parameters.length}<div class="argo-parameters"><span>{source.type === 'Kustomize' ? 'Images and settings' : 'Parameters'}</span>{#each source.parameters as parameter}<div><code>{parameter.name}</code><b title={parameter.value}>{parameter.value}</b></div>{/each}</div>{/if}
                        {#if source.values}<div class="argo-values"><div><span>Values</span><button type="button" class="argo-node-actions-copy" on:click={() => copyText(source.values, 'values')}><Copy size={12} />Copy</button></div><pre>{source.values}</pre></div>{/if}
                        {#if !source.options.length && !source.valueFiles.length && !source.parameters.length && !source.values}<p class="gw-empty">This source uses its defaults; no {source.type} parameters are overridden.</p>{/if}
                      </section>
                    {/each}
                  </div>
                {:else if argoAppTab === 'resources'}
                  <div class="argo-resource-toolbar">
                    <div class="argo-segmented" role="group" aria-label="Resource filter">
                      {#each [['all', 'All', app.resources.length], ['outofsync', 'Out of sync', app.resources.filter((resource) => resource.sync === 'OutOfSync').length], ['unhealthy', 'Unhealthy', app.resources.filter((resource) => ['Degraded', 'Missing', 'Progressing', 'Suspended'].includes(resource.health)).length], ['prune', 'Needs prune', app.resources.filter((resource) => resource.requiresPruning).length]] as [value, label, count]}<button type="button" aria-pressed={argoResourceFilter === value} on:click={() => (argoResourceFilter = value as typeof argoResourceFilter)}>{label}<i>{count}</i></button>{/each}
                    </div>
                    <label class="argo-search"><Search size={13} /><input bind:value={argoResourceSearch} placeholder="Filter resources" aria-label="Filter application resources" spellcheck="false" /></label>
                  </div>
                  <div class="argo-tree">
                    <div class="argo-tree-root"><span class="argo-app-mark"><GitBranch size={14} /></span><strong>{app.name}</strong><span class="argo-badge argo-tone-{argoTone(app.health)}"><svelte:component this={argoHealthIcon(app.health)} size={12} />{app.health}</span><span class="argo-badge argo-tone-{argoTone(app.sync)}"><svelte:component this={argoSyncIcon(app.sync)} size={12} />{app.sync}</span></div>
                    {#each argoResourceGroups as [kind, resources]}
                      <div class="argo-tree-group">
                        <button type="button" class="argo-tree-kind" aria-expanded={!collapsedArgoKinds[kind]} on:click={() => (collapsedArgoKinds = { ...collapsedArgoKinds, [kind]: !collapsedArgoKinds[kind] })}><ChevronRight size={13} class={collapsedArgoKinds[kind] ? '' : 'argo-chevron-open'} /><strong>{kind}</strong><small>{resources.length}</small>{#if resources.some((resource) => ['Degraded', 'Missing'].includes(resource.health))}<b class="ov-dot ov-dot-bad"></b>{:else if resources.some((resource) => resource.sync === 'OutOfSync')}<b class="ov-dot argo-dot-warn"></b>{/if}</button>
                        {#if !collapsedArgoKinds[kind]}
                          {#each resources as resource (argoResourceKey(resource))}
                            {@const pods = argoPodChildren[argoResourceKey(resource)]}
                            <div class="argo-tree-node">
                              <div class="argo-node-row">
                                {#if argoHasPods(app, resource)}<button type="button" class="argo-node-toggle" aria-label={pods ? `Hide Pods for ${resource.name}` : `Show Pods for ${resource.name}`} on:click={() => toggleArgoPods(resource)}><ChevronRight size={12} class={pods ? 'argo-chevron-open' : ''} /></button>{:else}<span class="argo-node-toggle"></span>{/if}
                                <span class="argo-node-health argo-tone-{argoTone(resource.health || 'Unknown')}" title={resource.health || 'No health check'}><svelte:component this={resource.health ? argoHealthIcon(resource.health) : CircleCheck} size={14} /></span>
                                <div class="argo-node-name"><strong>{resource.name}</strong><small>{resource.namespace || 'cluster-scoped'}{resource.hook ? ' · hook' : ''}{resource.healthMessage ? ` · ${resource.healthMessage}` : ''}</small></div>
                                <span class="argo-badge argo-tone-{argoTone(resource.sync)}"><svelte:component this={argoSyncIcon(resource.sync)} size={12} />{resource.sync || 'Unknown'}</span>
                                {#if resource.requiresPruning}<span class="argo-badge argo-tone-none">Prune</span>{/if}
                                <div class="argo-node-actions">
                                  <button type="button" title={`Sync only ${resource.kind} ${resource.name}`} disabled={app.operation === 'Running'} on:click={() => openArgoDialog({ action: 'sync', app, resources: [resource] })}>Sync</button>
                                  {#if app.inCluster && argoDescriptor(resource)}<button type="button" title="Open" on:click={() => openArgoResource(resource)}>Open →</button>{/if}
                                </div>
                              </div>
                              {#if pods}
                                <div class="argo-pod-children">
                                  {#if pods.loading}<p>Finding Pods…</p>{:else if pods.error}<p>{pods.error}</p>{:else if !pods.pods.length}<p>No live Pods.</p>{:else}
                                    {#each pods.pods as pod}<button type="button" class="argo-pod-row" title="Open logs" on:click={() => openPodLogs(pod, pods.pods, `Argo CD · ${app.name}`)}><span class="ov-dot ov-dot-{workloadStatusTone(pod).includes('bad') || workloadStatusTone(pod).includes('error') ? 'bad' : (pod.status === 'Running' || pod.status === 'Succeeded') ? 'ok' : 'none'}"></span><strong>{pod.name}</strong><small>{pod.status || '—'} · {podContainerSummary(pod)} ready · {pod.restarts ?? 0} restarts · {resourceAge(pod.createdAt)}</small><em>Logs →</em></button>{/each}
                                  {/if}
                                </div>
                              {/if}
                            </div>
                          {/each}
                        {/if}
                      </div>
                    {:else}<div class="argo-empty"><strong>No resources match</strong><small>Try another filter.</small></div>{/each}
                  </div>
                {:else if argoAppTab === 'sync'}
                  {#if app.lastOperation}
                    {@const op = app.lastOperation}
                    <section class="argo-card argo-sync-summary">
                      <div class="argo-sync-headline"><span class="argo-badge argo-tone-{argoTone(op.phase)}">{op.phase}</span>{#if op.dryRun}<span class="argo-badge argo-tone-none">Dry run</span>{/if}{#if op.prune}<span class="argo-badge argo-tone-none">Prune</span>{/if}<p>{op.message || 'No message'}</p></div>
                      <dl class="argo-facts argo-facts-inline"><div><dt>Revision</dt><dd><code>{op.revision || '—'}</code></dd></div><div><dt>Started</dt><dd>{op.startedAt ? `${resourceAge(op.startedAt)} ago` : '—'}</dd></div><div><dt>Duration</dt><dd>{op.startedAt ? argoDuration(op.startedAt, op.finishedAt) : '—'}</dd></div><div><dt>Initiated by</dt><dd>{op.initiatedBy}</dd></div>{#if op.retryCount}<div><dt>Retries</dt><dd>{op.retryCount}</dd></div>{/if}</dl>
                    </section>
                    <section class="argo-card">
                      <header><strong>Result per resource</strong><small>{op.results.length}</small></header>
                      {#if op.results.length}<div class="argo-result-table"><div class="argo-result-row argo-result-head"><span>Resource</span><span>Phase</span><span>Result</span><span>Message</span></div>{#each op.results as result}<div class="argo-result-row"><span><small class="argo-kind">{result.kind}</small>{result.name}</span><span>{result.hookPhase || result.syncPhase || '—'}</span><span><b class="ov-status ov-status-{result.status === 'Synced' || result.status === 'Pruned' ? 'ok' : result.status === 'SyncFailed' ? 'bad' : 'none'}">{result.status || '—'}</b></span><span class="argo-result-message" title={result.message}>{result.message || '—'}</span></div>{/each}</div>{:else}<p class="gw-empty">No per-resource results were recorded.</p>{/if}
                    </section>
                  {:else}<div class="argo-empty"><Clock size={22} /><strong>No sync has run yet</strong><small>Use Sync to apply the target revision.</small></div>{/if}
                {:else if argoAppTab === 'history'}
                  {#if app.history.length}
                    <ol class="argo-history">
                      {#each app.history as entry, index}
                        <li class:argo-history-current={index === 0}>
                          <span class="argo-history-dot"></span>
                          <div class="argo-history-body"><div><strong>#{entry.id}</strong><code>{entry.revision || '—'}</code>{#if index === 0}<span class="argo-badge argo-tone-ok">Current</span>{/if}</div><small>{entry.deployedAt ? `Deployed ${resourceAge(entry.deployedAt)} ago` : 'Deploy time unknown'}{entry.startedAt && entry.deployedAt ? ` · took ${argoDuration(entry.startedAt, entry.deployedAt)}` : ''} · by {entry.initiatedBy}</small>{#if entry.source}<small class="argo-muted" title={entry.source}>{entry.source}</small>{/if}</div>
                          {#if index > 0}<button type="button" class="secondary" disabled={Boolean(app.automated) || app.operation === 'Running'} title={app.automated ? 'Turn off auto-sync first; Argo CD would sync forward again' : `Roll back to #${entry.id}`} on:click={() => openArgoDialog({ action: 'rollback', app, historyId: entry.id, revision: entry.revision })}><Undo2 size={13} />Roll back</button>{/if}
                        </li>
                      {/each}
                    </ol>
                  {:else}<div class="argo-empty"><Clock size={22} /><strong>No deployment history</strong><small>Argo CD records each successful sync here.</small></div>{/if}
                {:else}
                  {#if loadingArgoEvents && !argoEvents.length}<div class="drawer-state"><i></i>Reading events…</div>
                  {:else if argoEventsError}<div class="argo-empty"><strong>Events could not be loaded</strong><small>{argoEventsError}</small></div>
                  {:else if !argoEvents.length}<div class="argo-empty"><ScrollText size={22} /><strong>No recent events</strong><small>Kubernetes keeps events for about an hour.</small></div>
                  {:else}
                    <div class="argo-events">{#each argoEvents as event}<div class:argo-event-warning={event.eventType === 'Warning'} class="argo-event"><span class="ov-dot ov-dot-{event.eventType === 'Warning' ? 'bad' : 'ok'}"></span><div><strong>{event.reason || event.eventType}</strong><p>{event.message || ''}</p></div><small>{event.lastObserved ? `${resourceAge(event.lastObserved)} ago` : ''}{event.count && event.count > 1 ? ` · ×${event.count}` : ''}</small></div>{/each}</div>
                  {/if}
                {/if}
              </div>
            </div>
          {:else if argoTab === 'apps'}
          <div class="ov-kpis argo-kpis">
            <div class="ov-kpi"><span>Applications</span><strong>{argoSummary.total}</strong><em>{argoSummary.progressing} progressing</em></div>
            <div class:ov-kpi-warn={argoSummary.outOfSync > 0} class="ov-kpi"><span>Synced</span><strong>{argoSummary.synced}<small>/{argoSummary.total}</small></strong><em>{argoSummary.outOfSync} out of sync</em></div>
            <div class:ov-kpi-warn={argoSummary.degraded > 0} class="ov-kpi"><span>Healthy</span><strong>{argoSummary.healthy}<small>/{argoSummary.total}</small></strong><em>{argoSummary.degraded} degraded or missing</em></div>
            <div class:ov-kpi-warn={argoSummary.attention.length > 0} class="ov-kpi"><span>Needs attention</span><strong>{argoSummary.attention.length}</strong><em>{argoSummary.attention.length ? 'Out of sync, degraded, or failed' : 'Everything looks settled'}</em></div>
          </div>
          {#if argoError}
            <div class="events-error"><GitBranch size={24} /><div><h3>Applications could not be loaded</h3><p>{argoError}</p></div><button class="secondary" on:click={() => loadArgoApps(true)}>Try again</button></div>
          {:else if loadingArgo && argoClusterId !== activeClusterId}
            <div class="drawer-state"><i></i>Reading Argo CD applications…</div>
          {:else if !visibleArgoApps.length}
            <div class="argo-empty"><GitBranch size={22} /><strong>{argoApps.length ? (argoFilter === 'attention' && !argoSearch ? 'No applications need attention' : 'No applications match') : 'No Argo CD applications found'}</strong><small>{argoApps.length ? 'Try another filter.' : 'Applications you can list will appear here.'}</small></div>
          {:else}
            <div class="argo-body">
              <div class="argo-table" role="table" aria-label="Argo CD applications" style:--argo-app-grid={gridTemplate(argoAppColumns, 'argo:applications', columnWidths, draggingColumnScope)} style:--argo-table-min={`${tableMinWidth(argoAppColumns, 'argo:applications', 32, 12, columnWidths, draggingColumnScope)}px`}>
                <div class="argo-row argo-app-row argo-row-head" role="row">{@render resizableHeaderCells(argoAppColumns, 'argo:applications')}</div>
                {#each visibleArgoApps as app (argoKey(app))}
                  <button type="button" role="row" class="argo-row argo-app-row" on:click={() => openArgoApp(app)}>
                    <span class="argo-app-name"><strong>{app.name}</strong><small>{app.project}{app.attention.length ? ` · ${app.attention.join(', ')}` : ''}</small></span>
                    <span><span class="argo-badge argo-tone-{argoTone(app.health)}"><svelte:component this={argoHealthIcon(app.health)} size={12} />{app.health}</span></span>
                    <span><span class="argo-badge argo-tone-{argoTone(app.sync)}"><svelte:component this={argoSyncIcon(app.sync)} size={12} />{app.sync}</span></span>
                    <span class="argo-muted">{app.operation || '—'}{app.lastOperation?.finishedAt ? ` · ${resourceAge(app.lastOperation.finishedAt)}` : ''}</span>
                    <span class="argo-muted" title={app.source}>{app.source}</span>
                    <span class="argo-muted" title={app.destination}>{app.destination}</span>
                  </button>
                {/each}
              </div>
            </div>
          {/if}
          {:else if argoTab === 'sets'}
            <div class:argo-body-detail={selectedArgoSet} class="argo-body" style:--argo-list-percent={`${Math.round(argoListPercent)}%`}>
              <div class="argo-table" role="table" aria-label="Argo CD ApplicationSets">
                <div class="argo-row argo-set-row argo-row-head" role="row"><span>ApplicationSet</span><span>Generators</span><span>Apps</span><span>Status</span></div>
                {#each visibleArgoSets as set (`${set.namespace}/${set.name}`)}
                  <button type="button" role="row" class:argo-row-selected={selectedArgoSetKey === `${set.namespace}/${set.name}`} class="argo-row argo-set-row" on:click={() => (selectedArgoSetKey = selectedArgoSetKey === `${set.namespace}/${set.name}` ? '' : `${set.namespace}/${set.name}`)}>
                    <span class="argo-app-name"><strong>{set.name}</strong><small>{set.project} · {set.namespace}</small></span>
                    <span class="argo-muted">{set.generators.join(', ') || '—'}</span>
                    <span>{set.generated}</span>
                    <span><b class="ov-status ov-status-{set.attention.length ? 'bad' : 'ok'}">{set.attention.length ? 'Error' : 'Healthy'}</b></span>
                  </button>
                {:else}<div class="argo-empty"><GitBranch size={22} /><strong>{argoSets.length ? 'No ApplicationSets match' : 'No ApplicationSets found'}</strong></div>{/each}
              </div>
              {#if selectedArgoSet}<!-- svelte-ignore a11y_no_noninteractive_tabindex --><div class="pane-splitter" role="separator" tabindex="0" aria-orientation="vertical" aria-label="Resize the list and details" use:dragResize={{ value: argoListPercent, min: 30, max: 75, reset: 60, step: 2, fromPointer: percentOfContainer, onChange: (value) => (argoListPercent = value), onCommit: (value) => savePaneSize(layoutStorageKeys.argoList, value) }}></div>{/if}
              {#if selectedArgoSet}
                {@const set = selectedArgoSet}
                <aside class="argo-details" aria-label={`${set.name} details`}>
                  <header><div><strong>{set.name}</strong><small>{set.namespace} · ApplicationSet</small></div><button type="button" class="argo-close" aria-label="Close ApplicationSet details" on:click={() => (selectedArgoSetKey = '')}>×</button></header>
                  {#if set.attention.length}<div class="argo-attention">{#each set.attention as reason}<span>{reason}</span>{/each}</div>{/if}
                  <dl class="argo-properties"><div><dt>Generators</dt><dd>{set.generators.join(', ') || '—'}</dd></div><div><dt>Template name</dt><dd><code>{set.template}</code></dd></div><div><dt>Project</dt><dd>{set.project}</dd></div><div><dt>Sync policy</dt><dd>{set.policy}</dd></div><div><dt>Applications</dt><dd>{set.generated}</dd></div></dl>
                  {#if set.conditions.length}<section class="argo-section"><strong>Conditions</strong><div class="argo-resources">{#each set.conditions as condition}<div><span title={condition.message}>{condition.type}{#if condition.message}<small> · {condition.message}</small>{/if}</span><b class="ov-status ov-status-{condition.ok ? 'ok' : 'bad'}">{condition.ok ? 'OK' : 'Check'}</b></div>{/each}</div></section>{/if}
                  {#if argoApps.some((app) => app.owner === set.name)}<section class="argo-section"><strong>Generated applications</strong><div class="argo-resources">{#each argoApps.filter((app) => app.owner === set.name) as app}<div><span>{app.name}</span><b class="ov-status ov-status-{argoTone(app.sync)}">{app.sync}</b><b class="ov-status ov-status-{argoTone(app.health)}">{app.health}</b></div>{/each}</div></section>{/if}
                </aside>
              {/if}
            </div>
          {:else}
            <div class:argo-body-detail={selectedArgoProject} class="argo-body" style:--argo-list-percent={`${Math.round(argoListPercent)}%`}>
              <div class="argo-table" role="table" aria-label="Argo CD projects">
                <div class="argo-row argo-set-row argo-row-head" role="row"><span>Project</span><span>Destinations</span><span>Apps</span><span>Roles</span></div>
                {#each visibleArgoProjects as project (`${project.namespace}/${project.name}`)}
                  <button type="button" role="row" class:argo-row-selected={selectedArgoProjectKey === `${project.namespace}/${project.name}`} class="argo-row argo-set-row" on:click={() => (selectedArgoProjectKey = selectedArgoProjectKey === `${project.namespace}/${project.name}` ? '' : `${project.namespace}/${project.name}`)}>
                    <span class="argo-app-name"><strong>{project.name}</strong><small>{project.description || project.namespace}</small></span>
                    <span class="argo-muted" title={project.destinations.join(', ')}>{project.destinations.join(', ') || '—'}</span>
                    <span>{project.apps}</span>
                    <span>{project.roles}</span>
                  </button>
                {:else}<div class="argo-empty"><GitBranch size={22} /><strong>{argoProjects.length ? 'No projects match' : 'No projects found'}</strong></div>{/each}
              </div>
              {#if selectedArgoProject}<!-- svelte-ignore a11y_no_noninteractive_tabindex --><div class="pane-splitter" role="separator" tabindex="0" aria-orientation="vertical" aria-label="Resize the list and details" use:dragResize={{ value: argoListPercent, min: 30, max: 75, reset: 60, step: 2, fromPointer: percentOfContainer, onChange: (value) => (argoListPercent = value), onCommit: (value) => savePaneSize(layoutStorageKeys.argoList, value) }}></div>{/if}
              {#if selectedArgoProject}
                {@const project = selectedArgoProject}
                <aside class="argo-details" aria-label={`${project.name} details`}>
                  <header><div><strong>{project.name}</strong><small>{project.namespace} · AppProject</small></div><button type="button" class="argo-close" aria-label="Close project details" on:click={() => (selectedArgoProjectKey = '')}>×</button></header>
                  {#if project.description}<p class="argo-muted">{project.description}</p>{/if}
                  <dl class="argo-properties"><div><dt>Applications</dt><dd>{project.apps}</dd></div><div><dt>Roles</dt><dd>{project.roles}</dd></div><div><dt>Sync windows</dt><dd>{project.syncWindows || 'None'}</dd></div><div><dt>Cluster resources</dt><dd>{project.clusterResources ? `${project.clusterResources} allowed kinds` : 'None allowed'}</dd></div></dl>
                  <section class="argo-section"><strong>Source repositories <small>{project.sources.length}</small></strong><div class="policy-rules">{#each project.sources as source}<code>{source}</code>{:else}<span class="argo-muted">None allowed</span>{/each}</div></section>
                  <section class="argo-section"><strong>Destinations <small>{project.destinations.length}</small></strong><div class="policy-rules">{#each project.destinations as destination}<code>{destination}</code>{:else}<span class="argo-muted">None allowed</span>{/each}</div></section>
                  {#if argoApps.some((app) => app.project === project.name)}<section class="argo-section"><strong>Applications</strong><div class="argo-resources">{#each argoApps.filter((app) => app.project === project.name) as app}<div><span>{app.name}</span><b class="ov-status ov-status-{argoTone(app.sync)}">{app.sync}</b><b class="ov-status ov-status-{argoTone(app.health)}">{app.health}</b></div>{/each}</div></section>{/if}
                </aside>
              {/if}
            </div>
          {/if}
        </section>
      {:else if activeView === 'OCM'}
        <section class="argo-page panel ocm-page">
          <header class="argo-heading">
            <div class="argo-tabs" role="tablist" aria-label="Open Cluster Management">
              <button type="button" role="tab" aria-selected={ocmTab === 'clusters'} on:click={() => (ocmTab = 'clusters')}>Clusters<b>{ocmClusters.length}</b></button>
              {#if ocmDescriptors.sets}<button type="button" role="tab" aria-selected={ocmTab === 'sets'} on:click={() => (ocmTab = 'sets')}>Cluster sets<b>{ocmSets.length}</b></button>{/if}
              {#if ocmDescriptors.placements}<button type="button" role="tab" aria-selected={ocmTab === 'placements'} on:click={() => (ocmTab = 'placements')}>Placements<b>{ocmPlacements.length}</b></button>{/if}
              {#if ocmDescriptors.works}<button type="button" role="tab" aria-selected={ocmTab === 'works'} on:click={() => (ocmTab = 'works')}>ManifestWorks<b>{ocmWorks.length}</b></button>{/if}
              {#if ocmDescriptors.policies}<button type="button" role="tab" aria-selected={ocmTab === 'policies'} on:click={() => (ocmTab = 'policies')}>Policies<b>{ocmPolicies.length}</b></button>{/if}
            </div>
            {#if ocmTab === 'clusters'}<div class="argo-heading-controls"><label class="argo-search"><Search size={13} /><input bind:value={ocmSearch} placeholder="Filter clusters, labels, or claims" aria-label="Filter managed clusters" spellcheck="false" /></label></div>{/if}
          </header>
          {#if ocmError}
            <div class="events-error"><Globe size={24} /><div><h3>The hub could not be read</h3><p>{ocmError}</p></div><button class="secondary" on:click={() => loadOcm(true)}>Try again</button></div>
          {:else if loadingOcm && !ocmClusters.length}
            <div class="drawer-state"><i></i>Reading managed clusters…</div>
          {:else if ocmTab === 'clusters'}
            <div class="ov-kpis argo-kpis">
              <div class="ov-kpi"><span>Managed clusters</span><strong>{ocmSummary.total}</strong><em>{ocmSets.length} cluster set{ocmSets.length === 1 ? '' : 's'}</em></div>
              <div class="ov-kpi"><span>Available</span><strong>{ocmSummary.healthy}<small>/{ocmSummary.total}</small></strong><em>Reporting to the hub</em></div>
              <div class:ov-kpi-warn={ocmSummary.degraded > 0} class="ov-kpi"><span>Unavailable</span><strong>{ocmSummary.degraded}</strong><em>{ocmSummary.degraded ? 'Not reporting or unhealthy' : 'All clusters reporting'}</em></div>
              <div class:ov-kpi-warn={ocmSummary.pending > 0} class="ov-kpi"><span>Pending</span><strong>{ocmSummary.pending}</strong><em>{ocmSummary.pending ? 'Not yet accepted or joined' : 'None waiting'}</em></div>
            </div>
            {#if !visibleOcmClusters.length}<div class="argo-empty"><Globe size={22} /><strong>{ocmClusters.length ? 'No clusters match' : 'No managed clusters registered'}</strong><small>{ocmClusters.length ? 'Try another filter.' : 'Clusters appear here once they register with this hub.'}</small></div>
            {:else}
              <div class:argo-body-detail={selectedOcm} class="argo-body" style:--argo-list-percent={`${Math.round(argoListPercent)}%`}>
                <div class="argo-table" role="table" aria-label="Managed clusters" style:--ocm-grid={gridTemplate(ocmClusterColumns, 'ocm:clusters', columnWidths, draggingColumnScope)} style:--ocm-table-min={`${tableMinWidth(ocmClusterColumns, 'ocm:clusters', 32, 12, columnWidths, draggingColumnScope)}px`}>
                  <div class="argo-row ocm-row argo-row-head" role="row">{@render resizableHeaderCells(ocmClusterColumns, 'ocm:clusters')}</div>
                  {#each visibleOcmClusters as cluster (cluster.name)}
                    <button type="button" role="row" class:argo-row-selected={selectedOcmCluster === cluster.name} class="argo-row ocm-row" on:click={() => (selectedOcmCluster = selectedOcmCluster === cluster.name ? '' : cluster.name)}>
                      <span class="argo-app-name"><strong>{cluster.name}</strong><small title={cluster.url}>{cluster.url.replace(/^https?:\/\//, '') || '—'}</small></span>
                      <span><span class="argo-badge argo-tone-{ocmTone(cluster.health)}">{cluster.health === 'Healthy' ? 'Available' : cluster.health === 'Degraded' ? 'Unavailable' : cluster.health}</span></span>
                      {#if !ocmCompact}
                        <span class="argo-muted">{cluster.clusterSet || '—'}</span>
                        <span class="argo-muted">{cluster.kubernetes || '—'}</span>
                        <span class="argo-muted">{ocmClaim(cluster, 'platform.open-cluster-management.io', 'product.open-cluster-management.io') || '—'}</span>
                        <span class="argo-muted">{cluster.cpu || '—'}</span>
                        <span class="argo-muted">{cluster.memory || '—'}</span>
                      {/if}
                    </button>
                  {/each}
                </div>
                {#if selectedOcm}
                  {@const cluster = selectedOcm}
                  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
                  <div class="pane-splitter" role="separator" tabindex="0" aria-orientation="vertical" aria-label="Resize the list and details" use:dragResize={{ value: argoListPercent, min: 30, max: 75, reset: 60, step: 2, fromPointer: percentOfContainer, onChange: (value) => (argoListPercent = value), onCommit: (value) => savePaneSize(layoutStorageKeys.argoList, value) }}></div>
                  <aside class="argo-details" aria-label={`${cluster.name} details`}>
                    <header><div><strong>{cluster.name}</strong><small>{cluster.clusterSet ? `Cluster set ${cluster.clusterSet}` : 'No cluster set'}</small></div><button type="button" class="argo-close" aria-label="Close cluster details" on:click={() => (selectedOcmCluster = '')}>×</button></header>
                    <dl class="argo-properties">
                      <div><dt>Accepted</dt><dd><span class="argo-badge argo-tone-{cluster.accepted ? 'ok' : 'warn'}">{cluster.accepted ? 'Yes' : 'Waiting for the hub'}</span></dd></div>
                      <div><dt>Joined</dt><dd><span class="argo-badge argo-tone-{cluster.joined ? 'ok' : 'warn'}">{cluster.joined ? 'Yes' : 'Not yet'}</span></dd></div>
                      <div><dt>API server</dt><dd>{cluster.url || '—'}</dd></div>
                      <div><dt>Kubernetes</dt><dd>{cluster.kubernetes || '—'}</dd></div>
                      <div><dt>Allocatable</dt><dd>{cluster.cpu || '—'} · {cluster.memory || '—'}</dd></div>
                    </dl>
                    <section class="argo-section"><strong>Conditions</strong><div class="argo-resources ocm-mini-list">{#each cluster.conditions as condition}<div><span title={condition.message}>{condition.type.replace('ManagedClusterCondition', '').replace('ManagedCluster', '')}{#if condition.message}<small> · {condition.message}</small>{/if}</span><b class="ov-status ov-status-{ocmTone(condition.status)}">{condition.status}</b></div>{:else}<div><span>No conditions reported</span></div>{/each}</div></section>
                    {#if ocmAddons.some((addon) => addon.cluster === cluster.name)}<section class="argo-section"><strong>Add-ons</strong><div class="argo-resources ocm-mini-list">{#each ocmAddons.filter((addon) => addon.cluster === cluster.name) as addon}<div><span>{addon.name}</span><b class="ov-status ov-status-{ocmTone(addon.available)}">{addon.available === 'True' ? 'Available' : addon.available === 'False' ? 'Unavailable' : 'Unknown'}</b></div>{/each}</div></section>{/if}
                    {#if ocmWorks.some((work) => work.cluster === cluster.name)}<section class="argo-section"><strong>ManifestWorks</strong><div class="argo-resources ocm-mini-list">{#each ocmWorks.filter((work) => work.cluster === cluster.name) as work}<div><span>{work.name}<small> · {work.resources} resources</small></span><b class="ov-status ov-status-{ocmTone(work.health)}">{work.health}</b></div>{/each}</div></section>{/if}
                    {#if cluster.claims.length}<section class="argo-section"><strong>Cluster claims</strong><div class="argo-parameters">{#each cluster.claims as claim}<div><code>{claim.name}</code><b title={claim.value}>{claim.value}</b></div>{/each}</div></section>{/if}
                    {#if cluster.taints.length}<section class="argo-section"><strong>Taints</strong><div class="policy-rules">{#each cluster.taints as taint}<code>{taint}</code>{/each}</div></section>{/if}
                    {#if cluster.labels.length}<section class="argo-section"><strong>Labels</strong><div class="inspector-chip-list">{#each cluster.labels as [key, value]}<span><b>{key}</b>{value}</span>{/each}</div></section>{/if}
                  </aside>
                {/if}
              </div>
            {/if}
          {:else if ocmTab === 'sets'}
            <div class="ocm-card-grid">{#each ocmSets as set}<section class="argo-card"><header><strong>{set.name}</strong><b class="argo-type-badge">{set.members} cluster{set.members === 1 ? '' : 's'}</b></header><small class="argo-muted">Membership by {set.selector.toLowerCase()}</small><div class="policy-rules">{#each ocmClusters.filter((cluster) => cluster.clusterSet === set.name || set.name === 'global') as cluster}<code class="ocm-chip ocm-chip-{ocmTone(cluster.health)}">{cluster.name}</code>{/each}</div></section>{:else}<div class="argo-empty"><strong>No cluster sets</strong></div>{/each}</div>
          {:else if ocmTab === 'placements'}
            <div class="ocm-card-grid">{#each ocmPlacements as item}<section class="argo-card"><header><strong>{item.name}</strong><span class="argo-badge argo-tone-{ocmTone(item.satisfied)}">{item.satisfied === 'True' ? 'Satisfied' : item.satisfied === 'False' ? 'Not satisfied' : 'Pending'}</span></header><dl class="argo-facts"><div><dt>Namespace</dt><dd>{item.namespace}</dd></div><div><dt>Cluster sets</dt><dd>{item.clusterSets.join(', ') || 'All bound sets'}</dd></div><div><dt>Clusters</dt><dd>{item.selected} selected · {item.requested} requested</dd></div></dl><div class="policy-rules">{#each item.decisions as decision}<code>{decision}</code>{:else}<span class="argo-muted">No clusters chosen yet</span>{/each}</div></section>{:else}<div class="argo-empty"><strong>No placements</strong></div>{/each}</div>
          {:else if ocmTab === 'works'}
            <div class="argo-table ocm-works" role="table" aria-label="ManifestWorks">
              <div class="argo-row argo-row-head ocm-work-row" role="row"><span>ManifestWork</span><span>Cluster</span><span>Resources</span><span>Applied</span><span>Available</span><span>Status</span></div>
              {#each ocmWorks as work (`${work.cluster}/${work.name}`)}<div class="argo-row ocm-work-row" role="row"><span class="argo-app-name"><strong>{work.name}</strong>{#if work.failing.length}<small title={work.failing.join(', ')}>Failing: {work.failing.join(', ')}</small>{/if}</span><span class="argo-muted">{work.cluster}</span><span>{work.resources}</span><span><b class="ov-status ov-status-{ocmTone(work.applied)}">{work.applied}</b></span><span><b class="ov-status ov-status-{ocmTone(work.available)}">{work.available}</b></span><span><span class="argo-badge argo-tone-{ocmTone(work.health)}">{work.health}</span></span></div>{:else}<div class="argo-empty"><strong>No ManifestWorks</strong></div>{/each}
            </div>
          {:else}
            <div class="ocm-card-grid">{#each ocmPolicies as item}<section class="argo-card"><header><strong>{item.name}</strong><span class="argo-badge argo-tone-{ocmTone(item.compliant)}">{item.disabled ? 'Disabled' : item.compliant}</span></header><dl class="argo-facts"><div><dt>Namespace</dt><dd>{item.namespace}</dd></div><div><dt>Remediation</dt><dd>{item.remediation}</dd></div></dl><div class="policy-rules">{#each item.clusters as entry}<code class="ocm-chip ocm-chip-{ocmTone(entry.compliant)}" title={entry.compliant}>{entry.cluster}</code>{:else}<span class="argo-muted">Not placed on any cluster yet</span>{/each}</div></section>{:else}<div class="argo-empty"><strong>No policies</strong></div>{/each}</div>
          {/if}
        </section>
      {:else if activeView === 'Topology'}
        <section class="argo-page panel topology-page">
          <header class="argo-heading">
            <div></div>
            <div class="argo-heading-controls">
              <label class="topology-toggle"><input type="checkbox" bind:checked={topologyProblemsOnly} />Problems only{#if topologyProblems}<b>{topologyProblems}</b>{/if}</label>
              <label class="argo-search"><Search size={13} /><input bind:value={topologySearch} placeholder="Filter by name, kind, or status" aria-label="Filter topology" spellcheck="false" /></label>
            </div>
          </header>
          {#if topologyError && !topology}
            <div class="events-error"><Waypoints size={24} /><div><h3>The topology could not be loaded</h3><p>{topologyError}</p></div><button class="secondary" on:click={() => loadTopology(true)}>Try again</button></div>
          {:else if !topology || !topologyLayout}
            <div class="argo-empty"><LoaderCircle size={20} class="workspace-loading-spinner" /><strong>Mapping {namespace === 'all namespaces' ? 'the cluster' : namespaceLabel(namespace)}…</strong><small>Reading routes, Services, workloads, Pods, and their references.</small></div>
          {:else}
            <div class="argo-graph-toolbar">
              <div class="argo-graph-legend">
                <span class="argo-badge argo-tone-ok"><Heart size={11} />Healthy</span><span class="argo-badge argo-tone-warn"><LoaderCircle size={11} />Progressing</span><span class="argo-badge argo-tone-bad"><HeartCrack size={11} />Failing or missing</span>
                <span class="topology-relation"><i class="topology-line"></i>routes · selects · owns</span><span class="topology-relation"><i class="topology-line topology-line-uses"></i>uses</span>
              </div>
              <small>{topologyLayout.groups} {topologyLayout.groups === 1 ? 'group' : 'groups'} · {topologyLayout.nodes.length} objects{topologyError ? ` · last refresh failed: ${topologyError}` : ''}</small>
            </div>
            {#if topology.warnings.length}<p class="topology-note">Not included: {topology.warnings.join('; ')}.</p>{/if}
            {#if topologyLayout.nodes.length}
              <div class="argo-graph-scroll topology-scroll">
                <div class="argo-graph" style:width={`${topologyLayout.width}px`} style:height={`${topologyLayout.height}px`}>
                  <svg class="argo-graph-edges" width={topologyLayout.width} height={topologyLayout.height} aria-hidden="true">{#each topologyLayout.edges as edge (`${edge.from}>${edge.to}`)}<path d={edge.path} class="argo-edge topology-edge-{edge.relation} argo-tone-{topologyTone(edge.tone)}" />{/each}</svg>
                  {#each topologyLayout.bands as band (band.namespace)}<div class="topology-band" style:top={`${band.y}px`}><Boxes size={13} /><strong>{band.namespace || 'cluster'}</strong><small>{band.groups} {band.groups === 1 ? 'group' : 'groups'}</small></div>{/each}
                  {#each topologyLayout.nodes as node (node.id)}
                    <button type="button" class:argo-graph-more={Boolean(node.moreOf)} class:topology-missing={node.health === 'Missing'} class:topology-selected={topologySelected !== null && topologyId(node) === topologyId(topologySelected)} class="argo-graph-node topology-node argo-tone-{topologyTone(node.health)}" style:left={`${node.x}px`} style:top={`${node.y}px`} title={`${node.kind} ${node.namespace ? `${node.namespace}/` : ''}${node.name}${node.info ? ` · ${node.info}` : ''}`} on:click={() => openTopologyNode(node)}>
                      {#if node.moreOf}<strong>{node.name}</strong><small>{node.info} · show all</small>
                      {:else}
                        <span class="argo-graph-icon"><svelte:component this={TOPOLOGY_ICONS[node.kind] || Boxes} size={14} /></span>
                        <span class="argo-graph-text"><small>{node.kind === 'PersistentVolumeClaim' ? 'PVC' : node.kind}</small><strong>{node.name}</strong>{#if node.info || node.sharedBy}<em>{[node.info, node.sharedBy ? `shared by ${node.sharedBy} apps` : ''].filter(Boolean).join(' · ')}</em>{/if}</span>
                      {/if}
                    </button>
                  {/each}
                </div>
              </div>
              {#if topologySelected}
                {@const shown = topologyCurrent || topologySelected}
                <div class="topology-popup" role="dialog" aria-label={`${shown.kind} ${shown.name}`} tabindex="-1" use:focusOnMount on:keydown={(event) => event.key === 'Escape' && closeTopologyDetail()}>
                  <header>
                    <span class="argo-graph-icon argo-tone-{topologyTone(shown.health)}"><svelte:component this={TOPOLOGY_ICONS[shown.kind] || Boxes} size={16} /></span>
                    <div><small>{shown.kind}{shown.namespace ? ` · ${shown.namespace}` : ''}</small><strong title={shown.name}>{shown.name}</strong></div>
                    <button type="button" class="topology-popup-close" aria-label="Close details" on:click={closeTopologyDetail}>×</button>
                  </header>
                  <div class="topology-popup-status">
                    <span class="argo-badge argo-tone-{topologyTone(shown.health)}">{shown.health}</span>
                    {#if shown.info}<span>{shown.info}</span>{/if}
                  </div>
                  {#if !topologyCurrent && topologyKey}<p class="topology-popup-note">This object is no longer in the cluster. It was removed after the map was drawn.</p>{/if}
                  {#if shown.health === 'Missing'}<p class="topology-popup-note">Nothing with this name exists in {shown.namespace}. Workloads that use it may fail to start until it is created.</p>{/if}
                  <div class="topology-popup-tabs" role="tablist">
                    {#each [['overview', 'Overview'], ['yaml', 'YAML'], ['events', 'Events']] as [tab, label]}
                      {#if tab !== 'yaml' || shown.kind !== 'Secret'}<button type="button" role="tab" aria-selected={topologyTab === tab} class:active={topologyTab === tab} on:click={() => showTopologyTab(tab as TopologyTab)}>{label}</button>{/if}
                    {/each}
                  </div>
                  <div class="topology-popup-body">
                    {#if topologyTab === 'overview'}
                      {#if loadingTopologyDetail && !topologyDetail}<p class="argo-muted">Loading details…</p>
                      {:else if topologyDetailError}<p class="topology-popup-note">{topologyDetailError}</p>{/if}
                      {#if topologySummary}
                        {#if topologySummary.facts.length}<dl class="argo-facts">{#each topologySummary.facts as item}<div><dt>{item.label}</dt><dd title={item.value}>{item.value}</dd></div>{/each}</dl>{/if}
                        {#if topologySummary.containers.length}
                          <section><h4>Containers</h4>{#each topologySummary.containers as container}<div class="topology-popup-container"><div><strong>{container.name}{container.init ? ' (init)' : ''}</strong><code title={container.image}>{container.image}</code></div>{#if container.state}<span class="argo-badge argo-tone-{container.ready ? 'ok' : container.state === 'Running' || container.state === 'Completed' ? 'warn' : 'bad'}">{container.state}{container.restarts ? ` · ${container.restarts} restarts` : ''}</span>{/if}</div>{/each}</section>
                        {/if}
                        {#if topologySummary.keys.length}<section><h4>{shown.kind === 'Secret' ? 'Keys (values hidden)' : 'Keys'}</h4><div class="policy-rules">{#each topologySummary.keys as key}<code class="ocm-chip">{key}</code>{/each}</div></section>{/if}
                      {/if}
                      {#if topologyLinks.length}
                        <section><h4>Connections</h4>{#each topologyLinks.slice(0, 14) as link}<button type="button" class="topology-popup-link" on:click={() => openTopologyNode(link.node)}><span>{link.label}</span><b class="argo-tone-{topologyTone(link.node.health)}"><svelte:component this={TOPOLOGY_ICONS[link.node.kind] || Boxes} size={12} />{link.node.kind} {link.node.name}</b></button>{/each}{#if topologyLinks.length > 14}<small class="argo-muted">+{topologyLinks.length - 14} more</small>{/if}</section>
                      {/if}
                      {#if topologySummary?.labels.length}<section><h4>Labels</h4><div class="policy-rules">{#each topologySummary.labels as item}<code class="ocm-chip" title={`${item.label}=${item.value}`}>{item.label}={item.value}</code>{/each}</div></section>{/if}
                    {:else if topologyTab === 'yaml'}
                      {#if topologyDetail?.yaml}<div class="argo-values"><div><span>Manifest</span><button type="button" class="argo-node-actions-copy" on:click={() => copyText(topologyDetail?.yaml || '', 'YAML')}><Copy size={12} />Copy</button></div><pre>{topologyDetail.yaml}</pre></div>
                      {:else}<p class="argo-muted">{loadingTopologyDetail ? 'Loading…' : topologyDetailError || 'No manifest available.'}</p>{/if}
                    {:else}
                      {#if loadingTopologyEvents}<p class="argo-muted">Loading events…</p>
                      {:else if topologyEvents.length}{#each topologyEvents as event}<div class="topology-popup-event"><span class="argo-badge argo-tone-{event.eventType === 'Warning' ? 'bad' : 'ok'}">{event.reason || event.eventType}</span><p>{event.message}</p><small>{eventAge(event)}{event.count && event.count > 1 ? ` · ×${event.count}` : ''}</small></div>{/each}
                      {:else}<p class="argo-muted">No recent events for this object.</p>{/if}
                    {/if}
                  </div>
                  {#if shown.health !== 'Missing' && topologyCurrent}
                    <footer>
                      {#if shown.kind === 'Pod'}<button type="button" class="secondary" on:click={() => openTopologyIn(shown, 'logs')}><ScrollText size={13} />Logs</button><button type="button" class="secondary" on:click={() => openTopologyIn(shown, 'shell')}><Terminal size={13} />Shell</button>{/if}
                      <button type="button" class="secondary" on:click={() => openTopologyIn(shown, 'open')}>Open in {topologyDescriptor(shown)?.category === 'Workloads' ? 'Workloads' : 'Resources'}</button>
                    </footer>
                  {/if}
                </div>
              {/if}
              {#if topologyLayout.hidden}<p class="topology-note">{topologyLayout.hidden} more objects are not drawn. Pick a namespace or filter to see them.</p>{/if}
            {:else}
              <div class="argo-empty"><strong>{topologySearch || topologyProblemsOnly ? 'Nothing matches' : 'No objects here'}</strong><small>{topologyProblemsOnly ? 'No failing or missing objects in this scope.' : topologySearch ? 'Try a different filter.' : 'This namespace has no workloads, Services, or routes.'}</small></div>
            {/if}
          {/if}
        </section>
      {:else if activeView === 'Helm'}
        <section class="argo-page panel helm-page">
          <header class="argo-heading">
            <div></div>
            <div class="argo-heading-controls"><label class="argo-search"><Search size={13} /><input bind:value={helmSearch} placeholder="Filter by name, chart, or status" aria-label="Filter Helm releases" spellcheck="false" /></label></div>
          </header>
          {#if helmError}
            <div class="events-error"><Package size={24} /><div><h3>Helm releases could not be loaded</h3><p>{helmError}</p></div><button class="secondary" on:click={() => loadHelmReleases(true)}>Try again</button></div>
          {:else if loadingHelm && !helmReleases.length}
            <div class="drawer-state"><i></i>Reading Helm releases…</div>
          {:else if !visibleHelmReleases.length}
            <div class="argo-empty"><Package size={22} /><strong>{helmReleases.length ? 'No releases match' : 'No Helm releases found'}</strong><small>{helmReleases.length ? 'Try another filter.' : 'Releases installed with Helm 3 appear here.'}</small></div>
          {:else}
            <div class:argo-body-detail={selectedHelmRelease} class="argo-body" style:--argo-list-percent={`${Math.round(helmListPercent)}%`}>
              <div class="argo-table" role="table" aria-label="Helm releases" style:--helm-grid={gridTemplate(helmColumns, 'helm:releases', columnWidths, draggingColumnScope)} style:--helm-table-min={`${tableMinWidth(helmColumns, 'helm:releases', 32, 12, columnWidths, draggingColumnScope)}px`}>
                <div class="argo-row helm-row argo-row-head" role="row">{@render resizableHeaderCells(helmColumns, 'helm:releases')}</div>
                {#each visibleHelmReleases as release (helmKey(release))}
                  <button type="button" role="row" class:argo-row-selected={selectedHelmKey === helmKey(release)} class="argo-row helm-row" on:click={() => { helmDetailTab = 'values'; void loadHelmDetail(release); }}>
                    <span class="argo-app-name"><strong>{release.name}</strong><small>{release.description}</small></span>
                    {#if !helmCompact}<span class="argo-muted">{release.namespace}</span>{/if}
                    {#if !helmCompact}<span class="argo-muted" title={`${release.chart}-${release.chartVersion}`}>{release.chart} {release.chartVersion}</span>{/if}
                    {#if !helmCompact}<span class="argo-muted">{release.appVersion || '—'}</span><span>{release.revision}</span>{/if}
                    <span><span class="argo-badge argo-tone-{helmTone(release.status)}">{release.status}</span></span>
                    {#if !helmCompact}<span class="argo-muted">{release.updated ? resourceAge(release.updated) : '—'}</span>{/if}
                  </button>
                {/each}
              </div>
              {#if selectedHelmRelease}
                <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
                <div class="pane-splitter" role="separator" tabindex="0" aria-orientation="vertical" aria-label="Resize the list and details" use:dragResize={{ value: helmListPercent, min: 30, max: 75, reset: 58, step: 2, fromPointer: percentOfContainer, onChange: (value) => (helmListPercent = value), onCommit: () => undefined }}></div>
                {@const release = helmDetail?.release || selectedHelmRelease}
                <aside class="argo-details helm-details" aria-label={`${release.name} details`}>
                  <header><div><strong>{release.name}</strong><small>{release.namespace} · revision {release.revision}</small></div><button type="button" class="argo-close" aria-label="Close release details" on:click={() => { selectedHelmKey = ''; helmDetail = null; }}>×</button></header>
                  <div class="argo-attention"><span class="argo-badge argo-tone-{helmTone(release.status)}">{release.status}</span></div>
                  <dl class="argo-properties">
                    <div><dt>Chart</dt><dd>{release.chart} <code>{release.chartVersion}</code></dd></div>
                    <div><dt>App version</dt><dd>{release.appVersion || '—'}</dd></div>
                    <div><dt>Updated</dt><dd>{release.updated ? `${resourceAge(release.updated)} ago` : '—'}</dd></div>
                    {#if release.description}<div><dt>Last action</dt><dd>{release.description}</dd></div>{/if}
                    {#if helmDetail?.chartDescription}<div><dt>About</dt><dd>{helmDetail.chartDescription}</dd></div>{/if}
                  </dl>
                  <div class="argo-actions helm-actions">
                    <button type="button" class="secondary" title="Open the built-in CLI with this command; nothing runs until you press Enter" on:click={() => prefillCli(`helm history ${release.name} -n ${release.namespace}`)}><Terminal size={13} />History in CLI</button>
                    <button type="button" class="secondary" title="Open the built-in CLI with this command" on:click={() => prefillCli(`helm upgrade ${release.name} <chart> -n ${release.namespace} --reuse-values`)}><Terminal size={13} />Upgrade in CLI</button>
                  </div>
                  <div class="argo-app-tabs" role="tablist" aria-label="Release sections">{#each [['values', 'Values'], ['notes', 'Notes'], ['manifest', 'Manifest'], ['history', `History ${helmDetail?.history.length || ''}`]] as [tab, label]}<button type="button" role="tab" aria-selected={helmDetailTab === tab} on:click={() => (helmDetailTab = tab as typeof helmDetailTab)}>{label}</button>{/each}</div>
                  {#if loadingHelmDetail && !helmDetail}<div class="drawer-state"><i></i>Reading the release…</div>
                  {:else if helmDetailError}<p class="gw-empty">{helmDetailError}</p>
                  {:else if helmDetail}
                    {#if helmDetailTab === 'values'}
                      {#if helmDetail.values}<div class="argo-values"><div><span>User-supplied values (helm get values)</span><button type="button" class="argo-node-actions-copy" on:click={() => copyText(helmDetail?.values || '', 'values')}><Copy size={12} />Copy</button></div><pre>{helmDetail.values}</pre></div>{:else}<p class="gw-empty">This release uses the chart's default values.</p>{/if}
                    {:else if helmDetailTab === 'notes'}
                      {#if helmDetail.notes}<div class="argo-values"><pre>{helmDetail.notes}</pre></div>{:else}<p class="gw-empty">The chart has no release notes.</p>{/if}
                    {:else if helmDetailTab === 'manifest'}
                      <div class="argo-values"><div><span>Rendered manifest</span><button type="button" class="argo-node-actions-copy" on:click={() => copyText(helmDetail?.manifest || '', 'manifest')}><Copy size={12} />Copy</button></div><pre>{helmDetail.manifest}</pre></div>
                    {:else}
                      <ol class="argo-history">{#each helmDetail.history as entry, index (entry.revision)}<li class:argo-history-current={entry.revision === release.revision}><span class="argo-history-dot"></span><div class="argo-history-body"><div><strong>#{entry.revision}</strong><span class="argo-badge argo-tone-{helmTone(entry.status)}">{entry.status}</span></div><small>{entry.chart} {entry.chartVersion} · app {entry.appVersion || '—'} · {entry.updated ? `${resourceAge(entry.updated)} ago` : ''}</small>{#if entry.description}<small>{entry.description}</small>{/if}</div><div class="helm-history-actions">{#if entry.revision !== release.revision}<button type="button" class="secondary" on:click={() => loadHelmDetail(release, entry.revision)}>View</button>{/if}{#if index > 0}<button type="button" class="secondary" title="Open the built-in CLI with this command; nothing runs until you press Enter" on:click={() => prefillCli(`helm rollback ${release.name} ${entry.revision} -n ${release.namespace}`)}><Undo2 size={13} />Rollback in CLI</button>{/if}</div></li>{/each}</ol>
                    {/if}
                  {/if}
                </aside>
              {/if}
            </div>
          {/if}
        </section>
      {:else if activeView === 'Events'}
        <section class="events-page panel">
          <div class="events-heading">
            <div></div>
            <div class="events-actions"><small>{eventsObservedAt ? `Updated ${formatObservedTime(eventsObservedAt)}` : 'Not loaded yet'}</small></div>
          </div>
          {#if !activeClusterId}
            <div class="events-empty"><ScrollText size={28} /><h3>Select a cluster first</h3><p>Events are fetched only after a live cluster is selected.</p></div>
          {:else if loadingEvents && !clusterEvents.length}
            <div class="events-loading"><i></i><div><h3>Reading cluster events…</h3><p>Fetching the latest Kubernetes Event objects.</p></div></div>
          {:else if eventsError}
            <div class="events-error"><ScrollText size={24} /><div><h3>Events could not be loaded</h3><p>{eventsError}</p></div><button class="secondary" on:click={() => loadClusterEvents(true)}>Try again</button></div>
          {:else}
            <div class="events-toolbar">
              <label class="events-search"><Search size={15} /><input bind:value={eventSearch} placeholder="Filter events, reasons, objects…" aria-label="Filter cluster events" /></label>
              <div class="events-filter" role="group" aria-label="Event severity"><button class:active={eventTypeFilter === 'All'} on:click={() => (eventTypeFilter = 'All')}>All <b>{namespaceClusterEvents.length}</b></button><button class:active={eventTypeFilter === 'Warning'} on:click={() => (eventTypeFilter = 'Warning')}>Warnings <b>{namespaceClusterEvents.filter((event) => event.eventType === 'Warning').length}</b></button><button class:active={eventTypeFilter === 'Normal'} on:click={() => (eventTypeFilter = 'Normal')}>Normal <b>{namespaceClusterEvents.filter((event) => event.eventType !== 'Warning').length}</b></button></div>
            </div>
            {#if visibleClusterEvents.length}
              <div class="events-groups" role="list" aria-label="Events grouped by object">
                {#each groupedClusterEvents as group (group.key)}
                  <section class:events-group-warning={group.warnings > 0} class="events-group" role="listitem">
                    <header><span class="events-group-kind">{group.kind}</span>{#if canOpenReference(group.kind)}<button type="button" class="ref-link events-group-link" title={`Open ${group.kind} ${group.name}`} on:click={() => openReference({ kind: group.kind, name: group.name, namespace: group.namespace || undefined })}><span>{group.name}</span><ArrowRight size={12} /></button>{:else}<strong>{group.name}</strong>{/if}{#if group.namespace}<em>{group.namespace}</em>{/if}<span class="events-group-summary">{#if group.warnings}<b class="ov-status ov-status-warn">{group.warnings} warning{group.warnings === 1 ? '' : 's'}</b>{/if}{group.events.length} event{group.events.length === 1 ? '' : 's'} · {eventAge(group.events[0])}</span></header>
                    <ul>{#each group.events as event}<li class:events-line-warning={event.eventType === 'Warning'}><i></i><strong>{event.reason || event.eventType}</strong><span title={event.message || ''}>{event.message || 'No message'}</span>{#if event.count && event.count > 1}<small>×{event.count}</small>{/if}<time datetime={event.lastObserved || event.firstObserved || ''} title={formatObservedTime(event.lastObserved || event.firstObserved)}>{eventAge(event)}</time></li>{/each}</ul>
                  </section>
                {/each}
              </div>
            {:else}
              <div class="events-empty"><ScrollText size={28} /><h3>{namespaceClusterEvents.length ? 'No matching events' : 'No recent events'}</h3><p>{namespaceClusterEvents.length ? 'Try a different filter or severity.' : namespace === 'all namespaces' ? 'This cluster has not returned any retained Kubernetes events.' : `No retained events were returned for ${namespaceLabel(namespace)}.`}</p></div>
            {/if}
          {/if}
        </section>
      {:else if activeView === 'Overview'}
        {#if !activeClusterId}
          <section class="empty-view"><div class="explore-orbit"><i></i><i></i><b>⌁</b></div><h2>Select a cluster</h2><p>{clusters.length} kubeconfig context{clusters.length === 1 ? '' : 's'} loaded locally. Click one in the sidebar when you are ready to authenticate and connect.</p></section>
        {:else if catalogError}
          <section class="empty-view"><div class="explore-orbit"><i></i><i></i><b>!</b></div><h2>{activeCluster} needs attention</h2><p>{catalogError}</p><button class="primary" on:click={refreshActiveCluster}>Try connecting again</button></section>
        {:else if loadingOverview && !clusterOverview}
          <section class="overview-loading"><i></i><div><h2>Reading cluster signals…</h2><p>Loading Nodes and current metrics only for {activeCluster}.</p></div></section>
        {:else if overviewError}
          <section class="overview-error panel"><div><span>!</span><div><h2>Node overview is unavailable</h2><p>{overviewError}</p></div></div><button class="secondary" disabled={loadingOverview} on:click={() => loadClusterOverview(true)}>Try again</button></section>
        {:else if clusterOverview}
          {#snippet nodeInspector(node: NodeOverview)}
                  <div class="node-inspector">
                    <div class="node-inspector-heading"><div><p class="eyebrow">Node details</p><h3>{node.name}</h3><p>{node.ready ? 'Ready and accepting workloads' : 'Not ready · scheduling may be affected'}</p></div><span class:node-inspector-not-ready={!node.ready} class="node-inspector-status">{node.ready ? 'Ready' : 'Not ready'}</span></div>
                    <div class="node-detail-tabs" role="tablist" aria-label="Node detail sections">
                      {#each nodeDetailTabs as tab}
                        <button class:node-detail-tab-active={nodeDetailTab === tab} role="tab" aria-selected={nodeDetailTab === tab} on:click={() => (nodeDetailTab = tab)}>{tab}</button>
                      {/each}
                    </div>
                    <div class="node-detail-tab-panel" role="tabpanel">
                      {#if nodeDetailTab === 'Overview'}
                        <div class="node-detail-grid">
                          <div><span>Architecture</span><strong>{node.architecture || '—'}</strong></div><div><span>OS image</span><strong>{node.osImage || '—'}</strong></div><div><span>Kubelet</span><strong>{node.kubeletVersion || '—'}</strong></div><div><span>Runtime</span><strong>{node.containerRuntimeVersion || '—'}</strong></div>
                        </div>
                        <div class="node-metrics-grid">
                          <section class="node-metric-card node-metric-cpu"><div class="node-metric-heading"><span>CPU usage</span><strong>{cpuMetricLabel(node.cpuUsage)}</strong><b>{usagePercentLabel(node.cpuUsagePercent)}</b></div>{#if node.cpuUsagePercent != null}<div class="usage-meter" aria-label={`CPU ${usagePercentLabel(node.cpuUsagePercent)}`}><i style:width={`${node.cpuUsagePercent}%`}></i></div>{/if}<small>{node.cpuUsage ? `${cpuMetricLabel(node.cpuUsage)} used of ${cpuMetricLabel(node.cpuCapacity)} · ${remainingPercentLabel(node.cpuUsagePercent)}` : `Capacity ${cpuMetricLabel(node.cpuCapacity)}`}</small></section>
                          <section class="node-metric-card node-metric-memory"><div class="node-metric-heading"><span>Memory usage</span><strong>{memoryLabel(node.memoryUsage)}</strong><b>{usagePercentLabel(node.memoryUsagePercent)}</b></div>{#if node.memoryUsagePercent != null}<div class="usage-meter memory-meter" aria-label={`Memory ${usagePercentLabel(node.memoryUsagePercent)}`}><i style:width={`${node.memoryUsagePercent}%`}></i></div>{/if}<small>{node.memoryUsage ? `${memoryLabel(node.memoryUsage)} used of ${node.memoryCapacity ? memoryLabel(node.memoryCapacity) : 'unknown capacity'} · ${remainingPercentLabel(node.memoryUsagePercent)}` : `Capacity ${node.memoryCapacity ? memoryLabel(node.memoryCapacity) : 'unavailable'}`}</small></section>
                        </div>
                      {:else if nodeDetailTab === 'Allocation'}
                        <section class="node-detail-section node-detail-section-expanded"><div class="node-detail-section-heading"><strong>Capacity & allocation</strong><small>{node.unschedulable ? 'Cordoned' : 'Schedulable'}</small></div><div class="node-property-list">{#each node.capacity as property}<div><span>{property.key}</span><strong>{resourceQuantityLabel(property.key, property.value)}</strong><small>allocatable {property.key === 'cpu' ? cpuMetricLabel(node.allocatable.find((candidate) => candidate.key === property.key)?.value) : node.allocatable.find((candidate) => candidate.key === property.key)?.value || '—'}</small></div>{/each}</div></section>
                      {:else if nodeDetailTab === 'Network'}
                        <section class="node-detail-section node-detail-section-expanded"><div class="node-detail-section-heading"><strong>Network & identity</strong><small>{node.podCidrs.length ? node.podCidrs.join(' · ') : 'Pod CIDR unavailable'}</small></div><div class="node-property-list">{#each node.addresses as address}<div><span>{address.type}</span><strong>{address.address}</strong></div>{/each}{#if node.providerId}<div><span>Provider</span><strong>{node.providerId}</strong></div>{/if}{#if node.uid}<div><span>UID</span><strong>{node.uid}</strong></div>{/if}</div></section>
                      {:else if nodeDetailTab === 'Health'}
                        <div class="node-detail-columns node-health-grid"><section class="node-detail-section"><div class="node-detail-section-heading"><strong>Conditions</strong><small>{node.conditions.length}</small></div><div class="node-condition-list">{#each node.conditions as condition}<div><span class:condition-false={condition.status !== 'True'}>{condition.status === 'True' ? '●' : '○'}</span><strong>{condition.type}</strong><small>{condition.reason || condition.message || condition.status}</small></div>{/each}</div></section><section class="node-detail-section"><div class="node-detail-section-heading"><strong>Taints</strong><small>{node.taints.length}</small></div>{#if node.taints.length}<div class="node-condition-list">{#each node.taints as taint}<div><span class="condition-false">!</span><strong>{taint.key}</strong><small>{taint.value ? `${taint.value} · ` : ''}{taint.effect}</small></div>{/each}</div>{:else}<p class="node-detail-empty">No taints are currently applied.</p>{/if}</section></div>
                      {:else}
                        <div class="node-metadata-panel"><section><div class="node-detail-section-heading"><strong>Labels</strong><small>{node.labels.length}</small></div>{#if node.labels.length}<div class="node-metadata-grid">{#each node.labels as property}<span><b>{property.key}</b><em>{property.value}</em></span>{/each}</div>{:else}<p class="node-detail-empty">No labels were returned.</p>{/if}</section><section><div class="node-detail-section-heading"><strong>Annotations</strong><small>{node.annotations.length}</small></div>{#if node.annotations.length}<div class="node-metadata-grid">{#each node.annotations as property}<span><b>{property.key}</b><em>{property.value}</em></span>{/each}</div>{:else}<p class="node-detail-empty">No annotations were returned.</p>{/if}</section></div>
                      {/if}
                    </div>
                  </div>
          {/snippet}
          <section class="cluster-overview-dashboard ov-health">
            <section class="ov-kpis" aria-label="Cluster summary">
              <div class="ov-kpi"><span>Nodes</span><strong>{readyNodeCount}<small>/{clusterOverview.nodes.length}</small></strong><em>{clusterOverview.nodes.length - readyNodeCount ? `${clusterOverview.nodes.length - readyNodeCount} not ready` : 'All ready'}</em></div>
              <div class="ov-kpi"><span>CPU</span><strong>{clusterOverview.totals.cpuUsagePercent == null ? '—' : percentLabel($cpuPercentTween)}<small>{clusterOverview.totals.cpuUsagePercent == null ? '' : '%'}</small></strong><em>{clusterOverview.totals.cpuUsage ? cpuLabel(clusterOverview.totals.cpuUsage) : 'No metrics'} of {cpuLabel(clusterOverview.totals.cpuCapacity)}</em><i class="ov-bar ov-bar-{usageTone(clusterOverview.totals.cpuUsagePercent)}"><b style:width={`${clusterOverview.totals.cpuUsagePercent || 0}%`}></b></i></div>
              <div class="ov-kpi"><span>Memory</span><strong>{clusterOverview.totals.memoryUsagePercent == null ? '—' : percentLabel($memoryPercentTween)}<small>{clusterOverview.totals.memoryUsagePercent == null ? '' : '%'}</small></strong><em>{clusterOverview.totals.memoryUsage ? memoryLabel(clusterOverview.totals.memoryUsage) : 'No metrics'} of {memoryLabel(clusterOverview.totals.memoryCapacity)}</em><i class="ov-bar ov-bar-{usageTone(clusterOverview.totals.memoryUsagePercent)}"><b style:width={`${clusterOverview.totals.memoryUsagePercent || 0}%`}></b></i></div>
              <div class:ov-kpi-warn={overviewIssueNodes.length} class="ov-kpi"><span>Health</span><strong>{overviewIssueNodes.length ? overviewIssueNodes.length : 'OK'}</strong><em>{overviewIssueNodes.length ? `node${overviewIssueNodes.length === 1 ? '' : 's'} need attention` : 'No node conditions'}</em></div>
            </section>
            <section class="ov-table panel" aria-label="Nodes" style:--ov-grid={gridTemplate(overviewNodeColumns, 'overview:nodes', columnWidths, draggingColumnScope)} style:--ov-table-min={`${tableMinWidth(overviewNodeColumns, 'overview:nodes', 36, 14, columnWidths, draggingColumnScope)}px`}>
              <header><h2>Nodes</h2>{#if clusterOverview.metricsSampledAt}{#key clusterOverview.metricsSampledAt}<small class:ov-freshness-late={metricsLate} class="ov-freshness" title={`metrics-server sampled at ${new Date(clusterOverview.metricsSampledAt).toLocaleTimeString()}`}><i></i>Metrics {metricsAgeLabel(metricsAgeSeconds)}{metricsLate ? ' · waiting for metrics-server' : metricsCadenceSeconds ? ` · new samples about every ${Math.round(metricsCadenceSeconds)}s` : ''}</small>{/key}{:else}<small>Updated {new Date(clusterOverview.observedAt).toLocaleTimeString()}</small>{/if}</header>
              <div class="ov-table-head" role="row">{@render resizableHeaderCells(overviewNodeColumns, 'overview:nodes')}</div>
              {#each clusterOverview.nodes as node}
                <button type="button" class:ov-row-active={node.name === selectedNode?.name} class="ov-row" on:click={() => { selectedNodeName = node.name; nodeDetailTab = 'Overview'; }}>
                  <strong>{node.name}</strong>
                  <span><b class="ov-status ov-status-{nodeStatus(node).tone}">{nodeStatus(node).label}</b></span>
                  <span class="ov-muted">{node.roles.join(', ') || 'worker'}</span>
                  <span class="ov-meter">{#if node.cpuUsagePercent != null}<i class="ov-bar ov-bar-{usageTone(node.cpuUsagePercent)}"><b style:width={`${node.cpuUsagePercent}%`}></b></i><small>{percentLabel(node.cpuUsagePercent)}%</small>{:else}<small>—</small>{/if}</span>
                  <span class="ov-meter">{#if node.memoryUsagePercent != null}<i class="ov-bar ov-bar-{usageTone(node.memoryUsagePercent)}"><b style:width={`${node.memoryUsagePercent}%`}></b></i><small>{percentLabel(node.memoryUsagePercent)}%</small>{:else}<small>—</small>{/if}</span>
                  <span class="ov-muted">{node.kubeletVersion || '—'}</span>
                </button>
              {/each}
            </section>
            {#if selectedNode}<section class="ov-details panel">{@render nodeInspector(selectedNode)}</section>{/if}
          </section>
        {:else}
          <section class="overview-loading"><i></i><div><h2>Preparing cluster overview…</h2><p>Waiting for the first live node response.</p></div></section>
        {/if}
      {:else if activeView === 'Resources'}
        <section class="resource-workbench panel">
          {#if !activeClusterId}
            <div class="connection-error"><strong>Select a cluster to begin</strong></div>
          {:else if catalogError}
            <div class="connection-error"><strong>Unable to connect to {activeCluster}</strong><p>{catalogError}</p><button class="secondary" on:click={refreshActiveCluster}>Try again</button></div>
          {:else if loadingCatalog}
            <div class="connection-error"><strong>Connecting to {activeCluster}…</strong><p>Reading the live API catalog and namespaces.</p></div>
          {:else}
            {#if areaPage === ESO_AREA}
              <ExternalSecrets overview={esoShown} loading={esoLoading} error={esoError} busy={esoBusy} showNamespace={severalNamespaces} onOpen={openExternalSecretObject} onSync={syncExternalSecret} onRestart={restartSecretUser} onReload={() => void loadExternalSecrets()} />
            {:else if areaPage}
              <div class="area-page"><p>Choose a type under {areaPage}</p></div>
            {:else if !selectedResource}
              <div class="resource-home">
                <header>
                  <h2>{customApiWorkspace ? 'Custom resources' : 'Resources'}</h2>
                  <label class="resource-object-search"><Search size={14} /><input bind:value={resourceDirectorySearch} placeholder="Find a resource type" aria-label="Find a resource type" spellcheck="false" />{#if resourceDirectorySearch}<button type="button" aria-label="Clear search" on:click={() => (resourceDirectorySearch = '')}>×</button>{/if}</label>
                </header>
                {#if !resourceDirectorySections.length}
                  <div class="resource-object-empty"><strong>{resourceDirectorySearch.trim() ? `No type matches “${resourceDirectorySearch.trim()}”` : 'No resource types available'}</strong><p>{resourceDirectorySearch.trim() ? 'Try a kind like Service, or an API group.' : 'Your identity cannot list any resource types here.'}</p></div>
                {:else}
                  {#if recentDirectoryResources.length}
                    <div class="resource-recent"><span>Recent</span>{#each recentDirectoryResources as resource}<button type="button" on:click={() => openDirectoryResource(resource)}><svelte:component this={resourceIcon(resource)} size={14} strokeWidth={1.8} />{kindLabel(resource)}</button>{/each}</div>
                  {/if}
                  {#each resourceDirectorySections as section}
                    <section aria-label={section.title}>
                      <h3>{section.title}</h3>
                      <div class="resource-tiles">{#each section.resources as resource}<button type="button" title={`${resource.kind} · ${resource.apiVersion}${resource.namespaced ? '' : ' · cluster-wide'}`} on:click={() => openDirectoryResource(resource)}><svelte:component this={resourceIcon(resource)} size={17} strokeWidth={1.7} /><span><strong>{kindLabel(resource)}</strong><small>{kindInfo(resource) || (resource.namespaced ? 'In a namespace' : 'Cluster-wide')}</small></span></button>{/each}</div>
                    </section>
                  {/each}
                {/if}
              </div>
            {:else}
            {#if sidebarHidden}<nav class="kind-tabs resource-kind-tabs" aria-label="Resource types"><button type="button" class="kind-tab-all" title="All resource types" on:click={showResourceDirectory}><LayoutGrid size={14} />{customApiWorkspace ? 'All custom types' : 'All types'}</button>{#each siblingResources as resource (resourceKey(resource))}<button type="button" aria-pressed={selectedResource !== null && resourceKey(selectedResource) === resourceKey(resource)} class:kind-tab-active={selectedResource !== null && resourceKey(selectedResource) === resourceKey(resource)} title={kindInfo(resource) || resource.apiVersion} on:click={() => openDirectoryResource(resource)}>{kindLabel(resource)}</button>{/each}</nav>{/if}
            <div class:resource-workbench-inspecting={Boolean((editorObject || loadingEditor) && !configModalOpen)} class="resource-workbench-body resource-workbench-body-focused">
              <aside class:resource-objects-single-namespace={Boolean(selectedResource && (!severalNamespaces || !selectedResource.namespaced))} class:resource-object-table={resourceServerColumns.length > 0} style:--resource-row-grid={resourceGridTemplate} style:--resource-table-min={`${resourceTableMinWidth}px`} class="resource-object-browser" aria-label="Resource objects">
                {#if selectedResource}
                  <header class="resource-list-header">
                    <div class="resource-list-title"><h2>{kindLabel(selectedResource)}<span>{resourceObjects.length}</span><span class:live-status-loading={liveDataStatus === 'loading'} class:live-status-loaded={liveDataStatus === 'loaded'} class:live-status-stale={liveDataStatus === 'stale'} class:live-status-paused={liveDataStatus === 'paused'} class:live-status-unavailable={liveDataStatus === 'unavailable'} class:live-status-live={liveDataStatus === 'live'} class="live-list-status resource-live-status" title={liveDataStatusTooltip} aria-label={liveDataStatusTooltip} aria-live="polite"><i></i></span></h2><p title={selectedResource.apiVersion}>{kindInfo(selectedResource) || selectedResource.group || selectedResource.apiVersion}{selectedResource.namespaced ? '' : ' · cluster-wide'}</p></div>
                    <label class="resource-object-search"><Search size={13} /><input bind:value={resourceObjectSearch} placeholder={`Filter ${kindLabel(selectedResource)}`} aria-label={`Filter ${selectedResource.plural}`} spellcheck="false" />{#if resourceObjectSearch}<span>{visibleResourceObjects.length}/{resourceObjects.length}</span><button type="button" aria-label="Clear filter" on:click={() => (resourceObjectSearch = '')}>×</button>{/if}</label>
                  </header>
                  <div class="resource-object-columns" role="row" aria-label="Select shown resource objects">{#if selectedResourcePermissionSet.canDelete}<label class:resource-select-all-partial={resourceObjectsSelectionPartial} class="resource-select-all"><input type="checkbox" checked={allResourceObjectsSelected} disabled={deletingResource || loadingObjects || !visibleResourceObjects.length} aria-checked={resourceObjectsSelectionPartial ? 'mixed' : allResourceObjectsSelected ? 'true' : 'false'} aria-label={`Select all shown ${selectedResource.plural}`} on:change={toggleAllResourceObjects} /></label>{:else}<span class="resource-permission-spacer"></span>{/if}<div class="table-header-cells resource-header-cells">{#each resourceListColumns as column (column.key)}<span class="column-cell" data-column={column.key} data-min={trackMinimum(column.auto)}><span class="column-label" title={column.label}>{column.label}</span>{#if column.resizable}<!-- svelte-ignore a11y_no_noninteractive_tabindex --><i class="column-resizer" role="separator" tabindex="0" aria-orientation="vertical" aria-label={`Resize the ${column.label} column`} title="Drag to resize · double-click to reset" use:dragResize={{ value: columnWidths[resourceColumnScope]?.[column.key] || 0, min: 0, max: 1200, reset: 0, step: 16, onStart: freezeLeftColumns(resourceColumnScope), fromPointer: columnWidthFromDrag, onChange: (value) => setColumnWidth(resourceColumnScope, column.key, value), onCommit: commitColumnWidths(resourceColumnScope) }}></i>{/if}</span>{/each}</div></div>
                  {#if selectedResourceObjects.length && selectedResourcePermissionSet.canDelete}<div class="resource-bulk-toolbar" role="region" aria-label="Bulk resource actions"><span><strong>{selectedResourceObjects.length}</strong> selected</span><button class="destructive bulk-delete-button" type="button" disabled={deletingResource || loadingEditor || savingEditor || loadingYaml || savingYaml} on:click={() => requestBulkResourceDeletion(selectedResource!)}><Trash2 size={13} />Delete {selectedResourceObjects.length}</button><button class="resource-bulk-clear" type="button" disabled={deletingResource} on:click={clearResourceObjectSelection}>Clear</button></div>{/if}
                  {#if loadingObjects}<div class="drawer-state"><i></i>Listing {selectedResource.plural}…</div>{:else if resourceObjects.length === 0}<div class="resource-object-empty"><span>○</span><strong>No {selectedResource.plural} found</strong><p>Try another namespace or use Refresh in the top bar.</p></div>{:else if visibleResourceObjects.length === 0}<div class="resource-object-empty"><span>○</span><strong>No {selectedResource.plural} match “{resourceObjectSearch}”</strong><p>Search matches name, namespace, and status.</p></div>{:else}<div class="object-list">{#each renderedResourceObjects as object}<div class:resource-object-row-selected={isResourceObjectSelected(object, selectedResourceKeySet)} class:row-open={openRowKey === rowKey(object)} class="resource-object-row">{#if selectedResourcePermissionSet.canDelete}<label class="resource-object-select"><input type="checkbox" checked={isResourceObjectSelected(object, selectedResourceKeySet)} disabled={deletingResource} aria-label={`Select ${selectedResource.kind} ${object.name}`} on:change={() => toggleResourceObjectSelection(object)} /></label>{:else}<span class="resource-permission-spacer"></span>{/if}<button type="button" disabled={!selectedResourceCanOpen} aria-busy={selectedResource.kind === 'Pod' && isOpeningLogs('Pod', object)} class:object-selected={editorObject?.name === object.name && editorObject?.namespace === object.namespace} on:click={() => openObject(selectedResource!, object)}><div class="resource-object-primary"><strong>{object.name}</strong>{#if selectedResource?.kind === 'Secret' && esoShown && syncedFrom(esoShown, object.namespace || namespace, object.name)}<em class="eso-badge" title="Written by External Secrets">Synced</em>{/if}</div>{#each resourceServerColumns as column}{#if /^(status|phase)$/i.test(column.name) && object.cells?.[column.index]}<span class="resource-server-cell"><b class={`workload-status-label ${workloadStatusTone({ name: '', status: object.cells[column.index] })}`}>{object.cells[column.index]}</b></span>{:else}<span class="resource-server-cell" title={cellText(object.cells?.[column.index])}>{cellText(object.cells?.[column.index])}</span>{/if}{/each}<span class="resource-object-namespace">{object.namespace || 'cluster scoped'}</span><small class="resource-object-age">{object.createdAt ? resourceAge(object.createdAt) : '—'}</small></button></div>{/each}{#if visibleResourceObjects.length > resourceRenderLimit}<div class="list-reveal-sentinel" use:revealOnView={() => (resourceRenderLimit += LIST_RENDER_BATCH * 2)}>Showing {resourceRenderLimit.toLocaleString()} of {visibleResourceObjects.length.toLocaleString()} · scroll for more</div>{/if}</div>{/if}
                {:else}
                  <div class="resource-object-empty"><span>⌘</span><strong>Select a resource kind</strong></div>
                {/if}
              </aside>
              <div class="resource-pane-resizer" role="separator" aria-orientation="vertical" aria-label="Resize resource object list" on:pointerdown={startResourceObjectPaneResize}></div>
              {#if configModalOpen}<div class="config-modal-backdrop" role="presentation" on:click={requestCloseConfigEditor}></div>{/if}
              <aside class:resource-inspector-modal={configModalOpen} class:config-modal-max={configModalOpen && configModalMax} class="resource-inspector" aria-label="Resource details" role={configModalOpen ? 'dialog' : undefined} aria-modal={configModalOpen ? 'true' : undefined} style:width={configModalOpen && configModalSize && !configModalMax ? `${configModalSize.width}px` : undefined} style:height={configModalOpen && configModalSize && !configModalMax ? `${configModalSize.height}px` : undefined}>
                {#if configModalOpen}<!-- svelte-ignore a11y_no_static_element_interactions --><div class="config-modal-grip" title="Drag to resize" on:pointerdown={resizeConfigModal}></div>{/if}
                <div class="resource-inspector-surface">
                {#if configModalOpen && editorResource && editorObject}<header class="config-modal-heading"><div><p class="eyebrow">{editorResource.kind}</p><h2 title={editorObject.name}>{editorObject.name}</h2><small>{editorObject.namespace || 'cluster scoped'} · {activeCluster}{#if configEditorDirty} · <b>unsaved changes</b>{/if}</small></div><div class="config-modal-actions"><button type="button" class="config-modal-size" aria-label={configModalMax ? 'Restore size' : 'Maximize'} title={configModalMax ? 'Restore size' : 'Maximize'} on:click={() => (configModalMax = !configModalMax)}>{#if configModalMax}<Minimize2 size={14} />{:else}<Maximize2 size={14} />{/if}</button>{@render objectMoreMenu()}<button class="config-modal-close" type="button" aria-label={`Close ${editorObject.name}`} title="Close · Esc" disabled={savingEditor} on:click={requestCloseConfigEditor}>×</button></div></header>{/if}
                {#if editorResource && editorObject}
                  {#if editorResource.kind !== 'Secret' && editorResource.kind !== 'ConfigMap'}<div class="drawer-heading inspector-heading"><div><span class:custom={editorResource.custom}>⌁</span><div><h2>{editorObject.name}</h2><p>{editorResource.kind} · {editorObject.namespace || 'cluster scoped'}</p></div></div><div class="inspector-heading-actions">{@render objectMoreMenu()}<button aria-label="Back to resource objects" title="Close · Esc" on:click={closeDetails}>×</button></div></div>{/if}
                  {@render detailTabs()}
                  {#if editorSyncedFrom}{@const source = editorSyncedFrom}<div class="eso-synced-bar"><span>Synced from <b>{source.storeName || 'External Secrets'}</b>. Changes made here are overwritten at the next refresh.</span><button type="button" class="ref-link" on:click={() => { if (configEditorDirty) { configDiscardPrompt = true; return; } void openExternalSecretObject('ExternalSecret', source.name, source.namespace); }}>{source.name}<ArrowRight size={12} /></button></div>{/if}
                  {#if yamlDocked}{@render yamlPanel()}
                  {:else if loadingEditor}
                    <div class="drawer-state"><i></i>Loading live resource details…</div>
                  {:else}
                    {#if editorCertificate}
                      <section class:expired={editorCertificate.expired} class="certificate-card"><div><span>⌁</span><div><strong>{editorCertificate.expired ? 'Certificate expired' : 'TLS certificate'}</strong><p>Expires {editorCertificate.expiresAt}</p></div></div><b>{certificateRemainingLabel(editorCertificate)}</b></section>
                    {/if}
                    {#if editorResource.kind === 'Secret' || editorResource.kind === 'ConfigMap'}
                      <section class="configuration-values-editor">
                        <div class="configuration-values-toolbar"><small>{editorEntries.length} {editorEntries.length === 1 ? 'key' : 'keys'}{editorEntrySearch ? ` · ${filteredEditorEntries.length} shown` : ''}{editorResource.kind === 'Secret' ? (revealSecret ? ' · decoded' : ' · base64') : ''}</small><div>{#if editorEntries.length > 8}<label class="configuration-key-search"><Search size={12} /><input bind:value={editorEntrySearch} placeholder="Filter keys" aria-label="Filter configuration keys" spellcheck="false" />{#if editorEntrySearch}<button type="button" aria-label="Clear key filter" on:click={() => (editorEntrySearch = '')}>×</button>{/if}</label>{/if}{#if editorResource.kind === 'Secret'}<button class="reveal-button" on:click={() => (revealSecret = !revealSecret)}>{revealSecret ? 'Hide decoded' : 'Reveal decoded'}</button>{/if}{#if editorPermissionSet.canUpdate}<button class="configuration-add-key" type="button" on:click={addEditorEntry}>＋ Add key</button>{/if}<button class="configuration-toolbar-close" type="button" aria-label="Back to resource objects" on:click={requestCloseConfigEditor}>×</button></div></div>
                        {#if editorEntries.length === 0}
                          <div class="configuration-values-empty">No values yet.{#if editorPermissionSet.canUpdate}<button type="button" on:click={addEditorEntry}>Add the first key</button>{/if}</div>
                        {:else}
                          {@const selectedEntry = filteredEditorEntries.find((item) => item.index === expandedEditorEntryIndex) || filteredEditorEntries[0]}
                          <div class="config-split">
                            <nav class="config-keys" aria-label="Keys">
                              {#if editorEntries.length > 4}<label class="config-keys-search"><Search size={13} /><input bind:value={editorEntrySearch} placeholder="Filter keys" aria-label="Filter configuration keys" spellcheck="false" /></label>{/if}
                              {#each filteredEditorEntries as { entry, index } (index)}{@const format = editorEntryFormat(entry, revealSecret)}
                                <button type="button" class:config-key-active={selectedEntry?.index === index} on:click={() => (expandedEditorEntryIndex = index)}><span class={`configuration-preview-type configuration-preview-type-${format.tone}`}>{format.short}</span><span class="config-key-text"><strong>{entry.key || `Entry ${index + 1}`}</strong><small>{format.label} · {editorEntryDisplayValue(entry, revealSecret).split('\n').length} {editorEntryDisplayValue(entry, revealSecret).split('\n').length === 1 ? 'line' : 'lines'}</small></span></button>
                              {:else}<div class="configuration-filter-empty"><Search size={16} /><span>No keys match “{editorEntrySearch}”</span></div>{/each}
                            </nav>
                            {#if selectedEntry}
                              {@const entry = selectedEntry.entry}
                              {@const index = selectedEntry.index}
                              {@const locked = !editorPermissionSet.canUpdate || (editorResource.kind === 'Secret' && !revealSecret)}
                              <section class="config-value" aria-label={`Value of ${entry.key}`}>
                                <div class="config-value-head">
                                  {#if editorPermissionSet.canUpdate}<input class="config-key-input" value={entry.key} aria-label="Key name" spellcheck="false" on:input={(event) => updateEditorEntryKey(index, event.currentTarget.value)} />{:else}<strong class="config-key-input">{entry.key}</strong>{/if}
                                  <div class="config-value-actions">
                                    {#if editorResource.kind === 'Secret' && !revealSecret}<button type="button" class="secret-reveal-to-edit" on:click={() => (revealSecret = true)}>Reveal to edit</button>{/if}
                                    <button type="button" class="log-tool-button" on:click={() => copyText(editorEntryDisplayValue(entry, revealSecret), entry.key)}><Copy size={13} />Copy</button>
                                    {#if editorPermissionSet.canUpdate}<button type="button" class="config-remove-key" on:click={() => removeEditorEntry(index)}><Trash2 size={13} />Remove key</button>{/if}
                                  </div>
                                </div>
                                {#key `${index}|${revealSecret}`}
                                  <CodeEditor value={editorEntryDisplayValue(entry, revealSecret)} readonly={locked} label={`Value of ${entry.key}`} onChange={(next) => updateEditorEntryValue(index, next)} />
                                {/key}
                              </section>
                            {/if}
                          </div>
                        {/if}
                      </section>
                    {:else}
                      <div class="inspector-overview">
                        <section class="inspector-summary-grid"><div><span>Namespace</span><strong>{#if editorObject.namespace}{@render refLink('Namespace', editorObject.namespace, undefined, '')}{:else}Cluster-wide{/if}</strong></div><div><span>Created</span><strong>{editorObject.createdAt ? `${resourceAge(editorObject.createdAt)} ago` : '—'}</strong></div><div><span>API</span><strong>{editorResource.apiVersion}</strong></div></section>
                        {#if editorResource.group === ESO_GROUP && esoShown}<ExternalSecretDetail overview={esoShown} kind={editorResource.kind} name={editorObject.name} namespace={editorObject.namespace || ''} busy={esoBusy} canSync={editorPermissionSet.canPatch} onOpen={openExternalSecretObject} onSync={syncExternalSecret} onRestart={restartSecretUser} />{/if}
                        {#if editorResource.group !== ESO_GROUP}{@render relatedCard()}{/if}
                        {#if editorResource.group === 'gateway.networking.k8s.io' && editorResource.kind === 'Gateway'}
                          {@const gatewayStatus = gatewayConditions((editorManifest?.status as Record<string, unknown> | undefined)?.conditions)}
                          <section class="gw-card">
                            <div class="gw-card-heading"><div><strong>Gateway</strong><small>Class {manifestText(editorManifest, 'spec', 'gatewayClassName') || '—'}{gatewayAddresses(editorManifest).length ? ` · ${gatewayAddresses(editorManifest).join(', ')}` : ' · no address assigned'}</small></div><div class="gw-conditions">{#each gatewayStatus as condition}<b class="ov-status ov-status-{condition.ok ? 'ok' : 'bad'}" title={condition.message || condition.reason}>{condition.type}</b>{/each}</div></div>
                            <div class="gw-table gw-listeners"><div class="gw-row gw-row-head"><span>Listener</span><span>Protocol</span><span>Hostname</span><span title="Namespaces allowed to attach routes">From</span><span>Attached</span></div>{#each gatewayListeners(editorManifest) as listener}<div class="gw-row"><span><b class="ov-dot ov-dot-{listener.ok === null ? 'none' : listener.ok ? 'ok' : 'bad'}"></b>{listener.name}</span><span>{listener.protocol}:{listener.port}{listener.tls ? ` · ${listener.tls}` : ''}</span><span title={listener.hostname}>{listener.hostname}</span><span>{listener.allowedFrom}</span><span>{listener.attachedRoutes ?? '—'}</span></div>{:else}<p class="gw-empty">No listeners declared.</p>{/each}</div>
                          </section>
                          <section class="gw-card">
                            <div class="gw-card-heading"><div><strong>Attached routes</strong><small>Routes whose parentRefs select this Gateway</small></div><b class="gw-count">{routeContextLoading ? '…' : routeContextRoutes.length}</b></div>
                            {#if routeContextLoading}<p class="gw-empty">Finding routes…</p>{:else if routeContextError}<p class="gw-empty">Routes unavailable: {routeContextError}</p>{:else if routeContextRoutes.length}<div class="gw-route-list">{#each routeContextRoutes as route}<button type="button" on:click={() => openRouteSummary(route)}><small>{route.kind}</small><strong>{route.namespace}/{route.name}</strong><span>{route.hostnames.join(', ') || 'any host'}</span></button>{/each}</div>{:else}<p class="gw-empty">No routes are attached yet.</p>{/if}
                          </section>
                        {:else if editorResource.group === 'gateway.networking.k8s.io' && /Route$/.test(editorResource.kind)}
                          <section class="gw-card">
                            <div class="gw-card-heading"><div><strong>Hostnames</strong><small>Requests matched by host before rules apply</small></div></div>
                            <div class="inspector-chip-list">{#each routeHostnames(editorManifest) as hostname}<span>{hostname}</span>{:else}<span>Any hostname from the parent listener</span>{/each}</div>
                          </section>
                          <section class="gw-card">
                            <div class="gw-card-heading"><div><strong>Parents</strong><small>Gateways this route attaches to, with their verdict</small></div></div>
                            {#each routeParents(editorManifest) as parent}<div class="gw-parent"><span>{parent.label}{parent.section ? ` · ${parent.section}` : ''}</span><div class="gw-conditions">{#each parent.conditions as condition}<b class="ov-status ov-status-{condition.ok ? 'ok' : 'bad'}" title={condition.message || condition.reason}>{condition.type}{!condition.ok && condition.reason ? `: ${condition.reason}` : ''}</b>{:else}<b class="ov-status ov-status-none">No status yet</b>{/each}</div></div>{:else}<p class="gw-empty">No parentRefs declared.</p>{/each}
                          </section>
                          <section class="gw-card">
                            <div class="gw-card-heading"><div><strong>Rules</strong><small>Matches, filters, and the backends that receive traffic</small></div><b class="gw-count">{routeRules(editorManifest).length}</b></div>
                            {#each routeRules(editorManifest) as rule, index}<article class="gw-rule"><span class="gw-rule-index">{index + 1}</span><div><div class="gw-rule-matches">{#each rule.matches as match}<code>{match}</code>{/each}{#each rule.filters as filter}<em>{filter}</em>{/each}</div><div class="gw-rule-backends">{#each rule.backends as backend}<span>→ {backend.label}{#if backend.weight}<small>weight {backend.weight}</small>{/if}</span>{:else}<span class="argo-muted">No backends (filters only)</span>{/each}</div></div></article>{:else}<p class="gw-empty">No rules declared.</p>{/each}
                          </section>
                        {/if}
                        {#if editorResource.kind === 'Service' && !editorResource.group && gatewayRouteResources.length}
                          <section class="gw-card">
                            <div class="gw-card-heading"><div><strong>Routes</strong><small>Gateway API routes sending traffic here, by parent Gateway</small></div><b class="gw-count">{routeContextLoading ? '…' : routeContextRoutes.length}</b></div>
                            {#if routeContextLoading}<p class="gw-empty">Finding routes…</p>{:else if routeContextError}<p class="gw-empty">Routes unavailable: {routeContextError}</p>{:else if routeContextRoutes.length}{#each routesByParent(routeContextRoutes) as [parent, routes]}<div class="gw-route-group"><span>{parent}</span><div class="gw-route-list">{#each routes as route}<button type="button" on:click={() => openRouteSummary(route)}><small>{route.kind}</small><strong>{route.namespace}/{route.name}</strong><span>{route.hostnames.join(', ') || 'any host'}</span></button>{/each}</div></div>{/each}{:else}<p class="gw-empty">No Gateway API routes target this Service.</p>{/if}
                          </section>
                        {/if}
                        {#if editorResource.group === 'admissionregistration.k8s.io' && isAdmissionPolicyKind(editorResource.kind)}
                          {@const policy = admissionPolicyView(editorManifest)}
                          <section class="gw-card">
                            <div class="gw-card-heading"><div><strong>Properties</strong><small>{editorResource.kind.endsWith('Binding') ? 'Which policy applies, how, and with which parameters' : 'Failure handling, parameters, and scope'}</small></div></div>
                            <dl class="argo-properties">{#each policy.properties as fact}<div><dt>{fact.label}</dt><dd>{fact.value}</dd></div>{/each}</dl>
                            {#if policy.resourceRules.length}<div class="policy-rules">{#each policy.resourceRules as rule}<code>{rule}</code>{/each}</div>{/if}
                          </section>
                          {#if policy.warnings.length}<section class="gw-card policy-warnings"><div class="gw-card-heading"><div><strong>Type-checking warnings</strong><small>Reported by the API server for these expressions</small></div></div>{#each policy.warnings as warning}<p>{warning}</p>{/each}</section>{/if}
                          {@render celSection('Match conditions', 'All must be true for the policy to run', policy.matchConditions)}
                          {@render celSection('Variables', 'Reusable values available as variables.*', policy.variables)}
                          {@render celSection('Validations', 'Requests failing any rule are handled by the binding’s actions', policy.validations)}
                          {@render celSection('Mutations', 'Changes applied to matching requests', policy.mutations)}
                          {@render celSection('Audit annotations', 'Added to the audit event when the policy runs', policy.auditAnnotations)}
                        {/if}
                        {#if editorResource.category === 'Network' || editorResource.category === 'Gateway APIs'}
                          {#if editorResource.kind === 'Service'}
                            <section class="service-overview-card">
                              <div class="service-overview-heading"><div><span class="service-overview-icon">⇄</span><div><strong>Service routing</strong><small>Exposure, address, and traffic policy</small></div></div><b class="service-type-badge">{networkServiceType(editorManifest)}</b></div>
                              <div class="service-fact-grid"><div class="service-fact service-fact-type"><span>Service type</span><strong>{networkServiceType(editorManifest)}</strong><small>{networkServiceExposure(editorManifest)}</small></div><div class="service-fact"><span>Cluster IP</span><strong>{networkServiceClusterIp(editorManifest)}</strong><small>{networkPorts(editorManifest).length} declared {networkPorts(editorManifest).length === 1 ? 'port' : 'ports'}</small></div><div class="service-fact"><span>Traffic policy</span><strong>{networkServiceTrafficPolicy(editorManifest)}</strong><small>How traffic is routed</small></div></div>
                              {#if networkServiceExternalEndpoints(editorManifest).length}
                                <div class="service-external-card service-external-card-active"><span>↗</span><div><strong>External endpoint{networkServiceExternalEndpoints(editorManifest).length === 1 ? '' : 's'}</strong><small>Reachable outside the cluster</small><div class="service-endpoint-list">{#each networkServiceExternalEndpoints(editorManifest) as endpoint}<code>{endpoint}</code>{/each}</div></div></div>
                              {:else if networkServiceType(editorManifest) === 'LoadBalancer'}
                                <div class="service-external-card service-external-card-pending"><span>…</span><div><strong>External address pending</strong><small>The LoadBalancer has not received an IP or hostname yet.</small></div></div>
                              {:else}
                                <div class="service-external-card"><span>●</span><div><strong>No external endpoint</strong><small>This service is currently reachable only through cluster networking.</small></div></div>
                              {/if}
                            </section>
                            {@render portForwardCard()}
                          {/if}
                          {#if editorResource.category !== 'Gateway APIs' || !/^(Gateway|.*Route)$/.test(editorResource.kind)}
                          <section class="network-inspector-card"><div><strong>Hosts &amp; addresses</strong><small>Resolved from service status, endpoint subsets, and Gateway route hosts</small></div>{#if networkAddressFacts(editorManifest).length}<div class="network-fact-list">{#each networkAddressFacts(editorManifest) as fact}<div class={`network-fact network-fact-${fact.tone}`}><span>{fact.label}</span><strong>{fact.value}</strong></div>{/each}</div>{:else}<p>No host or address is declared on this resource.</p>{/if}</section>
                          <section class="network-inspector-card"><div><strong>Ports &amp; listeners</strong><small>Service ports, endpoint ports, route backends, and Gateway listeners</small></div>{#if networkPortFacts(editorManifest).length}<div class="network-fact-list">{#each networkPortFacts(editorManifest) as fact}<div class={`network-fact network-fact-${fact.tone}`}><span>{fact.label}</span><strong>{fact.value}</strong></div>{/each}</div>{:else}<p>No ports or listeners are declared on this resource.</p>{/if}</section>
                          {/if}
                        {/if}
                        {#if resourceLabels(editorManifest).length}<section class="resource-labels"><strong>Labels</strong><div class="inspector-chip-list">{#each resourceLabels(editorManifest) as [key, value]}<span><b>{key}</b>{value}</span>{/each}</div></section>{/if}
                        <details class="resource-properties"><summary>Resource properties</summary><pre>{genericResourcePreview(editorManifest)}</pre></details>
                      </div>
                    {/if}
                  {/if}
                  {#if configDiscardPrompt}<div class="config-discard-bar" role="alertdialog" aria-label="Unsaved changes"><span>Discard unsaved changes to {editorObject.name}?</span><button type="button" class="secondary" on:click={() => (configDiscardPrompt = false)}>Keep editing</button><button type="button" class="destructive" on:click={discardConfigEditor}>Discard</button></div>{/if}
                  {#if !yamlDocked}<div class="drawer-footer drawer-footer-compact"><div class="editor-footer-actions">{#if editorPermissionSet.resolved && !editorPermissionSet.canUpdate && !editorPermissionSet.canDelete}<span class="permission-readonly-badge">Read only</span>{/if}{#if configModalOpen}<button class="secondary" type="button" disabled={savingEditor} on:click={requestCloseConfigEditor}>Cancel</button>{/if}{#if (editorResource.kind === 'Secret' || editorResource.kind === 'ConfigMap') && editorPermissionSet.canUpdate}<button class="primary" disabled={loadingEditor || savingEditor} on:click={saveEditor}>{savingEditor ? 'Saving…' : 'Save'}</button>{/if}</div></div>{/if}
                {:else}
                  <div class="inspector-empty"><span>{selectedResource?.crd ? '◇' : '⌁'}</span><h3>{selectedResource ? `Choose a ${selectedResource.kind}` : 'Ready when you are'}</h3><p>{selectedResource ? 'Select an object from the list to view its live properties, edit supported data, or open YAML.' : 'Pick an API type to load its objects. Kuberniva does not fan out requests in the background.'}</p></div>
                {/if}
              </div>
            </aside>
            </div>
            {/if}
          {/if}
        </section>
      {:else if activeView === 'Workloads'}
        {#if !activeClusterId}
          <section class="empty-view"><div class="explore-orbit"><i></i><i></i><b>▦</b></div><h2>Select a cluster first</h2><p>Workload inventory is loaded only for the cluster and namespace you choose.</p></section>
        {:else}
          <section class="workloads-page font-sans">
            {#if workloadResources.length > 1}
              {#if sidebarHidden}<nav class="kind-tabs" aria-label="Workload types">{#each workloadResources as resource}<button type="button" aria-pressed={workloadResource !== null && resourceKey(workloadResource) === resourceKey(resource)} class:kind-tab-active={workloadResource !== null && resourceKey(workloadResource) === resourceKey(resource)} title={kindLabel(resource)} on:click={() => selectWorkloadResource(resource)}>{kindTabLabel(resource)}</button>{/each}</nav>{/if}
            {/if}
            <div class:workload-detail-open={(editorResource?.category === 'Workloads' && editorObject !== null) || (workloadDetailMode === 'logs' && logTarget !== null)} class:workload-logs-open={workloadDetailMode === 'logs' && logTarget !== null} style:--workload-list-percent={`${workloadListPercent}%`} class="workload-grid grid min-h-[560px]">
              <div class="workload-list-panel overflow-hidden rounded-2xl border border-white/10 bg-[#151924]/90 shadow-2xl shadow-black/10"><header class="resource-list-header">
                    <div class="resource-list-title"><h2>{workloadResource ? kindLabel(workloadResource) : 'Workloads'}<span>{workloadObjects.length}</span><span class:live-status-loading={liveDataStatus === 'loading'} class:live-status-loaded={liveDataStatus === 'loaded'} class:live-status-stale={liveDataStatus === 'stale'} class:live-status-paused={liveDataStatus === 'paused'} class:live-status-unavailable={liveDataStatus === 'unavailable'} class:live-status-live={liveDataStatus === 'live'} class="live-list-status resource-live-status" title={liveDataStatusTooltip} aria-label={liveDataStatusTooltip} aria-live="polite"><i></i></span></h2><p>{workloadResource ? kindInfo(workloadResource) || workloadResource.apiVersion : 'Pick a type on the left'}</p></div>
                    <label class="resource-object-search"><Search size={13} /><input bind:value={workloadSearch} placeholder={`Filter ${workloadResource ? kindLabel(workloadResource) : 'workloads'}`} aria-label={`Filter ${workloadResource?.plural || 'workloads'}`} spellcheck="false" />{#if workloadSearch}<span>{visibleWorkloadObjects.length}/{workloadObjects.length}</span><button type="button" aria-label="Clear filter" on:click={() => (workloadSearch = '')}>×</button>{/if}</label>
                  </header>
                {#if loadingWorkloads}
                  <div class="grid min-h-96 place-items-center text-sm text-slate-400"><div class="flex items-center gap-3"><RefreshCw size={18} class="animate-spin text-cyan-300" />Loading {workloadResource?.plural || 'workloads'}…</div></div>
                {:else if visibleWorkloadObjects.length === 0}
                  <div class="grid min-h-96 place-items-center px-6 text-center"><div><div class="mx-auto grid h-12 w-12 place-items-center rounded-2xl bg-indigo-500/15 text-cyan-300"><Boxes size={22} /></div><h4 class="mb-0 mt-4 text-base font-semibold text-slate-100">{workloadObjects.length ? 'No matching workloads' : `No ${workloadResource?.plural || 'workloads'} found`}</h4><p class="mb-0 mt-2 text-sm text-slate-400">{workloadObjects.length ? 'Try a different name or namespace filter.' : `Nothing was returned for ${namespace}.`}</p></div></div>
                {:else}
                  <div style:--workload-table-min={`${workloadTableMinWidth}px`} style:--kv-workload-grid={workloadGridColumns} class="workload-object-list" aria-label={`${workloadResource?.kind || 'Workload'} list`}>
                    <div class:workload-pod-row={workloadResource?.kind === 'Pod'} class="workload-object-list-header workload-selection-header" aria-label="Workload columns">{#if workloadPermissionSet.canDelete}<label class:resource-select-all-partial={workloadObjectsSelectionPartial} class="resource-select-all"><input type="checkbox" checked={allWorkloadObjectsSelected} disabled={deletingResource || loadingWorkloads || !visibleWorkloadObjects.length} aria-checked={workloadObjectsSelectionPartial ? 'mixed' : allWorkloadObjectsSelected ? 'true' : 'false'} aria-label={`Select all shown ${workloadResource?.plural || 'workloads'}`} on:change={toggleAllWorkloadObjects} /></label>{:else}<span class="resource-permission-spacer"></span>{/if}<div class="table-header-cells workload-header-cells">{#each workloadColumns as column (column.key)}<span class="column-cell" data-column={column.key}><span class="column-label" title={column.label}>{column.label}</span><!-- svelte-ignore a11y_no_noninteractive_tabindex --><i class="column-resizer" role="separator" tabindex="0" aria-orientation="vertical" aria-label={`Resize the ${column.label} column`} title="Drag to resize · double-click to reset" use:dragResize={{ value: columnWidths[workloadColumnScope]?.[column.key] || 0, min: 0, max: 1200, reset: 0, step: 16, onStart: freezeLeftColumns(workloadColumnScope), fromPointer: columnWidthFromDrag, onChange: (value) => setColumnWidth(workloadColumnScope, column.key, value), onCommit: commitColumnWidths(workloadColumnScope) }}></i></span>{/each}<span></span></div></div>
                    {#if selectedWorkloadObjects.length && workloadPermissionSet.canDelete}<div class="resource-bulk-toolbar workload-bulk-toolbar" role="region" aria-label="Bulk workload actions"><span><strong>{selectedWorkloadObjects.length}</strong> selected</span><button class="destructive bulk-delete-button" type="button" disabled={deletingResource || loadingEditor || savingEditor || loadingYaml || savingYaml} on:click={() => workloadResource && requestBulkResourceDeletion(workloadResource, selectedWorkloadObjects)}><Trash2 size={13} />Delete {selectedWorkloadObjects.length}</button><button class="resource-bulk-clear" type="button" disabled={deletingResource} on:click={clearWorkloadObjectSelection}>Clear</button></div>{/if}
                    {#each renderedWorkloadObjects as workload}
                      <div class:workload-pod-row={workloadResource?.kind === 'Pod'} class:resource-object-row-selected={isWorkloadObjectSelected(workload, selectedWorkloadKeySet)} class:row-open={openRowKey === rowKey(workload)} class="resource-object-row workload-selection-row">
                        {#if workloadPermissionSet.canDelete}<label class="resource-object-select"><input type="checkbox" checked={isWorkloadObjectSelected(workload, selectedWorkloadKeySet)} disabled={deletingResource} aria-label={`Select ${workloadResource?.kind || 'workload'} ${workload.name}`} on:change={() => toggleWorkloadObjectSelection(workload)} /></label>{:else}<span class="resource-permission-spacer"></span>{/if}
                        <button
                          class:workload-pod-row={workloadResource?.kind === 'Pod'}
                          class:workload-object-selected={Boolean(
                            isWorkloadObjectSelected(workload, selectedWorkloadKeySet)
                            || (editorResource
                              && editorObject
                              && workloadResource
                              && resourceKey(editorResource) === resourceKey(workloadResource)
                              && editorObject.name === workload.name
                              && editorObject.namespace === workload.namespace)
                          )}
                          class="workload-object-row group"
                          disabled={!workloadPermissionSet.canGet}
                          on:click={() => workloadResource && openObject(workloadResource, workload)}
                        >
                          {#each workloadColumns as column}
                            {#if column.key === 'name'}<div class="workload-object-name"><strong title={workload.name}>{workload.name}</strong></div>
                            {:else if column.key === 'namespace'}<div class="workload-row-fact workload-row-muted"><b title={workload.namespace || 'Cluster scoped'}>{workload.namespace || '—'}</b></div>
                            {:else if column.key === 'node'}<div class="workload-row-fact workload-row-muted workload-row-node"><b title={workload.nodeName || 'Not scheduled'}><bdi>{workload.nodeName || '—'}</bdi></b></div>
                            {:else if column.key === 'status'}<div class="workload-row-fact"><b class={`workload-status-label ${workloadStatusTone(workload)}`} title={workloadStatusLabel(workload)}>{workloadStatusLabel(workload)}</b></div>
                            {:else if column.key === 'ready'}<div class="workload-row-fact"><b>{podContainerSummary(workload)}</b></div>
                            {:else if column.key === 'restarts'}<div class="workload-row-fact"><b class:workload-restarts-warn={(workload.restarts || 0) > 0}>{workload.restarts ?? 0}</b></div>
                            {:else if column.key === 'cpu'}<div class="workload-row-fact"><b title={cpuMetricLabel(workload.cpuUsage)}>{cpuMetricLabel(workload.cpuUsage)}</b></div>
                            {:else if column.key === 'memory'}<div class="workload-row-fact"><b title={workload.memoryUsage || 'Metrics unavailable'}>{podMetricLabel(workload.memoryUsage)}</b></div>
                            {:else if column.key.startsWith('cell:')}<div class="workload-row-fact"><b title={workload.cells?.[Number(column.key.slice(5))] || ''}>{workload.cells?.[Number(column.key.slice(5))] || '—'}</b></div>
                            {:else}<div class="workload-row-fact workload-row-age"><b>{resourceAge(workload.createdAt)}</b></div>{/if}
                          {/each}
                          <ChevronRight size={17} class="workload-row-arrow" />
                        </button>
                      </div>
                    {/each}
                    {#if visibleWorkloadObjects.length > workloadRenderLimit}<div class="list-reveal-sentinel" use:revealOnView={() => (workloadRenderLimit += LIST_RENDER_BATCH * 2)}>Showing {workloadRenderLimit.toLocaleString()} of {visibleWorkloadObjects.length.toLocaleString()} · scroll for more</div>{/if}
                  </div>
                {/if}
              </div>
              <!-- svelte-ignore a11y_no_noninteractive_tabindex a11y_no_noninteractive_element_interactions -->
              {#if workloadDetailOpen}<div class="workload-pane-resizer" role="separator" tabindex="0" aria-label="Resize workload list and details" aria-orientation="vertical" aria-valuemin="25" aria-valuemax="70" aria-valuenow={Math.round(workloadListPercent)} aria-valuetext={`${Math.round(workloadListPercent)}% workload list`} on:pointerdown={startWorkloadPaneResize} on:keydown={resizeWorkloadPaneWithKeyboard} on:dblclick={() => setWorkloadPanePercent(38)}></div>{/if}
              {#if workloadDetailMode === 'logs' && logTarget}
                <aside class="workload-inspector workload-log-inspector" aria-label={`${logTarget.pod} logs`}>
                  <div class="workload-inspector-heading workload-log-heading"><div><h3 title={logAllPods ? editorObject?.name : logTarget.pod}>{logAllPods && editorObject ? editorObject.name : logTarget.pod}</h3><p>{logScopeLabel || 'Pod'} · {logTarget.namespace}<span class="log-stream-state log-stream-{logStreamStatus}">{openingLogsTarget ? 'Opening the stream…' : loadingLogs ? 'Loading…' : logStatusLabel}</span></p></div><div class="workload-inspector-actions"><button aria-label="Close logs" title="Close · Esc" on:click={closeDetails}>×</button></div></div>
                  {@render detailTabs()}
                  {#if logAllPods}<WorkloadLogs call={clusterCall} base={clusterBase} pods={logWorkloadPods.map((pod) => ({ name: pod.name, namespace: objectNamespace(pod) || logTarget?.namespace || '' }))} onOnePod={showOnePodLogs} onCopy={(text) => void copyText(text, 'logs')} />{:else}
                  <div class="workload-log-body">
                    <section class="workload-log-toolbar"><div class="log-search" role="search"><Search size={13} /><input bind:value={logSearch} placeholder="Search logs" aria-label="Search log output" spellcheck="false" on:keydown={handleLogSearchKey} />{#if logSearch}<span class:log-search-none={!logSearchHits.total}>{logSearchHits.total ? `${logMatchIndex + 1}/${logSearchHits.total}` : '0/0'}</span><button type="button" aria-label="Previous match" title="Previous match · ⇧↩" disabled={!logSearchHits.total} on:click={() => stepLogMatch(-1)}>↑</button><button type="button" aria-label="Next match" title="Next match · ↩" disabled={!logSearchHits.total} on:click={() => stepLogMatch(1)}>↓</button><button type="button" aria-label="Clear log search" on:click={() => (logSearch = '')}>×</button>{/if}</div><div class="workload-log-toolbar-actions">{#if logPods.length > 1}<select class="log-pod-select" aria-label="Pod" title="Switch Pod" value={logTargetKey(logTarget)} on:change={(event) => event.currentTarget.value === '*' ? showAllPodLogs() : selectLogPodByKey(event.currentTarget.value)}>{#if logWorkloadPods.length > 1}<option value="*">All {logWorkloadPods.length} Pods</option>{/if}{#each logPods as pod}<option value={logPodKey(pod)}>{pod.name}</option>{/each}</select>{/if}{#if logContainers.length > 1}<label>Container <select bind:value={selectedLogContainer} on:change={() => loadLogs(true)}>{#each logContainers as container}<option value={container}>{container}</option>{/each}</select></label>{/if}<button class:log-tool-button-active={logPrevious} class="log-tool-button" disabled={loadingLogs || !logTarget} aria-pressed={logPrevious} title="Logs from before the last restart" on:click={togglePreviousLogs}><span>Previous run</span></button><button class="log-tool-button" disabled={loadingLogs || !logTarget} aria-label="Refresh logs now" title="Refresh logs now" on:click={() => loadLogs(true)}><RefreshCw size={13} class={loadingLogs ? 'animate-spin' : ''} /><span>{loadingLogs ? 'Refreshing' : 'Refresh'}</span></button><button class:log-tool-button-active={logPrettyJson} class="log-tool-button" aria-pressed={logPrettyJson} title="Expand JSON log lines" on:click={() => (logPrettyJson = !logPrettyJson)}><span class="log-tool-glyph">{"{ }"}</span><span>JSON</span></button><button class:log-tool-button-copied={logsCopied} class="log-tool-button" disabled={!logLines.length} aria-label="Copy all logs" title="Copy all logs" on:click={copyLogs}>{#if logsCopied}<Check size={13} />{:else}<Copy size={13} />{/if}<span>{logsCopied ? 'Copied' : 'Copy'}</span></button><button class="log-tool-button" disabled={!logLines.length || downloadingLogs} aria-label="Download current logs" title="Download current logs" on:click={downloadLogs}><Download size={13} /><span>{downloadingLogs ? 'Saving' : 'Download'}</span></button></div></section>
                    {#if loadingLogs && logLines.length === 0}<div class="workload-log-opening"><RefreshCw size={18} class="animate-spin" /><div><strong>Opening logs…</strong><small>Connecting to {logTarget.pod}{selectedLogContainer ? ` · ${selectedLogContainer}` : ''}</small></div></div>{:else}<pre bind:this={logViewport} class="workload-log-output" aria-label={`${logTarget.pod} logs`}>{#if logLines.length}{#if logEntries.length}{#each visibleLogEntries as entry, entryIndex}<span class="log-line log-level-{entry.level}" class:log-line-multi={entry.lines > 1}><span class="log-time" title={entry.stamp}>{entry.time}</span><span class="log-text">{#if logSearchHits.pieces[entryIndex]}{#each logSearchHits.pieces[entryIndex] ?? [] as piece}{#if piece.match !== undefined}<mark data-match={piece.match} class:log-mark-current={piece.match === logMatchIndex}>{piece.text}</mark>{:else}{piece.text}{/if}{/each}{:else}{logDisplayTexts[entryIndex]}{/if}</span></span>{/each}{:else}No log lines match “{logSearch}”.{/if}{:else}No log lines returned yet.{/if}</pre>{/if}
                  </div>{/if}
                </aside>
              {:else if editorResource && editorObject && editorResource.category === 'Workloads'}
                <aside class="workload-inspector" aria-label="Workload details">
                  <div class="workload-inspector-heading workload-details-heading"><div><h3 title={editorObject.name}>{editorObject.name}</h3><p>{editorResource.kind} · {editorObject.namespace || 'cluster scoped'} <b class={`workload-status-label workload-details-status ${workloadStatusTone(editorObject)}`}>{workloadStatusLabel(editorObject)}</b>{#if editorPermissionSet.resolved && !editorPermissionSet.canUpdate && !editorPermissionSet.canDelete}<span class="permission-readonly-badge">Read only</span>{/if}</p></div><div class="workload-inspector-actions">{@render objectMoreMenu()}<button aria-label="Close workload details" title="Close · Esc" on:click={closeDetails}>×</button></div></div>
                  {@render detailTabs()}
                  {#if yamlDocked}{@render yamlPanel()}
                  {:else if loadingEditor}
                    <div class="drawer-state"><i></i>Loading live workload details…</div>
                  {:else if workloadDetailMode === 'files'}
                    <PodFiles call={clusterCall} base={clusterBase} namespace={objectNamespace(editorObject) || ''} pods={editorResource.kind === 'Pod' ? [editorObject.name] : detailPods.map((pod) => pod.name)} containers={podTemplateContainers(editorManifest)} {notify} />
                  {:else if workloadDetailMode === 'terminal'}
                    <section class="workload-terminal">
                      {#if loadingTerminalPods}<div class="drawer-state"><i></i>Finding live Pods…</div>{:else if terminalPods.length === 0}<div class="workload-terminal-empty"><strong>No live Pod is available</strong><p>Wait for a replica to become ready, then try again.</p></div>{:else}
                        <div class="terminal-pod-strip"><span>Pod</span><div>{#each terminalPods as pod}<button class:terminal-pod-selected={terminalTarget?.pod === pod.name && terminalTarget?.namespace === (pod.namespace || namespace)} on:click={() => selectTerminalPod(pod)}>{pod.name}</button>{/each}</div></div>
                        {#if loadingTerminalRuntime}<div class="drawer-state"><i></i>Inspecting containers…</div>{:else if terminalTarget}
                          <div class="terminal-target"><div><span>Connected target</span><strong>{terminalTarget.namespace}/{terminalTarget.pod}</strong></div>{#if terminalContainers.length > 1}<label>Container<select bind:value={selectedTerminalContainer} on:change={() => void inspectTerminalShell()}>{#each terminalContainers as container}<option value={container}>{container}</option>{/each}</select></label>{:else}<small>{selectedTerminalContainer || 'Container unavailable'}</small>{/if}</div>
                          {#if terminalPorts.length}<div class="terminal-port-hints"><span>Declared ports</span><div>{#each terminalPorts as port}<small>{port.container} · {port.port}/{port.protocol}</small>{/each}</div></div>{/if}
                          <div class="terminal-access" role="group" aria-label="How to run commands">
                            <button type="button" aria-pressed={terminalAccess === 'shell'} disabled={!terminalShell} title={terminalShell ? `Runs through ${terminalShell}` : 'No shell found in this container'} on:click={() => (terminalAccess = 'shell')}><span>Shell</span><small>{inspectingShell ? 'Detecting…' : terminalShell || 'none found'}</small></button>
                            <button type="button" aria-pressed={terminalAccess === 'direct'} title="Runs the program directly, without a shell: no pipes, globs, or variables" on:click={() => (terminalAccess = 'direct')}><span>No shell</span><small>exec a binary</small></button>
                            <button type="button" aria-pressed={terminalAccess === 'debug'} title="Ephemeral container that shares this container's processes" on:click={() => (terminalAccess = 'debug')}><span>Debug container</span><small>{activeDebugContainer ? activeDebugContainer.image : 'ephemeral'}</small></button>
                          </div>
                          {#if terminalShellChecked && !terminalShell && terminalAccess !== 'debug'}<p class="terminal-access-note">No shell was found in <b>{selectedTerminalContainer || 'this container'}</b>, which is common for distroless images. Run its binaries directly, or add a debug container.</p>{/if}
                          {#if terminalAccess === 'debug' && !activeDebugContainer}
                            <form class="terminal-debug-setup" on:submit|preventDefault={startDebugContainer}>
                              <label>Debug image<input bind:value={debugImage} placeholder="registry.internal/busybox:1.36" spellcheck="false" disabled={startingDebugContainer} /></label>
                              <button class="primary" disabled={startingDebugContainer || !debugImage.trim()}>{startingDebugContainer ? 'Starting…' : 'Add debug container'}</button>
                              <small>Adds an ephemeral container to {terminalTarget.pod} that shares {selectedTerminalContainer || 'the target'}'s processes. It stays until the Pod restarts. In air-gapped clusters, use an image from your internal registry; it needs <code>sh</code>. Requires patch on pods/ephemeralcontainers.</small>
                            </form>
                          {:else}
                            <form class="terminal-command" on:submit|preventDefault={runTerminalCommand}><label>{terminalAccess === 'direct' ? 'Program and arguments' : terminalAccess === 'debug' ? `Command in ${activeDebugContainer?.name}` : 'Command'}<input bind:value={terminalCommand} placeholder={terminalAccess === 'direct' ? 'e.g. /app/server --version' : 'e.g. printenv | sort'} spellcheck="false" /></label><button class="primary" disabled={runningTerminalCommand || inspectingShell}>{runningTerminalCommand ? 'Running…' : 'Run'}</button></form>
                          {/if}
                          <pre class="terminal-output">{terminalOutput || (inspectingShell ? 'Checking which shell this container provides…' : terminalAccess === 'direct' ? 'Runs the program directly with Kubernetes exec. Shell features like pipes and $VARIABLES are not available.' : `Run a command to inspect this container. Commands use ${terminalAccess === 'debug' ? debugShell || '/bin/sh' : terminalShell || '/bin/sh'} and require pods/exec permission.`)}</pre>
                        {/if}
                      {/if}
                    </section>
                  {:else}
                    <div class="workload-inspector-body">
                      <section class="detail-facts" aria-label="Key facts">
                        <div class="detail-fact detail-fact-status"><span>Status</span><strong><b class={`workload-status-label ${workloadStatusTone(editorObject)}`}>{workloadStatusLabel(editorObject)}</b></strong></div>
                        {#if editorResource.kind === 'Pod'}
                          <div class="detail-fact"><span>Ready</span><strong>{podContainerSummary(editorObject)}</strong>{#if editorObject.totalContainers}<i class="detail-meter"><b style:width={`${Math.round(((editorObject.readyContainers || 0) / editorObject.totalContainers) * 100)}%`}></b></i>{/if}</div>
                          <div class:detail-fact-warn={(editorObject.restarts || 0) > 0} class="detail-fact"><span>Restarts</span><strong>{editorObject.restarts ?? 0}</strong></div>
                          <div class="detail-fact"><span>CPU</span><strong>{editorObject.cpuUsage ? cpuMetricLabel(editorObject.cpuUsage) : '—'}</strong></div>
                          <div class="detail-fact"><span>Memory</span><strong>{editorObject.memoryUsage ? podMetricLabel(editorObject.memoryUsage) : '—'}</strong></div>
                        {:else}
                          <div class="detail-fact"><span>Replicas</span><strong>{workloadReplicaSummary(editorManifest)}</strong></div>
                        {/if}
                        <div class="detail-fact"><span>Age</span><strong>{resourceAge(editorObject.createdAt)}</strong></div>
                      </section>
                      <dl class="detail-placement">
                        <div><dt>Namespace</dt><dd>{#if editorObject.namespace}{@render refLink('Namespace', editorObject.namespace, undefined, '')}{:else}cluster scoped{/if}</dd></div>
                      </dl>
                      {#if editorResource.kind === 'Pod'}<section class="pod-diagnostics-card"><div class="pod-diagnostics-heading"><strong>Diagnostics</strong><span>{selectedPodEvents.filter((event) => event.eventType === 'Warning').length} warnings</span></div>{#if podContainerDiagnostics(editorManifest).length}<div class="pod-container-diagnostics">{#each podContainerDiagnostics(editorManifest) as container}<article class:pod-diagnostic-warning={!container.ready || container.state !== 'Running'}><span class="pod-diagnostic-dot"></span><div><strong>{container.name}</strong><small>{container.state}{container.reason ? ` · ${container.reason}` : ''}{container.restarts ? ` · ${container.restarts} restarts` : ''}</small>{#if container.message}<p>{container.message}</p>{/if}</div></article>{/each}</div>{/if}{#if podConditionDiagnostics(editorManifest).length}<div class="pod-condition-strip">{#each podConditionDiagnostics(editorManifest) as condition}<span class:pod-condition-false={condition.status !== 'True'} title={condition.message || condition.reason}><b>{condition.type}</b>{condition.status}</span>{/each}</div>{/if}<div class="pod-event-list">{#each selectedPodEvents as event}<article class:pod-event-warning={event.eventType === 'Warning'}><span>{event.eventType === 'Warning' ? '!' : '✓'}</span><div><strong>{event.reason || event.action || event.eventType}</strong><p>{event.message || 'No event message returned.'}</p></div><time>{resourceAge(event.lastObserved)}</time></article>{:else}{#if loadingEvents}<div class="pod-events-loading"><i></i></div>{:else}<small class="pod-events-empty">No recent Pod events.</small>{/if}{/each}</div></section>{/if}
                      {#if POD_OWNER_KINDS.has(editorResource.kind)}<section class="workload-detail-card detail-pods"><div class="workload-detail-card-heading"><strong>Pods</strong>{#if detailPodsState === 'ready'}<b>{detailPods.length}</b>{/if}</div>{#if detailPodsState === 'loading'}<p>Finding Pods…</p>{:else if detailPodsState === 'error'}<p>Pods could not be loaded.</p>{:else if !detailPods.length}<p>No Pods are running.</p>{:else}<div class="detail-pod-list">{#each detailPods.slice(0, 50) as pod (pod.name)}<button type="button" title={`Open Pod ${pod.name}`} on:click={() => openReference({ kind: 'Pod', group: '', name: pod.name, namespace: pod.namespace || editorObject?.namespace })}><strong>{pod.name}</strong><b class={`workload-status-label ${workloadStatusTone(pod)}`}>{workloadStatusLabel(pod)}</b><span>{podContainerSummary(pod)}</span><span>{resourceAge(pod.createdAt)}</span><ChevronRight size={14} /></button>{/each}{#if detailPods.length > 50}<p>{detailPods.length - 50} more in the Pods list</p>{/if}</div>{/if}</section>{/if}
                      {#if editorResource.kind === 'Pod' || (POD_OWNER_KINDS.has(editorResource.kind) && detailPods.length)}{#key `${activeClusterId}|${editorResource.kind}|${rowKey(editorObject)}`}<MetricsHistory call={clusterCall} base={clusterBase} namespace={objectNamespace(editorObject) || ''} pods={editorResource.kind === 'Pod' ? [editorObject.name] : detailPods.map((pod) => pod.name)} />{/key}{/if}
                      {@render relatedCard()}
                      {#if editorResource.kind === 'Pod'}{@render portForwardCard()}{/if}
                      <section class="workload-detail-card"><div class="workload-detail-card-heading"><div><strong>Containers</strong></div><b>{workloadImages(editorManifest).length}</b></div>{#if workloadImages(editorManifest).length}<div class="workload-image-list">{#each workloadImages(editorManifest) as container}<div><span>{container.init ? 'Init' : 'App'}</span><strong>{container.name}</strong><small title={container.image}>{container.image}</small></div>{/each}</div>{:else}<p>No container image is declared on this resource.</p>{/if}</section>
                      {#if workloadAttachments(editorManifest).configMaps.length || workloadAttachments(editorManifest).secrets.length || workloadVolumes(editorManifest).length}
                        <section class="workload-detail-card workload-config-card"><div class="workload-detail-card-heading"><div><strong>Configuration</strong><small>ConfigMaps, Secrets, and volumes this workload uses</small></div></div>
                          {#if workloadAttachments(editorManifest).configMaps.length}<div class="workload-config-group"><span>ConfigMaps</span><div class="workload-reference-list">{#each workloadAttachments(editorManifest).configMaps as configMap}{@render refLink('ConfigMap', configMap, editorObject.namespace, '')}{/each}</div></div>{/if}
                          {#if workloadAttachments(editorManifest).secrets.length}<div class="workload-config-group"><span>Secrets</span><div class="workload-reference-list secret-reference-list">{#each workloadAttachments(editorManifest).secrets as secret}{@render refLink('Secret', secret, editorObject.namespace, '')}{/each}</div></div>{/if}
                          {#if workloadVolumes(editorManifest).length}<div class="workload-config-group"><span>Volumes</span><div class="workload-volume-list">{#each workloadVolumes(editorManifest) as volume}<article><div><strong>{volume.name}</strong><small>{volume.type} · {#if ['ConfigMap', 'Secret', 'PersistentVolumeClaim'].includes(volume.type)}{@render refLink(volume.type, volume.source, editorObject.namespace, '')}{:else}{volume.source}{/if}</small></div><div>{#if volume.mounts.length}{#each volume.mounts as mount}<code>{mount}</code>{/each}{:else}<em>Declared but not mounted</em>{/if}</div></article>{/each}</div></div>{/if}
                        </section>
                      {/if}
                      {#if resourceLabels(editorManifest).length}<section class="resource-labels workload-labels"><strong>Labels</strong><div class="inspector-chip-list">{#each resourceLabels(editorManifest) as [key, value]}<span><b>{key}</b>{value}</span>{/each}</div></section>{/if}
                    </div>
                  {/if}
                </aside>
              {/if}
            </div>
          </section>
        {/if}
      {:else if activeView === 'Explore'}
        <section class="empty-view"><div class="explore-orbit"><i></i><i></i><b>⌕</b></div><h2>Explore without memorizing paths</h2><p>Ask for a resource, filter it, and move between related objects in one place.</p><button class="primary" on:click={openCommandSearch}>Search resources</button></section>
      {:else}
        {#if logTarget}
          <section class="logs-workspace panel" style:--log-sidebar-width={`${Math.round(logSidebarWidth)}px`}>
            <aside class="log-pod-sidebar" aria-label="Pods with logs">
              <div class="log-pod-sidebar-heading"><div><p class="eyebrow">{logScopeLabel || 'Pod'} stream</p><h2>Pods</h2><p>{logPods.length} available in this view</p></div><div class="log-pod-heading-actions"><span>{logPods.length}</span></div></div>
              <div class="log-pod-list">{#each logPods as pod}<button class:log-pod-selected={logTarget.pod === pod.name && logTarget.namespace === (pod.namespace || namespace)} on:click={() => selectLogPod(pod)}><span class="log-pod-dot"></span><div><strong>{pod.name}</strong><small>{pod.namespace || namespace}</small></div><span class="log-pod-arrow">→</span></button>{/each}</div>
              {#if logPorts.length}<section class="log-port-section"><div><span>Container ports</span><small>{logPorts.length}</small></div>{#each logPorts as port}<span class="log-port-chip" title={`${port.container}${port.name ? ` · ${port.name}` : ''} · ${port.protocol}`}><b>{port.port}/{port.protocol}</b><small>{port.container}{port.name ? ` · ${port.name}` : ''}</small></span>{/each}</section>{/if}
              <div class="log-pod-sidebar-footer">Switch Pods without leaving the log stream.</div>
            </aside>
            <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
            <div class="pane-splitter" role="separator" tabindex="0" aria-orientation="vertical" aria-label="Resize the Pod list" aria-valuenow={Math.round(logSidebarWidth)} aria-valuemin={180} aria-valuemax={520} use:dragResize={{ value: logSidebarWidth, min: 180, max: 520, reset: 258, step: 16, fromPointer: widthFromDrag, onChange: (value) => (logSidebarWidth = value), onCommit: (value) => savePaneSize(layoutStorageKeys.logSidebar, value) }}></div>
            <div class="log-stream-panel">
              <div class="log-stream-heading"><div><p class="eyebrow">Streaming output</p><h2>{logTarget.pod}</h2><p>{activeCluster} · {logScopeLabel || 'Pod'} · {logTarget.namespace}</p></div><div class="table-actions"><button class="secondary" on:click={() => { closeLogs(); void navigateTo('Workloads') }}>← Back to workloads</button></div></div>
              <div class="log-toolbar"><div><strong>Live logs</strong><small class="log-stream-state log-stream-{logStreamStatus}">{openingLogsTarget ? 'Opening the stream…' : loadingLogs ? 'Loading…' : logStatusLabel}</small></div><div class="log-search" role="search"><Search size={13} /><input bind:value={logSearch} placeholder="Search logs" aria-label="Search log output" spellcheck="false" on:keydown={handleLogSearchKey} />{#if logSearch}<span class:log-search-none={!logSearchHits.total}>{logSearchHits.total ? `${logMatchIndex + 1}/${logSearchHits.total}` : '0/0'}</span><button type="button" aria-label="Previous match" title="Previous match · ⇧↩" disabled={!logSearchHits.total} on:click={() => stepLogMatch(-1)}>↑</button><button type="button" aria-label="Next match" title="Next match · ↩" disabled={!logSearchHits.total} on:click={() => stepLogMatch(1)}>↓</button><button type="button" aria-label="Clear log search" on:click={() => (logSearch = '')}>×</button>{/if}</div><div class="log-toolbar-actions">{#if logContainers.length > 1}<label>Container <select bind:value={selectedLogContainer} on:change={() => loadLogs(true)}>{#each logContainers as container}<option value={container}>{container}</option>{/each}</select></label>{/if}<button class="log-tool-button" disabled={loadingLogs || !logTarget} on:click={() => loadLogs(true)}><RefreshCw size={13} class={loadingLogs ? 'animate-spin' : ''} /><span>{loadingLogs ? 'Refreshing' : 'Refresh'}</span></button><button class:log-tool-button-active={logPrettyJson} class="log-tool-button" aria-pressed={logPrettyJson} title="Expand JSON log lines" on:click={() => (logPrettyJson = !logPrettyJson)}><span class="log-tool-glyph">{"{ }"}</span><span>JSON</span></button><button class:log-tool-button-copied={logsCopied} class="log-tool-button" disabled={!logLines.length} on:click={copyLogs}>{#if logsCopied}<Check size={13} />{:else}<Copy size={13} />{/if}<span>{logsCopied ? 'Copied' : 'Copy'}</span></button><button class="log-tool-button" disabled={!logLines.length || downloadingLogs} on:click={downloadLogs}><Download size={13} /><span>{downloadingLogs ? 'Saving' : 'Download'}</span></button></div></div>
              {#if loadingLogs && logLines.length === 0}<div class="log-opening-state"><span><RefreshCw size={22} class="animate-spin" /></span><div><p class="eyebrow">Opening logs</p><h3>{logTarget.pod}</h3><p>Connecting to the Pod and preparing the first live output. You can switch Pods from the left after it opens.</p></div></div>{:else}<pre class="live-log-output" bind:this={logViewport} aria-label={`${logTarget.pod} logs`}>{#if logLines.length}{#if logEntries.length}{#each visibleLogEntries as entry, entryIndex}<span class="log-line log-level-{entry.level}" class:log-line-multi={entry.lines > 1}><span class="log-time" title={entry.stamp}>{entry.time}</span><span class="log-text">{#if logSearchHits.pieces[entryIndex]}{#each logSearchHits.pieces[entryIndex] ?? [] as piece}{#if piece.match !== undefined}<mark data-match={piece.match} class:log-mark-current={piece.match === logMatchIndex}>{piece.text}</mark>{:else}{piece.text}{/if}{/each}{:else}{logDisplayTexts[entryIndex]}{/if}</span></span>{/each}{:else}No log lines match “{logSearch}”.{/if}{:else}The Pod returned no log lines for this container yet.{/if}</pre>{/if}
            </div>
          </section>
        {:else}
          <section class="empty-view"><div class="explore-orbit"><i></i><i></i><b>≡</b></div><h2>No logs selected</h2><p>Open a Pod directly or open a workload to choose one of its Pods. Logs stay in this full workspace tab.</p><button class="primary" on:click={() => navigateTo('Workloads')}>Browse workloads</button></section>
        {/if}
      {/if}
    </div>
    {#if cliDrawer.open && activeCliTab}
      <section class:cli-drawer-expanded={cliDrawer.expanded} class="cli-drawer" aria-label="Cluster terminals" style:--cli-height={`${cliHeight}px`}>
        <!-- svelte-ignore a11y_no_static_element_interactions --><div class="cli-drawer-grip" title="Drag to resize · double-click to expand" on:pointerdown={resizeCli} on:dblclick={() => setCliDrawer({ expanded: !cliDrawer.expanded })}></div>
        <header>
          <div class="cli-tabs">
            {#each clusterCliTabs as tab (tab.id)}
              <div class="cli-tab" class:cli-tab-active={tab === activeCliTab} data-cli-tab={tab.id}><button type="button" aria-pressed={tab === activeCliTab} title={cliTabLabel(tab)} on:click={() => showCliTab(tab.id)}>{#if tab.runId}<i class="cli-tab-running" title="Running"></i>{:else}<Terminal size={13} />{/if}<span>{cliTabLabel(tab)}</span></button><button type="button" class="cli-tab-close" aria-label={`Close ${cliTabLabel(tab)}`} title={tab.runId ? 'Stop the command and close' : 'Close terminal'} on:click={() => closeCliTab(tab)}><X size={12} /></button></div>
            {/each}
            <button type="button" class="cli-tab-new" aria-label="New terminal" title="New terminal" on:click={() => showCliTab(openCliTab())}><Plus size={14} /></button>
          </div>
          <div class="cli-drawer-actions"><span class="cli-scope">{singleNamespace(namespace) || 'kubeconfig default namespace'}</span>{#if clusterCliTabs.length > 1}<button type="button" class:cli-action-on={cliDrawer.split} aria-pressed={cliDrawer.split} aria-label="Show terminals side by side" title="Side by side" on:click={() => setCliDrawer({ split: !cliDrawer.split })}><Columns2 size={14} /></button>{/if}<button type="button" aria-label="Copy output" title="Copy output" disabled={!activeCliTab.lines.length} on:click={() => copyCliOutput(activeCliTab)}><Copy size={13} /></button><button type="button" aria-label="Clear output" title="Clear output · Ctrl+L" disabled={!activeCliTab.lines.length} on:click={() => (cliTabs = updateCliTab(cliTabs, activeCliTab.id, { lines: [] }))}>⌫</button><button type="button" aria-label={cliDrawer.expanded ? 'Shrink terminals' : 'Expand terminals'} title={cliDrawer.expanded ? 'Shrink' : 'Expand'} on:click={() => setCliDrawer({ expanded: !cliDrawer.expanded })}>{cliDrawer.expanded ? '▾' : '▴'}</button><button type="button" aria-label="Hide terminals" title="Hide · commands keep running" on:click={() => setCliDrawer({ open: false })}>×</button></div>
        </header>
        <div class="cli-panes">
          {#each shownCliTabs as tab (tab.id)}
            <!-- svelte-ignore a11y_no_static_element_interactions --><div class="cli-pane-slot" class:cli-pane-active={shownCliTabs.length > 1 && tab === activeCliTab} on:focusin={() => tab.id !== activeCliTab?.id && setCliDrawer({ activeId: tab.id })}>
              <TerminalPane {tab} history={cliHistory} starters={cliStarterCommands} onDraft={(draft) => (cliTabs = updateCliTab(cliTabs, tab.id, { draft }))} onRun={(command) => void runCliCommand(tab.id, command)} onStop={() => void stopCliRun(tab.runId)} onClear={() => (cliTabs = updateCliTab(cliTabs, tab.id, { lines: [] }))} />
            </div>
          {/each}
        </div>
      </section>
    {/if}
    <footer class="workspace-statusbar"><button class:workspace-cli-active={cliDrawer.open} type="button" disabled={!activeClusterId} title={activeClusterId ? `Open terminal for ${activeCluster}` : 'Select a cluster first'} on:click={toggleClusterCli}><Terminal size={14} /><span>CLI</span></button>{#if activeClusterId}<small>{activeCluster} · {namespace === 'all namespaces' ? namespace : namespaceLabel(namespace)}</small>{/if}<div class="workspace-zoom-controls" role="group" aria-label="Interface size"><button type="button" disabled={uiScale <= 0.8} aria-label="Decrease interface size" title="Decrease interface size" on:click={() => adjustUiScale(-0.05)}>−</button><output aria-live="polite">{Math.round(uiScale * 100)}%</output><button type="button" disabled={uiScale >= 1.25} aria-label="Increase interface size" title="Increase interface size" on:click={() => adjustUiScale(0.05)}>+</button></div></footer>
  </section>

  {#if updateDialogOpen}
    <div class="modal-backdrop deletion-backdrop" role="presentation" on:click={() => updateState !== 'downloading' && dismissUpdateDialog()}>
      <div use:focusOnMount class="deletion-modal update-dialog" role="dialog" aria-modal="true" aria-labelledby="update-dialog-title" tabindex="-1" on:click|stopPropagation on:keydown|stopPropagation={(event) => event.key === 'Escape' && updateState !== 'downloading' && dismissUpdateDialog()}>
        <div class="update-dialog-mark"><img src="/kuberniva-mark.svg" alt="" /></div>
        {#if updateState === 'checking'}
          <h2 id="update-dialog-title">Checking for updates…</h2>
          <p class="deletion-intro">Looking for a newer version…</p>
        {:else if updateState === 'current'}
          <h2 id="update-dialog-title">You're up to date</h2>
          <p class="deletion-intro">{appVersion} is the latest version.</p>
          <div class="deletion-actions"><button class="primary" on:click={dismissUpdateDialog}>OK</button></div>
        {:else if updateState === 'error'}
          <h2 id="update-dialog-title">Couldn't check for updates</h2>
          <p class="deletion-intro">{updateError}</p>
          <div class="deletion-actions"><button class="secondary" on:click={dismissUpdateDialog}>Close</button><button class="primary" on:click={() => checkForUpdates(false)}>Try again</button></div>
        {:else if pendingUpdate}
          <p class="eyebrow">Update available</p>
          <h2 id="update-dialog-title">Version {pendingUpdate.version}</h2>
          <p class="deletion-intro">{updateState === 'ready' ? 'The update is installed. Restart to start using it.' : `You have ${appVersion || 'an older version'}. It downloads in the background and applies when Kuberniva restarts.`}</p>
          {#if pendingUpdate.body && updateState !== 'ready'}<section class="update-notes">{#each parseReleaseNotes(pendingUpdate.body) as block}{#if block.type === 'heading'}<h3>{block.text}</h3>{:else if block.type === 'label'}<h4>{block.text}</h4>{:else if block.type === 'list'}<ul>{#each block.items as item}<li>{@render noteInline(item)}</li>{/each}</ul>{:else}<p>{@render noteInline(block.inline)}</p>{/if}{/each}</section>{/if}
          {#if updateState === 'downloading'}<div class="update-progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={updateProgress === null ? undefined : Math.round(updateProgress * 100)}><i class:update-progress-indeterminate={updateProgress === null} style:width={updateProgress === null ? '35%' : `${Math.round(updateProgress * 100)}%`}></i></div>{/if}
          <div class="deletion-actions">
            {#if updateState === 'ready'}<button class="secondary" on:click={dismissUpdateDialog}>Later</button><button class="primary" on:click={restartToUpdate}><RefreshCw size={14} /> Restart now</button>
            {:else if updateState === 'downloading'}<button class="secondary" disabled>{updateProgress === null ? 'Downloading…' : `Downloading ${Math.round(updateProgress * 100)}%`}</button>
            {:else}<button class="secondary" on:click={dismissUpdateDialog}>Later</button><button class="primary" on:click={installUpdate}><Download size={14} /> Download and install</button>{/if}
          </div>
        {/if}
      </div>
    </div>
  {/if}
  {#if argoDialog}
    {@const dialog = argoDialog}
    <div class="modal-backdrop deletion-backdrop" role="presentation" on:click={() => !runningArgoAction && (argoDialog = null)}>
      <div use:focusOnMount class="deletion-modal argo-action-modal" role="dialog" aria-modal="true" aria-labelledby="argo-dialog-title" tabindex="-1" on:click|stopPropagation on:keydown|stopPropagation={(event) => event.key === 'Escape' && !runningArgoAction && (argoDialog = null)}>
        <div class="deletion-modal-mark">{#if dialog.action === 'rollback'}<Undo2 size={18} />{:else if dialog.action === 'terminate'}<Ban size={18} />{:else if dialog.action === 'set-auto-sync'}<Zap size={18} />{:else}<GitBranch size={18} />{/if}</div>
        <p class="eyebrow">Argo CD · {dialog.app.name}</p>
        <h2 id="argo-dialog-title">{dialog.action === 'sync' ? (dialog.resources?.length ? `Sync ${dialog.resources[0].kind} ${dialog.resources[0].name}?` : `Sync ${dialog.app.name}?`) : dialog.action === 'rollback' ? `Roll back to #${dialog.historyId}?` : dialog.action === 'terminate' ? 'Terminate the running sync?' : dialog.action === 'set-auto-sync' ? (dialog.enable ? 'Turn on auto-sync?' : 'Turn off auto-sync?') : 'Refresh from Git?'}</h2>
        <p class="deletion-intro">{dialog.action === 'sync' ? 'Argo CD applies the chosen revision to the destination.' : dialog.action === 'rollback' ? `Argo CD re-applies revision ${dialog.revision || ''} from the deployment history.` : dialog.action === 'terminate' ? 'Argo CD stops the current operation. Resources already applied stay as they are.' : dialog.action === 'set-auto-sync' ? (dialog.enable ? 'Argo CD will sync automatically whenever Git changes.' : 'Changes in Git will wait for a manual sync.') : 'Argo CD compares the live state with Git again. Nothing in the cluster changes.'}</p>
        {#if dialog.action === 'sync'}
          <div class="argo-dialog-options">
            <label class="argo-dialog-field">Revision<input bind:value={argoSyncOptions.revision} placeholder="Branch, tag, or commit" spellcheck="false" /></label>
            <label><input type="checkbox" bind:checked={argoSyncOptions.prune} />Prune<small>Delete resources that are no longer in Git</small></label>
            <label><input type="checkbox" bind:checked={argoSyncOptions.dryRun} />Dry run<small>Validate without changing the cluster</small></label>
            <label><input type="checkbox" bind:checked={argoSyncOptions.applyOutOfSyncOnly} />Apply out-of-sync only<small>Skip resources that already match</small></label>
            <label><input type="checkbox" bind:checked={argoSyncOptions.force} />Force<small>Delete and recreate resources that cannot be patched</small></label>
          </div>
        {:else if dialog.action === 'rollback'}
          <div class="argo-dialog-options"><label><input type="checkbox" bind:checked={argoSyncOptions.prune} />Prune<small>Delete resources that are not in that revision</small></label></div>
        {:else if dialog.action === 'set-auto-sync' && dialog.enable}
          <div class="argo-dialog-options">
            <label><input type="checkbox" bind:checked={argoAutoSyncOptions.selfHeal} />Self-heal<small>Revert manual changes made in the cluster</small></label>
            <label><input type="checkbox" bind:checked={argoAutoSyncOptions.prune} />Prune<small>Delete resources removed from Git</small></label>
          </div>
        {/if}
        <dl class="deletion-target-summary"><div><dt>Cluster</dt><dd>{activeCluster}</dd></div><div><dt>Application</dt><dd>{dialog.app.namespace}/{dialog.app.name}</dd></div><div><dt>Destination</dt><dd>{dialog.app.destination}</dd></div></dl>
        <div class="deletion-actions"><button class="secondary" disabled={runningArgoAction} on:click={() => (argoDialog = null)}>Cancel</button><button class={dialog.action === 'terminate' || (dialog.action === 'sync' && argoSyncOptions.force) ? 'destructive' : 'primary'} disabled={runningArgoAction} on:click={runArgoAction}>{runningArgoAction ? 'Sending…' : dialog.action === 'sync' ? (argoSyncOptions.dryRun ? 'Dry run' : 'Sync now') : dialog.action === 'rollback' ? 'Roll back' : dialog.action === 'terminate' ? 'Terminate' : dialog.action === 'set-auto-sync' ? (dialog.enable ? 'Turn on' : 'Turn off') : 'Refresh'}</button></div>
      </div>
    </div>
  {/if}
  {#if deletionTarget}
    <div class="modal-backdrop deletion-backdrop" role="presentation" on:click={cancelDeletion}>
      <div bind:this={deletionDialog} class="deletion-modal" role="dialog" aria-modal="true" aria-labelledby="deletion-dialog-title" aria-describedby="deletion-dialog-description" tabindex="-1" on:click|stopPropagation on:keydown|stopPropagation={handleDeletionDialogKeydown}>
        <div class="deletion-modal-mark">!</div>
        {#if deletionStep === 1}
          <p class="eyebrow">Review deletion request</p>
          <h2 id="deletion-dialog-title">{deletionTarget.type === 'resource' ? `Delete ${deletionTarget.resource.kind}?` : deletionTarget.type === 'bulk-resource' ? `Delete ${deletionTarget.objects.length} ${deletionTarget.objects.length === 1 ? deletionTarget.resource.kind : kindLabel(deletionTarget.resource)}?` : 'Remove kubeconfig context?'}</h2>
          <p id="deletion-dialog-description" class="deletion-intro">{deletionTarget.type === 'resource' ? 'This sends a Kubernetes DELETE request only to the cluster and namespace shown below.' : deletionTarget.type === 'bulk-resource' ? 'This sends one Kubernetes DELETE request per selected object. The list stays scoped to the current resource kind and namespace.' : 'This removes the context from the app only. The original kubeconfig file is not changed.'}</p>
          <dl class="deletion-target-summary">
            <div><dt>Target</dt><dd>{deletionTargetName()}</dd></div>
            {#if deletionTarget.type === 'resource'}
              <div><dt>Cluster</dt><dd>{deletionTarget.cluster}</dd></div><div><dt>Namespace</dt><dd>{deletionTarget.object.namespace || namespaceLabel(deletionTarget.namespaceScope)}</dd></div>
            {:else if deletionTarget.type === 'bulk-resource'}
              <div><dt>Cluster</dt><dd>{deletionTarget.cluster}</dd></div><div><dt>Kind</dt><dd>{deletionTarget.resource.kind}</dd></div><div><dt>Scope</dt><dd>{namespaceLabel(deletionTarget.namespaceScope)}</dd></div><div><dt>Count</dt><dd>{deletionTarget.objects.length}</dd></div><div><dt>Selected</dt><dd class="deletion-selected-names" title={deletionTarget.objects.map((object) => bulkDeletionObjectLabel(deletionTarget, object)).join(', ')}>{deletionTarget.objects.map((object) => bulkDeletionObjectLabel(deletionTarget, object)).join(', ')}</dd></div>
            {:else}
              <div><dt>Source</dt><dd title={deletionTarget.cluster.kubeconfigPath}>{deletionTarget.cluster.kubeconfigPath}</dd></div>
            {/if}
          </dl>
          <div class="deletion-warning">{deletionTarget.type === 'resource' || deletionTarget.type === 'bulk-resource' ? 'Deletion cannot be undone. Kubernetes may handle dependents according to the resource’s configured deletion policy.' : 'You can bring this context back later by manually syncing its kubeconfig source. No source file is edited or deleted.'}</div>
          <div class="deletion-actions"><button class="secondary" disabled={deletingResource} on:click={cancelDeletion}>Cancel</button><button class="destructive" disabled={deletingResource} on:click={continueDeletion}>Continue</button></div>
        {:else}
          <p class="eyebrow">Final confirmation</p>
          <h2 id="deletion-dialog-title">Are you sure?</h2>
          <p id="deletion-dialog-description" class="deletion-intro">This is the final confirmation. Kubernetes will receive the exact deletion request described above, and the action cannot be undone.</p>
          {#if bulkDeleteProgress}<p class="bulk-delete-progress" aria-live="polite">Deleting {bulkDeleteProgress.completed} of {bulkDeleteProgress.total}… {bulkDeleteProgress.failed ? `${bulkDeleteProgress.failed} failed so far` : 'No failures so far'}</p>{/if}
          <div class="deletion-actions"><button class="secondary" disabled={deletingResource} on:click={() => { deletionStep = 1; void tick().then(() => deletionDialog?.focus()); }}>Back</button><button bind:this={deletionConfirmButton} class="destructive" disabled={deletingResource} on:click={confirmDeletion}>{deletingResource ? 'Deleting…' : deletionTarget.type === 'resource' ? 'Delete resource' : deletionTarget.type === 'bulk-resource' ? `Delete ${deletionTarget.objects.length} objects` : 'Remove context'}</button></div>
        {/if}
      </div>
    </div>
  {/if}

  {#if createYamlOpen}
    <CreateYaml call={clusterCall} base={clusterBase} namespace={singleNamespace(namespace) || 'default'} onClose={() => (createYamlOpen = false)} onApplied={() => void (activeView === 'Workloads' && workloadResource && !editorObject ? selectWorkloadResource(workloadResource) : null)} onOpen={(result) => { createYamlOpen = false; void openReference({ kind: result.kind, group: result.group, name: result.name, namespace: result.namespace || undefined }); }} />
  {/if}

  {#if actionTarget && !actionTarget.action.instant}
    {@const target = actionTarget}
    <div class="modal-backdrop deletion-backdrop" role="presentation" on:click={() => !target.running && (actionTarget = null)}>
      <!-- svelte-ignore a11y_no_noninteractive_element_to_interactive_role a11y_no_noninteractive_element_interactions -->
      <form use:focusOnMount class="deletion-modal action-modal" role="dialog" aria-modal="true" aria-labelledby="action-dialog-title" tabindex="-1" on:submit|preventDefault={confirmObjectAction} on:click|stopPropagation on:keydown|stopPropagation={(event) => event.key === 'Escape' && !target.running && (actionTarget = null)}>
        <h2 id="action-dialog-title">{target.action.title}</h2>
        <p class="deletion-intro">{target.action.detail}</p>
        {#if target.action.id === 'scale'}<label class="action-replicas">Pods<input inputmode="numeric" bind:value={actionTarget.replicas} aria-label="Number of Pods" /></label>{/if}
        <p class="action-place">{target.resource.kind} · {target.object.namespace ? `${target.object.namespace} · ` : ''}{activeCluster}</p>
        {#if target.error}<p class="eso-message">{target.error}</p>{/if}
        <div class="deletion-actions"><button type="button" class="secondary" disabled={target.running} on:click={() => (actionTarget = null)}>Cancel</button><button type="submit" class={target.action.danger ? 'destructive' : 'primary'} disabled={target.running}>{target.running ? 'Working…' : target.action.label.replace('…', '')}</button></div>
      </form>
    </div>
  {/if}

  {#if commandOpen}
    <div class="modal-backdrop" role="presentation" on:click={() => (commandOpen = false)}>
      <div class="command-modal" role="dialog" aria-modal="true" aria-label="Search resources" tabindex="-1" on:click|stopPropagation on:keydown|stopPropagation={handleCommandKeydown}>
        <div class="command-input"><Search size={16} /><input id="global-command-search" bind:value={commandQuery} aria-label="Search Kubernetes resources" placeholder="Search types and objects" /><kbd>esc</kbd></div>
        {#if commandQuery.trim()}
          <p class="eyebrow">{globalSearchResults.length ? `${globalSearchResults.length} matches` : 'No matches'}</p>
          <div class="command-results" role="listbox" aria-label="Search results">
            {#each globalSearchResults as result, resultIndex}
              <button class="command-result" type="button" role="option" aria-selected={resultIndex === commandIndex} on:pointermove={() => (commandIndex = resultIndex)} on:click={() => openGlobalSearchResult(result)}><span class="command-result-mark">{result.type === 'object' ? '○' : '◇'}</span><span><strong>{result.title}</strong><small>{result.detail}</small></span><b>{result.type === 'object' ? 'Open' : 'Browse'}</b></button>
            {:else}
              <div class="command-empty"><Search size={18} /><strong>No discovered resource matches “{commandQuery}”</strong><small>Try a kind, object name, API group, or version such as v1beta1.</small></div>
            {/each}
          </div>
        {:else}
          <p class="eyebrow">Search the active cluster</p>
          <div class="command-hint"><Search size={18} /><div><strong>Find a resource type, or an object in the list you have open</strong><small>Try “secret”, “ingress”, or part of a name.</small></div></div>
          <button class="command-secondary-action" type="button" on:click={() => { commandOpen = false; void openResourcesHome(false) }}><LayoutGrid size={16} /> <span>Browse all resource types</span><kbd>↵</kbd></button>
          <button class="command-secondary-action" type="button" on:click={() => { commandOpen = false; kubeconfigOpen = true }}><Plus size={16} /> <span>Add a kubeconfig</span></button>
        {/if}
      </div>
    </div>
  {/if}

  {#if kubeconfigOpen}
    <div class="modal-backdrop kubeconfig-backdrop" role="presentation" on:click={() => closeKubeconfigModal()}>
      <div class="kubeconfig-modal" role="dialog" aria-modal="true" aria-labelledby="kubeconfig-modal-title" aria-describedby="kubeconfig-modal-description" tabindex="-1" on:click|stopPropagation on:keydown|stopPropagation={handleKubeconfigModalKeydown}>
        <div class="kubeconfig-modal-heading"><div class="modal-kube-mark"><Server size={18} /></div><div><h2 id="kubeconfig-modal-title">Add kubeconfig</h2><p id="kubeconfig-modal-description">Add one source without replacing any clusters already in your workspace.</p></div></div>

        <div class="kubeconfig-source-modes" role="tablist" aria-label="Kubeconfig source type">
          <button id="kubeconfig-source-tab-file" type="button" class:source-mode-active={kubeconfigInputMode === 'file'} role="tab" aria-selected={kubeconfigInputMode === 'file'} aria-controls="kubeconfig-source-panel" tabindex={kubeconfigInputMode === 'file' ? 0 : -1} on:click={() => (kubeconfigInputMode = 'file')} on:keydown={(event) => handleKubeconfigSourceTabKeydown(event, 'file')}><span><FileText size={15} /></span><strong>File</strong><small>One kubeconfig</small></button>
          <button id="kubeconfig-source-tab-folder" type="button" class:source-mode-active={kubeconfigInputMode === 'folder'} role="tab" aria-selected={kubeconfigInputMode === 'folder'} aria-controls="kubeconfig-source-panel" tabindex={kubeconfigInputMode === 'folder' ? 0 : -1} on:click={() => (kubeconfigInputMode = 'folder')} on:keydown={(event) => handleKubeconfigSourceTabKeydown(event, 'folder')}><span><Folder size={15} /></span><strong>Folder</strong><small>Many files</small></button>
          <button id="kubeconfig-source-tab-paste" type="button" class:source-mode-active={kubeconfigInputMode === 'paste'} role="tab" aria-selected={kubeconfigInputMode === 'paste'} aria-controls="kubeconfig-source-panel" tabindex={kubeconfigInputMode === 'paste' ? 0 : -1} on:click={() => (kubeconfigInputMode = 'paste')} on:keydown={(event) => handleKubeconfigSourceTabKeydown(event, 'paste')}><span><ClipboardPaste size={15} /></span><strong>Paste YAML</strong><small>From clipboard</small></button>
        </div>

        {#if kubeconfigInputMode === 'paste'}
          <div id="kubeconfig-source-panel" class="kubeconfig-source-panel paste-source-panel" role="tabpanel" aria-labelledby="kubeconfig-source-tab-paste">
            <div class="source-panel-heading"><div><strong>Paste kubeconfig YAML</strong></div><b>YAML</b></div>
            <textarea aria-label="Kubeconfig YAML" bind:value={pastedKubeconfig} spellcheck="false" placeholder={'apiVersion: v1\nkind: Config\nclusters:\n  - cluster: …\ncontexts:\n  - context: …'}></textarea>
            <p class="paste-security-note"><span>✓</span>Your existing sources remain untouched. The pasted configuration is stored only in local app data.</p>
          </div>
        {:else}
          <div id="kubeconfig-source-panel" class="kubeconfig-source-panel" role="tabpanel" aria-labelledby={`kubeconfig-source-tab-${kubeconfigInputMode}`}>
            <div class="source-panel-heading"><div><strong>{kubeconfigInputMode === 'folder' ? 'Choose a kubeconfig folder' : 'Choose a kubeconfig file'}</strong><small>{kubeconfigInputMode === 'folder' ? 'Every readable kubeconfig in the folder is discovered.' : 'Paths can be absolute, relative to home, or begin with ~/.'}</small></div></div>
            <label>{kubeconfigInputMode === 'folder' ? 'Folder path' : 'File path'}<input bind:value={kubeconfigPath} placeholder={kubeconfigInputMode === 'folder' ? '~/clusters' : 'Default: ~/.kube/config'} /></label>
            <div class="source-picker-actions"><button class="secondary" on:click={() => chooseKubeconfig(kubeconfigInputMode === 'folder')}>{kubeconfigInputMode === 'folder' ? 'Choose folder…' : 'Choose file…'}</button></div>
          </div>
        {/if}

        <div class="kubeconfig-modal-footer"><button class="secondary" disabled={loadingCatalog} on:click={() => closeKubeconfigModal()}>Cancel</button><button class="primary" disabled={loadingCatalog || (kubeconfigInputMode === 'paste' && !pastedKubeconfig.trim())} on:click={() => kubeconfigInputMode === 'paste' ? importPastedKubeconfig() : connectKubeconfig()}>{loadingCatalog ? (kubeconfigInputMode === 'paste' ? 'Importing…' : 'Discovering…') : (kubeconfigInputMode === 'paste' ? 'Import contexts' : 'Add & discover')}</button></div>
      </div>
    </div>
  {/if}

  {#if selectedResource && activeView !== 'Resources'}
      <aside class="resource-detail-tab" aria-label={`${selectedResource.kind} objects`}>
      <div class="resource-drawer">
        <div class="drawer-heading"><div><span class:custom={selectedResource.custom}>{selectedResource.custom ? '◇' : '○'}</span><div><h2>{selectedResource.kind}</h2><p>{selectedResource.apiVersion} · {selectedResource.namespaced ? namespace : 'cluster scope'}</p></div></div><button aria-label="Close resource drawer" on:click={() => (selectedResource = null)}>×</button></div>
        {#if loadingObjects}
          <div class="drawer-state"><i></i>Listing {selectedResource.plural}…</div>
        {:else if loadingRelatedPods}
          <div class="drawer-state"><i></i>Finding Pods for this {selectedResource.kind}…</div>
        {:else if relatedPods !== null}
          <div class="related-pods"><div class="related-heading"><button on:click={() => { relatedPods = null; relatedObject = null }}>← Back</button><span>Pods selected by this {selectedResource.kind}</span>{#if relatedObject}<button class="inline-yaml" on:click={() => selectedResource && relatedObject && openYamlEditor(selectedResource, relatedObject)}>View YAML</button>{/if}</div>{#if relatedPods.length === 0}<div class="drawer-state">No matching Pods found.</div>{:else}<div class="object-list">{#each relatedPods as pod}<button disabled={Boolean(openingLogsTarget)} aria-busy={isOpeningLogs('Pod', pod)} on:click={() => openPodLogs(pod, relatedPods || [], `${selectedResource?.kind || 'Workload'} · ${relatedObject?.name || 'workload'}`)}><span class="object-icon">□</span><div><strong>{pod.name}</strong><small>{pod.namespace || 'namespace unavailable'}</small></div><span>{isOpeningLogs('Pod', pod) ? 'Opening logs…' : 'Logs →'}</span></button>{/each}</div>{/if}</div>
        {:else if resourceObjects.length === 0}
          <div class="drawer-state">No {selectedResource.plural} found in this scope.</div>
        {:else}
          <div class="object-list">{#each resourceObjects as object}<button aria-busy={selectedResource.kind === 'Pod' && isOpeningLogs('Pod', object)} on:click={() => openObject(selectedResource!, object)}><span class="object-icon">□</span><div><strong>{object.name}</strong><small>{object.namespace || 'cluster scoped'} {object.createdAt ? `· ${object.createdAt}` : ''}</small></div><span>{selectedResource.kind === 'Pod' ? (isOpeningLogs('Pod', object) ? 'Opening logs…' : 'Logs →') : selectedResource.category === 'Workloads' ? 'Pods →' : 'Details →'}</span></button>{/each}</div>
        {/if}
        <div class="drawer-footer"><span>Demand-loaded · no background fan-out</span><span>Open an object for its live details.</span></div>
      </div>
      </aside>
  {/if}


  {#if yamlResource && yamlObject && !yamlDocked}
    <aside class="resource-yaml-tab" aria-label={`${yamlObject.name} YAML`}>
      <div class="yaml-surface">
        <div class="drawer-heading yaml-heading"><div><div><h2>{yamlObject.name}</h2><p>{yamlResource.kind} · {yamlObject.namespace || 'cluster scoped'}</p></div></div><button class="yaml-close" aria-label="Close YAML" title="Close" on:click={closeYamlEditor}>×</button></div>
        {@render yamlPanel()}
      </div>
    </aside>
  {/if}

  {#if editorResource && editorObject && activeView !== 'Resources' && activeView !== 'Workloads'}
    <aside class="resource-editor-tab" aria-label={`${editorResource.kind} editor`}>
      <div class="resource-editor">
        <div class="drawer-heading"><div><span class:custom={editorResource.custom}>{editorResource.kind === 'Secret' ? '◈' : editorResource.kind === 'ConfigMap' ? '◇' : '⌁'}</span><div><h2>{editorObject.name}</h2><p>{editorResource.kind} · {editorObject.namespace || 'cluster scoped'}</p></div></div><div class="inspector-heading-actions">{#if editorPermissionSet.canGet}<button class="secondary" disabled={loadingEditor} on:click={() => openYamlEditor(editorResource!, editorObject!)}>YAML</button>{/if}<button aria-label="Close editor" on:click={() => closeEditor()}>×</button></div></div>
        {#if loadingEditor}
          <div class="drawer-state"><i></i>Loading live resource data…</div>
        {:else}
          {#if editorCertificate}
            <section class:expired={editorCertificate.expired} class="certificate-card"><div><span>⌁</span><div><strong>{editorCertificate.expired ? 'Certificate expired' : 'TLS certificate'}</strong><p>Expires {editorCertificate.expiresAt}</p></div></div><b>{certificateRemainingLabel(editorCertificate)}</b></section>
          {/if}
          {#if editorResource.kind === 'Secret' || editorResource.kind === 'ConfigMap'}
            <section class="configuration-values-editor">
              <div class="configuration-values-toolbar"><small>{editorEntries.length} {editorEntries.length === 1 ? 'key' : 'keys'}{editorEntrySearch ? ` · ${filteredEditorEntries.length} shown` : ''}{editorResource.kind === 'Secret' ? (revealSecret ? ' · decoded' : ' · base64') : ''}</small><div>{#if editorEntries.length > 8}<label class="configuration-key-search"><Search size={12} /><input bind:value={editorEntrySearch} placeholder="Filter keys" aria-label="Filter configuration keys" spellcheck="false" />{#if editorEntrySearch}<button type="button" aria-label="Clear key filter" on:click={() => (editorEntrySearch = '')}>×</button>{/if}</label>{/if}{#if editorResource.kind === 'Secret'}<button class="reveal-button" on:click={() => (revealSecret = !revealSecret)}>{revealSecret ? 'Hide decoded' : 'Reveal decoded'}</button>{/if}{#if editorPermissionSet.canUpdate}<button class="configuration-add-key" type="button" on:click={addEditorEntry}>＋ Add key</button>{/if}</div></div>
              {#if editorEntries.length === 0}<div class="configuration-values-empty">No values yet.{#if editorPermissionSet.canUpdate}<button type="button" on:click={addEditorEntry}>Add the first key</button>{/if}</div>{:else}<div class:configuration-preview-dense={editorEntries.length > 8} class="configuration-preview-list">{#each filteredEditorEntries as { entry, index }}{@const format = editorEntryFormat(entry, revealSecret)}<article class:configuration-preview-open={expandedEditorEntryIndex === index} class="configuration-preview-card"><button class="configuration-preview-toggle" type="button" aria-expanded={expandedEditorEntryIndex === index} on:click={() => toggleEditorEntry(index)}><span class={`configuration-preview-type configuration-preview-type-${format.tone}`}>{format.short}</span><span><strong>{entry.key || `Entry ${index + 1}`}</strong><small>{format.label}</small></span><code>{editorEntryPreview(entry, revealSecret)}</code><b>{expandedEditorEntryIndex === index ? '⌃' : '⌄'}</b></button>{#if expandedEditorEntryIndex === index}{#if editorPermissionSet.canUpdate}<div class="configuration-preview-editor"><label><span>Key</span><input value={entry.key} on:input={(event) => updateEditorEntryKey(index, event.currentTarget.value)} spellcheck="false" /></label><label><span>Value{#if editorResource?.kind === 'Secret' && !revealSecret}<button type="button" class="secret-reveal-to-edit" on:click|preventDefault={() => (revealSecret = true)}>Reveal to edit</button>{/if}</span><textarea use:autoSizeTextarea={editorEntryDisplayValue(entry, revealSecret)} value={editorEntryDisplayValue(entry, revealSecret)} readonly={editorResource?.kind === 'Secret' && !revealSecret} title={editorResource?.kind === 'Secret' && !revealSecret ? 'Base64 shown. Reveal decoded values to edit as plain text.' : undefined} on:input={(event) => updateEditorEntryValue(index, event.currentTarget.value)} spellcheck="false"></textarea></label><button class="configuration-preview-remove" type="button" on:click={() => removeEditorEntry(index)}>Remove key</button></div>{:else}<div class="configuration-preview-readonly"><pre>{editorEntryDisplayValue(entry, revealSecret)}</pre></div>{/if}{/if}</article>{:else}<div class="configuration-filter-empty"><Search size={16} /><span>No keys match “{editorEntrySearch}”</span></div>{/each}</div>{/if}
            </section>
          {:else if !editorCertificate}
            <div class="drawer-state">This resource has no editable data view yet.</div>
          {/if}
        {/if}
        <div class="drawer-footer drawer-footer-compact"><div class="editor-footer-actions">{#if editorPermissionSet.resolved && !editorPermissionSet.canUpdate && !editorPermissionSet.canDelete}<span class="permission-readonly-badge">Read only</span>{/if}{#if editorPermissionSet.canGet}<button class="secondary" disabled={loadingEditor} on:click={() => openYamlEditor(editorResource!, editorObject!)}>YAML</button>{/if}{#if (editorResource.kind === 'Secret' || editorResource.kind === 'ConfigMap') && editorPermissionSet.canUpdate}<button class="primary" disabled={loadingEditor || savingEditor} on:click={saveEditor}>{savingEditor ? 'Saving…' : 'Save'}</button>{:else if editorResource.kind !== 'Secret' && editorResource.kind !== 'ConfigMap'}<button class="secondary" on:click={() => closeEditor()}>Close</button>{/if}</div></div>
      </div>
    </aside>
  {/if}

  {#if toast}<div class:toast-error={toastTone === 'error'} class="toast" role={toastTone === 'error' ? 'alert' : 'status'}><span>{toastTone === 'error' ? '!' : '✓'}</span>{toast}</div>{/if}
</main>
