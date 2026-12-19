import type {
  CreateTaskRequest,
  GlobalSnapshot,
  InstalledExtension,
  Preferences,
  TaskView,
  VaultAccountSummary,
} from './types';

const now = Date.now();
const HOUR = 3_600_000;
const DAY = 86_400_000;
const MB = 1024 * 1024;
const GB = 1024 * MB;

function makeSegments(total: number, count: number, ratio: number) {
  const segSize = Math.floor(total / count);
  return Array.from({ length: count }, (_, idx) => {
    const start = idx * segSize;
    const end = idx === count - 1 ? total - 1 : start + segSize - 1;
    const segLen = end - start + 1;
    const fill = Math.min(1, Math.max(0, ratio * (0.9 + (idx % 3) * 0.08)));
    const current = start + Math.floor(segLen * fill);
    return {
      idx,
      start,
      current,
      end,
      state: fill >= 0.999 ? ('done' as const) : ('active' as const),
    };
  });
}

let tasks: TaskView[] = [
  {
    id: 'mock-1',
    protocol: 'http',
    status: 'running',
    url: 'https://code.visualstudio.com/sha/download?build=stable&os=win32-x64-user',
    resolvedUrl: null,
    filename: 'VSCodeUserSetup-x64-1.96.2.exe',
    saveDir: 'C:\\Users\\Demo\\Downloads\\Programs',
    tempPath: null,
    totalBytes: 350 * MB,
    downloadedBytes: 243 * MB,
    maxConnections: 8,
    speedLimitBps: 0,
    etag: '"vsc-1962"',
    lastModified: null,
    headers: {},
    referer: null,
    resumable: true,
    checksumSha256: null,
    errorCode: null,
    errorMessage: null,
    priority: 0,
    createdAt: now - 15 * 60_000,
    updatedAt: now,
    completedAt: null,
    speedBps: Math.round(17.5 * MB),
    etaSeconds: 63,
    activeConnections: 8,
    segments: makeSegments(350 * MB, 8, 0.68),
  },
  {
    id: 'mock-2',
    protocol: 'http',
    status: 'running',
    url: 'https://download.blender.org/release/Blender4.3/blender-4.3.0-windows-x64.msi',
    resolvedUrl: null,
    filename: 'blender-4.3.0-windows-x64.msi',
    saveDir: 'C:\\Users\\Demo\\Downloads\\Programs',
    tempPath: null,
    totalBytes: 360 * MB,
    downloadedBytes: 186 * MB,
    maxConnections: 4,
    speedLimitBps: 0,
    etag: '"blender-43"',
    lastModified: null,
    headers: {},
    referer: null,
    resumable: true,
    checksumSha256: null,
    errorCode: null,
    errorMessage: null,
    priority: 0,
    createdAt: now - 5 * 60_000,
    updatedAt: now,
    completedAt: null,
    speedBps: Math.round(11.9 * MB),
    etaSeconds: 15,
    activeConnections: 4,
    segments: makeSegments(360 * MB, 4, 0.52),
  },
  {
    id: 'mock-3',
    protocol: 'http',
    status: 'completed',
    url: 'https://releases.ubuntu.com/24.04/ubuntu-24.04.1-desktop-amd64.iso',
    resolvedUrl: null,
    filename: 'Ubuntu-24.04.1-desktop-amd64.iso',
    saveDir: 'C:\\Users\\Demo\\Downloads\\Archives',
    tempPath: null,
    totalBytes: Math.round(4.3 * GB),
    downloadedBytes: Math.round(4.3 * GB),
    maxConnections: 8,
    speedLimitBps: 0,
    etag: '"ubuntu-2404"',
    lastModified: null,
    headers: {},
    referer: null,
    resumable: true,
    checksumSha256: 'e240e4b801f7bb68c20d1356b60968ad0c33a41d00d828e74ceb3364a0317be9',
    errorCode: null,
    errorMessage: null,
    priority: 0,
    createdAt: now - 12 * 60_000,
    updatedAt: now - 65_000,
    completedAt: now - 65_000,
    speedBps: 0,
    etaSeconds: null,
    activeConnections: 0,
    segments: [],
  },
  {
    id: 'mock-4',
    protocol: 'http',
    status: 'completed',
    url: 'https://cdn.example.com/demo/4k/Veloce-4K-Demo.mp4',
    resolvedUrl: null,
    filename: 'Veloce-4K-Demo.mp4',
    saveDir: 'C:\\Users\\Demo\\Downloads\\Videos',
    tempPath: null,
    totalBytes: 835 * MB,
    downloadedBytes: 835 * MB,
    maxConnections: 4,
    speedLimitBps: 0,
    etag: '"veloce-4k"',
    lastModified: null,
    headers: {},
    referer: null,
    resumable: true,
    checksumSha256: '3f1c7a8d9e2b4056c8f1a3d5e7b9c1f3a5d7e9b1c3f5a7d9e1b3c5f7a9d1e3b5',
    errorCode: null,
    errorMessage: null,
    priority: 0,
    createdAt: now - DAY - 2 * HOUR,
    updatedAt: now - DAY,
    completedAt: now - DAY,
    speedBps: 0,
    etaSeconds: null,
    activeConnections: 0,
    segments: [],
  },
  {
    id: 'mock-5',
    protocol: 'http',
    status: 'paused',
    url: 'https://desktop.docker.com/win/main/amd64/Docker%20Desktop%20Installer.exe',
    resolvedUrl: null,
    filename: 'Docker-Desktop-Installer.exe',
    saveDir: 'C:\\Users\\Demo\\Downloads\\Programs',
    tempPath: null,
    totalBytes: Math.round(1.12 * GB),
    downloadedBytes: Math.round(0.45 * GB),
    maxConnections: 8,
    speedLimitBps: 0,
    etag: '"docker-win"',
    lastModified: null,
    headers: {},
    referer: null,
    resumable: true,
    checksumSha256: null,
    errorCode: null,
    errorMessage: null,
    priority: 0,
    createdAt: now - 2 * HOUR,
    updatedAt: now - 75 * 60_000,
    completedAt: null,
    speedBps: 0,
    etaSeconds: null,
    activeConnections: 0,
    segments: [],
  },
  {
    id: 'mock-6',
    protocol: 'http',
    status: 'completed',
    url: 'https://assets.example.com/creative-cloud-pack.zip',
    resolvedUrl: null,
    filename: 'Adobe-Creative-Cloud-Pack.zip',
    saveDir: 'C:\\Users\\Demo\\Downloads\\Archives',
    tempPath: null,
    totalBytes: 740 * MB,
    downloadedBytes: 740 * MB,
    maxConnections: 8,
    speedLimitBps: 0,
    etag: '"cc-zip"',
    lastModified: null,
    headers: {},
    referer: null,
    resumable: true,
    checksumSha256: '7e21b8c4f1d3e5a9b0c2d4e6f8a0b2c4d6e8f0a2b4c6d8e0f2a4b6c8d0e2f4a6',
    errorCode: null,
    errorMessage: null,
    priority: 0,
    createdAt: now - DAY - 3 * HOUR,
    updatedAt: now - DAY,
    completedAt: now - DAY,
    speedBps: 0,
    etaSeconds: null,
    activeConnections: 0,
    segments: [],
  },
];

let extensions: InstalledExtension[] = [
  {
    manifest: {
      id: 'veloce.github-release',
      name: 'GitHub Release 资源解析器',
      version: '1.0.0',
      description: '自动解析 GitHub 仓库最新 Release 的安装包资产列表与源码包。',
      entry: 'index.js',
      urlPatterns: ['https://github.com/*/*'],
      textPatterns: [],
      permissions: { hosts: ['api.github.com', 'github.com'], vault: ['github'], storage: false },
    },
    installDir: './data/extensions/veloce.github-release',
    enabled: true,
    installedAt: now - 2 * DAY,
    updatedAt: now - 2 * DAY,
  },
  {
    manifest: {
      id: 'veloce.share-demo',
      name: '分享文本与提取码示例',
      version: '1.0.0',
      description: '识别分享口令并自动提取 4~8 位提取码。',
      entry: 'index.js',
      urlPatterns: [],
      textPatterns: ['*veloce-demo-share*'],
      permissions: { hosts: [], vault: [], storage: true },
    },
    installDir: './data/extensions/veloce.share-demo',
    enabled: true,
    installedAt: now - DAY,
    updatedAt: now - DAY,
  },
];

let vaultAccounts: VaultAccountSummary[] = [
  {
    id: 'vault-1',
    siteKey: 'github',
    displayName: 'GitHub 个人 Token',
    domain: 'github.com',
    authType: 'token',
    isPrimary: true,
    hasCookies: false,
    hasToken: true,
    headerCount: 0,
    createdAt: now - 2 * DAY,
    updatedAt: now - 2 * DAY,
  },
];

let mockPrefs: Preferences | null = null;
const listeners = new Set<(snap: GlobalSnapshot) => void>();
let tickerStarted = false;

function startPreviewTicker() {
  if (tickerStarted || typeof window === 'undefined') return;
  tickerStarted = true;
  window.setInterval(() => {
    if (listeners.size === 0) return;
    let changed = false;
    tasks = tasks.map((t) => {
      if (t.status !== 'running' || !t.totalBytes) return t;
      changed = true;
      const base = t.id === 'mock-1' ? 18.2 * MB : t.id === 'mock-2' ? 12.4 * MB : 9.0 * MB;
      const delta = (Math.random() - 0.5) * 1.4 * MB;
      const nextSpeed = Math.max(2 * MB, Math.round(base + delta));
      const nextDl = t.downloadedBytes + Math.round(nextSpeed * 0.28);
      // Gently loop before 96% so live demo stays active in preview
      const cappedDl = nextDl >= t.totalBytes * 0.96 ? Math.round(t.totalBytes * 0.35) : nextDl;
      const eta = Math.max(1, Math.round((t.totalBytes - cappedDl) / nextSpeed));
      const ratio = cappedDl / t.totalBytes;
      return {
        ...t,
        downloadedBytes: cappedDl,
        speedBps: nextSpeed,
        etaSeconds: eta,
        segments: t.segments.length > 0 ? makeSegments(t.totalBytes, t.segments.length, ratio) : [],
      };
    });
    if (changed) emit();
  }, 1200);
}

function emit() {
  const snap = mockStore.getSnapshot();
  listeners.forEach((cb) => cb(snap));
}

export const mockStore = {
  getPrefs(defaults: Preferences): Preferences {
    if (!mockPrefs) {
      mockPrefs = {
        ...defaults,
        defaultDownloadDir: 'C:\\Users\\Demo\\Downloads',
        api: { ...defaults.api, token: 'preview-demo-token-123456' },
      };
    }
    return mockPrefs;
  },

  updatePrefs(next: Preferences): Preferences {
    mockPrefs = next;
    emit();
    return mockPrefs;
  },

  getSnapshot(): GlobalSnapshot {
    const activeCount = tasks.filter((t) =>
      ['running', 'probing', 'merging'].includes(t.status)
    ).length;
    const queuedCount = tasks.filter((t) => t.status === 'queued').length;
    const completedCount = tasks.filter((t) => t.status === 'completed').length;
    const failedCount = tasks.filter((t) => t.status === 'failed').length;
    const pausedCount = tasks.filter((t) => t.status === 'paused').length;
    const totalDownloadBps = tasks.reduce(
      (acc, t) => acc + (t.status === 'running' ? t.speedBps : 0),
      0
    );

    return {
      tasks: tasks.map((t) => ({ ...t })),
      totalDownloadBps,
      speedHistoryBps: Array.from({ length: 60 }, (_, i) =>
        totalDownloadBps > 0 ? Math.round(totalDownloadBps * (0.65 + Math.sin(i * 0.35) * 0.25)) : 0
      ),
      activeCount,
      queuedCount,
      completedCount,
      failedCount,
      pausedCount,
      effectiveGlobalLimitBps: mockPrefs?.globalSpeedLimitBps ?? 0,
      activeScheduleName: null,
    };
  },

  subscribe(cb: (snap: GlobalSnapshot) => void): () => void {
    listeners.add(cb);
    startPreviewTicker();
    return () => listeners.delete(cb);
  },

  createTask(req: CreateTaskRequest) {
    const id = `mock-${Date.now()}`;
    const rawName = req.filename?.trim() || req.url.split('/').pop()?.split('?')[0] || 'download.bin';
    tasks = [
      {
        id,
        protocol: req.protocol ?? 'http',
        status: 'running',
        url: req.url,
        resolvedUrl: null,
        filename: rawName,
        saveDir: req.saveDir || 'C:\\Users\\Demo\\Downloads',
        tempPath: null,
        totalBytes: 240 * MB,
        downloadedBytes: 24 * MB,
        maxConnections: req.maxConnections ?? 8,
        speedLimitBps: req.speedLimitBps ?? 0,
        etag: null,
        lastModified: null,
        headers: req.headers ?? {},
        referer: req.referer ?? null,
        resumable: true,
        checksumSha256: null,
        errorCode: null,
        errorMessage: null,
        priority: 0,
        createdAt: Date.now(),
        updatedAt: Date.now(),
        completedAt: null,
        speedBps: Math.round(8.6 * MB),
        etaSeconds: 25,
        activeConnections: 4,
        segments: makeSegments(240 * MB, 4, 0.1),
      },
      ...tasks,
    ];
    emit();
  },

  pauseTask(taskId: string) {
    tasks = tasks.map((t) =>
      t.id === taskId ? { ...t, status: 'paused', speedBps: 0, etaSeconds: null, activeConnections: 0 } : t
    );
    emit();
  },

  resumeTask(taskId: string) {
    tasks = tasks.map((t) =>
      t.id === taskId
        ? {
            ...t,
            status: 'running',
            speedBps: Math.round(9.4 * MB),
            etaSeconds: t.totalBytes
              ? Math.max(1, Math.round((t.totalBytes - t.downloadedBytes) / (9.4 * MB)))
              : null,
            activeConnections: 4,
          }
        : t
    );
    emit();
  },

  pauseAll() {
    tasks = tasks.map((t) =>
      ['running', 'queued', 'probing'].includes(t.status)
        ? { ...t, status: 'paused', speedBps: 0, etaSeconds: null, activeConnections: 0 }
        : t
    );
    emit();
  },

  resumeAll() {
    tasks = tasks.map((t) =>
      t.status === 'paused'
        ? {
            ...t,
            status: 'running',
            speedBps: Math.round(10.5 * MB),
            etaSeconds: t.totalBytes
              ? Math.max(1, Math.round((t.totalBytes - t.downloadedBytes) / (10.5 * MB)))
              : null,
            activeConnections: 4,
          }
        : t
    );
    emit();
  },

  deleteTask(taskId: string) {
    tasks = tasks.filter((t) => t.id !== taskId);
    emit();
  },

  listExtensions(): InstalledExtension[] {
    return [...extensions];
  },

  setExtensionEnabled(id: string, enabled: boolean) {
    extensions = extensions.map((e) => (e.manifest.id === id ? { ...e, enabled } : e));
  },

  uninstallExtension(id: string) {
    extensions = extensions.filter((e) => e.manifest.id !== id);
  },

  listVaultAccounts(): VaultAccountSummary[] {
    return [...vaultAccounts];
  },

  deleteVaultAccount(id: string) {
    vaultAccounts = vaultAccounts.filter((v) => v.id !== id);
  },
};
