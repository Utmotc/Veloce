import type { UiAppearance } from './appearance.svelte';

export type SettingsTab = 'general' | 'appearance' | 'categories' | 'browser' | 'floating_orb' | 'network' | 'schedule' | 'bt' | 'updates' | 'about' | 'vault' | 'api' | 'diagnostics';

export type TaskProtocol = 'http' | 'hls' | 'dash' | 'bt';

export type TaskStatus =
  | 'queued'
  | 'probing'
  | 'running'
  | 'paused'
  | 'merging'
  | 'completed'
  | 'failed';

export type SegmentState = 'pending' | 'active' | 'done';

export interface SegmentProgressView {
  idx: number;
  start: number;
  current: number;
  end: number;
  state: SegmentState;
}

export interface TaskView {
  id: string;
  protocol: TaskProtocol;
  status: TaskStatus;
  url: string;
  resolvedUrl: string | null;
  filename: string;
  saveDir: string;
  tempPath: string | null;
  totalBytes: number | null;
  downloadedBytes: number;
  maxConnections: number;
  speedLimitBps: number;
  etag: string | null;
  lastModified: string | null;
  headers?: Record<string, string>;
  referer: string | null;
  resumable: boolean;
  checksumSha256: string | null;
  errorCode: string | null;
  errorMessage: string | null;
  priority: number;
  createdAt: number;
  updatedAt: number;
  completedAt: number | null;
  speedBps: number;
  etaSeconds: number | null;
  activeConnections: number;
  liveDurationSeconds?: number | null;
  btStats?: BtLiveStats | null;
  segments: SegmentProgressView[];
}

export interface GlobalSnapshot {
  tasks: TaskView[];
  totalDownloadBps: number;
  speedHistoryBps: number[];
  activeCount: number;
  queuedCount: number;
  completedCount: number;
  failedCount: number;
  pausedCount: number;
  effectiveGlobalLimitBps: number;
  activeScheduleName: string | null;
}

export interface ProbeResult {
  originalUrl: string;
  finalUrl: string;
  filename: string;
  totalBytes: number | null;
  resumable: boolean;
  contentType: string | null;
  etag: string | null;
  lastModified: string | null;
  suggestedDir: string;
  matchedCategory: string | null;
}

export interface CreateTaskRequest {
  url: string;
  filename?: string | null;
  browserFilenameHint?: string | null;
  saveDir?: string | null;
  maxConnections?: number | null;
  speedLimitBps?: number | null;
  headers?: Record<string, string> | null;
  referer?: string | null;
  autoCategorize?: boolean | null;
  startImmediately?: boolean | null;
  protocol?: TaskProtocol | null;
  mediaOptions?: MediaTaskOptions | null;
  btOptions?: BtTaskOptions | null;
}

export interface BatchCreateRequest {
  urls: string[];
  saveDir?: string | null;
  renameTemplate?: string | null;
  maxConnections?: number | null;
  speedLimitBps?: number | null;
  headers?: Record<string, string> | null;
  referer?: string | null;
  autoCategorize?: boolean | null;
}

export interface BatchPreviewItem {
  url: string;
  originalName: string;
  resolvedName: string;
  targetDir: string;
}

export type DirectoryMode = 'relative' | 'absolute';

export interface CategoryRule {
  id: string;
  name: string;
  extensions: string[];
  directoryMode: DirectoryMode;
  targetDir: string;
  enabled: boolean;
  sortOrder: number;
}

export type ProxyMode = 'none' | 'system' | 'custom';

export interface ProxyConfig {
  mode: ProxyMode;
  customUrl: string;
  bypassList: string;
  applyToDownloads: boolean;
  applyToMirrorProbe: boolean;
  applyToUpdates: boolean;
}

export type CloseBehavior = 'ask' | 'minimize_to_tray' | 'exit';

export interface SpeedSchedule {
  id: string;
  name: string;
  daysMask: number;
  startMinute: number;
  endMinute: number;
  downloadBps: number;
  enabled: boolean;
}

export interface GithubMirrorEntry {
  id: string;
  name: string;
  prefix: string;
  enabled: boolean;
}

export interface MirrorBenchmarkResult {
  id: string;
  name: string;
  prefix: string;
  ok: boolean;
  latencyMs: number | null;
  speedBps: number | null;
  error: string | null;
  testedAt: number;
}

export interface GithubMirrorConfig {
  enabled: boolean;
  pinnedMirrorId: string | null;
  mirrors: GithubMirrorEntry[];
}

export interface DbIntegrityReport {
  ok: boolean;
  messages: string[];
  dbSizeBytes: number;
  taskCount: number;
  segmentCount: number;
}

export interface DiagnosticExportResult {
  zipPath: string;
  sizeBytes: number;
  includedFiles: string[];
}

export interface PowerState {
  keepAwakeActive: boolean;
  shutdownArmed: boolean;
  shutdownCountdownActive: boolean;
  shutdownRemainingSeconds: number;
}

export interface ShutdownCountdownPayload {
  active: boolean;
  remainingSeconds: number;
}

export interface ClipboardDetectedPayload {
  url: string;
  filenameHint: string;
  autoOpen?: boolean;
}

export interface ApiConfig {
  enabled: boolean;
  port: number;
  token: string;
  extensionConfirmDownloads: boolean;
  extensionCancelCooldown: boolean;
}

export interface AutomationConfig {
  webhookEnabled: boolean;
  webhookUrl: string;
  webhookSecret: string;
  webhookOnComplete: boolean;
  webhookOnFail: boolean;
  postScriptEnabled: boolean;
  postScriptCommand: string;
}

export interface PendingHandoffPayload {
  handoffId: string;
  url: string;
  filenameHint: string | null;
  referer: string | null;
  pageUrl: string | null;
  fileSize: number | null;
  mimeType: string | null;
  suggestedDir: string;
  defaultConnections: number;
}

export interface HandoffResolution {
  handoffId: string;
  action: 'accept' | 'return_to_browser' | 'cancel';
  filename?: string | null;
  saveDir?: string | null;
  maxConnections?: number | null;
}

export type FloatingOrbStyle = 'bar' | 'circle' | 'taskbar';
export type TaskbarSlot = 'left' | 'right';

export interface FloatingOrbConfig {
  style: FloatingOrbStyle;
  taskbarSlot: TaskbarSlot;
  alwaysOnTop: boolean;
  showSpeed: boolean;
  showTaskCount: boolean;
  opacity: number;
  autoHideWhenIdle: boolean;
}

export interface DirectoryPreset {
  id: string;
  name: string;
  path: string;
}

export interface Preferences {
  defaultDownloadDir: string;
  maxConcurrentTasks: number;
  defaultConnections: number;
  globalSpeedLimitBps: number;
  autoCategorize: boolean;
  verifyChunkSha256: boolean;
  theme: 'dark' | 'light' | 'system' | string;
  accentColor: string;
  appearance?: UiAppearance | null;
  userAgent: string;
  closeBehavior: CloseBehavior;
  lightweightMode: boolean;
  showTraySpeed: boolean;
  toastProgressEnabled: boolean;
  keepAwake: boolean;
  clipboardMonitor: boolean;
  proxy: ProxyConfig;
  githubMirror: GithubMirrorConfig;
  api: ApiConfig;
  automation: AutomationConfig;
  bt: BtConfig;
  autoExtract: AutoExtractConfig;
  updater: UpdaterConfig;
  floatingOrbEnabled: boolean;
  floatingOrb: FloatingOrbConfig;
  directoryPresets: DirectoryPreset[];
  clipboardAutoOpen: boolean;
  interceptedBrowsers: string[];
  autoStartSilent: boolean;
}

export type HashAlgorithm = 'sha256' | 'sha512' | 'sha1' | 'md5';

export interface HashVerifyResult {
  algorithm: HashAlgorithm;
  digest: string;
  expected: string | null;
  matched: boolean | null;
  durationMs: number;
}

export interface AppInfo {
  version: string;
  portableMode: boolean;
  dataDir: string;
  dbPath: string;
  apiBoundPort: number | null;
  extensionConnected?: boolean;
}

export interface ContextMenuItem {
  id: string;
  label: string;
  icon: string;
  enabled: boolean;
  checked: boolean;
  danger: boolean;
  separator: boolean;
}

export interface ContextMenuPayload {
  kind: string;
  items: ContextMenuItem[];
}

export type NavFilter = 'all' | 'active' | 'completed' | 'stopped';

export type CategoryFilter = 'all' | 'video' | 'audio_image' | 'archive' | 'doc_app' | 'bt';

export interface DiskSpaceInfo {
  path: string;
  totalBytes: number;
  freeBytes: number;
  usedBytes: number;
}

// Phase 4: Vault, JS Extensions, Media Engine & FFmpeg

export interface VaultSecret {
  cookies?: string | null;
  token?: string | null;
  extraHeaders: Record<string, string>;
}

export interface VaultAccountSummary {
  id: string;
  siteKey: string;
  displayName: string;
  domain: string;
  authType: string;
  isPrimary: boolean;
  hasCookies: boolean;
  hasToken: boolean;
  headerCount: number;
  createdAt: number;
  updatedAt: number;
}

export interface SaveVaultAccountRequest {
  id?: string | null;
  siteKey: string;
  displayName: string;
  domain: string;
  authType?: string;
  isPrimary: boolean;
  secret: VaultSecret;
}

export interface ExtensionPermissions {
  hosts: string[];
  vault: string[];
  storage: boolean;
}

export interface ExtensionManifest {
  id: string;
  name: string;
  version: string;
  description: string;
  entry: string;
  urlPatterns: string[];
  textPatterns: string[];
  permissions: ExtensionPermissions;
}

export interface InstalledExtension {
  manifest: ExtensionManifest;
  installDir: string;
  enabled: boolean;
  installedAt: number;
  updatedAt: number;
}

export interface MediaTrack {
  id: string;
  kind: 'video' | 'audio' | 'combined' | string;
  url: string;
  label: string;
  bandwidth?: number | null;
  width?: number | null;
  height?: number | null;
  codecs?: string | null;
  language?: string | null;
  frameRate?: string | null;
  mimeType?: string | null;
}

export interface MediaProbeResult {
  originalUrl: string;
  finalUrl: string;
  protocol: TaskProtocol;
  title: string;
  suggestedFilename: string;
  isLive: boolean;
  durationSeconds?: number | null;
  segmentCount?: number | null;
  encrypted: boolean;
  tracks: MediaTrack[];
  ffmpegAvailable: boolean;
}

export interface MediaTaskOptions {
  videoTrackUrl?: string | null;
  audioTrackUrl?: string | null;
  isLive: boolean;
  container?: string | null;
  selectedLabel?: string | null;
}

export interface ResolvedItem {
  name: string;
  url: string;
  size?: number | null;
  headers: Record<string, string>;
  referer?: string | null;
  mimeType?: string | null;
  protocol?: TaskProtocol | null;
  selectedByDefault?: boolean | null;
}

export interface ResolvedResource {
  source: 'extension' | 'media' | 'http' | string;
  extensionId?: string | null;
  title: string;
  items: ResolvedItem[];
  media?: MediaProbeResult | null;
  bt?: BtProbeResult | null;
  note?: string | null;
}

export interface FfmpegStatus {
  available: boolean;
  source: 'managed' | 'system' | 'none' | string;
  path?: string | null;
  version?: string | null;
}

// Phase 5: BitTorrent, Auto-Extract, Protocol Association & Updater

export interface BtFileEntry {
  index: number;
  path: string;
  size: number;
  selected: boolean;
}

export interface BtProbeResult {
  sourceKind: 'magnet' | 'torrent' | string;
  infoHash: string;
  name: string;
  totalBytes: number;
  files: BtFileEntry[];
  trackers: string[];
}

export interface BtTaskOptions {
  torrentBytesB64?: string | null;
  selectedFiles: number[];
  trackers: string[];
  stopSeedingOnComplete: boolean;
  maxSeedRatio: number;
}

export interface BtConfig {
  enabled: boolean;
  listenPort: number;
  enableDht: boolean;
  stopSeedingOnComplete: boolean;
  maxSeedRatio: number;
  trackers: string[];
}

export interface BtLiveStats {
  peersConnected: number;
  peersSeen: number;
  uploadBps: number;
  uploadedBytes: number;
  seedRatio: number;
}

export interface AutoExtractConfig {
  enabled: boolean;
  createSubfolder: boolean;
  deleteArchiveToTrash: boolean;
}

export interface ExtractResult {
  archivePath: string;
  outputDir: string;
  filesExtracted: number;
}

export interface UpdaterConfig {
  channel: 'stable' | 'beta' | string;
  manifestUrl: string;
  publicKey: string;
  autoCheck: boolean;
}

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion?: string | null;
  hasUpdate: boolean;
  channel: string;
  notes: string;
  downloadUrl?: string | null;
  sha256?: string | null;
  minisig?: string | null;
}

export interface UpdateProgressEvent {
  stage: 'downloading' | 'verifying' | 'installing' | string;
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number;
}

export interface ProtocolAssociationStatus {
  supported: boolean;
  magnetRegistered: boolean;
  veloceSchemeRegistered: boolean;
  torrentFileRegistered: boolean;
}
