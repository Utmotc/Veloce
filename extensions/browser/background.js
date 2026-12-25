import {
  categorizeResource,
  extractFilenameFromUrl,
  extractRootDomain,
  isOpaqueSegment,
  matchGlob,
  resolveDownloadFilenameHint,
} from './utils.js';

const DEFAULT_CONFIG = {
  enabled: true,
  interceptDownloads: true,
  sniffMedia: true,
  forwardCookies: true,
  basePort: 17890,
  token: '',
  minSizeMB: 0,
  siteRules: [], // [{ pattern: '*.example.com', action: 'skip' | 'intercept' }]
};

const PORT_SPAN = 10;
const MAX_TAB_RESOURCES = 150;
const ALT_CLICK_WINDOW_MS = 1800;
const RETURNED_BYPASS_TTL_MS = 120 * 1000;

let cachedPort = null;
let cachedConfig = null;
let lastAltClickAt = 0;
const tabResources = new Map(); // tabId -> Map<url, resource>
const inFlightBypassUrls = new Map(); // url -> expiresAtMs
const returnedDownloadIds = new Set(); // download item IDs started by resumeBrowserDownload

async function loadConfig() {
  if (cachedConfig) return cachedConfig;
  const stored = await chrome.storage.local.get('config');
  cachedConfig = { ...DEFAULT_CONFIG, ...(stored.config || {}) };
  return cachedConfig;
}

async function saveConfig(next) {
  const merged = { ...DEFAULT_CONFIG, ...next };
  await chrome.storage.local.set({ config: merged });
  cachedConfig = merged;
  cachedPort = null;
  return merged;
}

async function loadCooldowns() {
  const stored = await chrome.storage.local.get('cooldowns');
  const raw = stored.cooldowns || {};
  const now = Date.now();
  const pruned = {};
  for (const [domain, until] of Object.entries(raw)) {
    if (until > now) pruned[domain] = until;
  }
  return pruned;
}

async function setDomainCooldown(domain, seconds = 300) {
  if (!domain) return;
  const cooldowns = await loadCooldowns();
  cooldowns[domain] = Date.now() + seconds * 1000;
  await chrome.storage.local.set({ cooldowns });
}

async function clearDomainCooldown(domain) {
  const cooldowns = await loadCooldowns();
  delete cooldowns[domain];
  await chrome.storage.local.set({ cooldowns });
}

function pruneBypassMap(raw) {
  const now = Date.now();
  const pruned = {};
  for (const [u, until] of Object.entries(raw || {})) {
    if (until > now) pruned[u] = until;
  }
  return pruned;
}

function hasInFlightBypass(urls) {
  const now = Date.now();
  for (const [u, until] of inFlightBypassUrls.entries()) {
    if (until <= now) inFlightBypassUrls.delete(u);
  }
  for (const u of urls) {
    if (u && inFlightBypassUrls.has(u) && inFlightBypassUrls.get(u) > now) {
      return true;
    }
  }
  return false;
}

async function markBypassUrls(urls, ttlMs = RETURNED_BYPASS_TTL_MS) {
  const expiresAt = Date.now() + ttlMs;
  const stored = await chrome.storage.local.get('bypassUrls');
  const next = pruneBypassMap(stored.bypassUrls);
  for (const u of urls) {
    if (u && typeof u === 'string') {
      inFlightBypassUrls.set(u, expiresAt);
      next[u] = expiresAt;
    }
  }
  await chrome.storage.local.set({ bypassUrls: next });
}

async function isBypassedUrl(urls) {
  if (hasInFlightBypass(urls)) return true;
  const stored = await chrome.storage.local.get('bypassUrls');
  const active = pruneBypassMap(stored.bypassUrls);
  if (Object.keys(active).length !== Object.keys(stored.bypassUrls || {}).length) {
    await chrome.storage.local.set({ bypassUrls: active });
  }
  for (const u of urls) {
    if (u && active[u]) return true;
  }
  return false;
}

const EXT_HEADERS = { 'X-Veloce-Extension': '1' };

async function probePort(port) {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), 1200);
  try {
    // Simple GET avoids CORS preflight blocking on older/strict loopback policies.
    const resp = await fetch(`http://127.0.0.1:${port}/api/v1/health`, {
      signal: ctrl.signal,
    });
    if (!resp.ok) return false;
    const data = await resp.json();
    return Boolean(data && data.ok && data.name === 'Veloce');
  } catch {
    return false;
  } finally {
    clearTimeout(timer);
  }
}

async function discoverVeloce(basePort) {
  if (cachedPort && (await probePort(cachedPort))) {
    return cachedPort;
  }
  cachedPort = null;
  for (let i = 0; i < PORT_SPAN; i++) {
    const port = basePort + i;
    if (await probePort(port)) {
      cachedPort = port;
      return port;
    }
  }
  return null;
}

function evalSiteRule(hostname, rules) {
  for (const rule of rules || []) {
    if (rule && rule.pattern && matchGlob(hostname, rule.pattern)) {
      return rule.action; // 'skip' | 'intercept'
    }
  }
  return null;
}

async function collectCookiesHeader(url) {
  try {
    const cookies = await chrome.cookies.getAll({ url });
    if (!cookies || cookies.length === 0) return '';
    return cookies.map((c) => `${c.name}=${c.value}`).join('; ');
  } catch {
    return '';
  }
}

async function resumeBrowserDownload(url, filename) {
  const opts = { url };
  if (filename) {
    const base = filename.split(/[\\/]/).pop();
    if (base && !isOpaqueSegment(base)) opts.filename = base;
  }
  try {
    const downloadId = await chrome.downloads.download(opts);
    if (typeof downloadId === 'number') {
      returnedDownloadIds.add(downloadId);
      setTimeout(() => returnedDownloadIds.delete(downloadId), RETURNED_BYPASS_TTL_MS);
    }
  } catch (err) {
    console.warn('[Veloce Connect] Failed to return download to browser:', err);
  }
}

async function autoPairWithVeloce(port, cfg) {
  try {
    // First try simple GET (no custom header -> no OPTIONS preflight needed on older desktop builds).
    let resp = await fetch(`http://127.0.0.1:${port}/api/v1/extension/pair`, {
      mode: 'cors',
    });
    if (resp.status === 403) {
      // Fallback with explicit extension header if Chromium omitted Origin on GET.
      resp = await fetch(`http://127.0.0.1:${port}/api/v1/extension/pair`, {
        method: 'GET',
        headers: EXT_HEADERS,
        mode: 'cors',
      });
    }
    if (!resp.ok) return cfg;
    const data = await resp.json();
    if (data && data.ok && data.token) {
      return saveConfig({ ...cfg, token: data.token });
    }
  } catch {
    // ignore pairing error
  }
  return cfg;
}

async function pingDesktopHeartbeat() {
  try {
    let cfg = await loadConfig();
    if (!cfg.enabled) return;
    const port = await discoverVeloce(cfg.basePort);
    if (!port) return;
    if (!cfg.token) {
      cfg = await autoPairWithVeloce(port, cfg);
    }
    if (cfg.token) {
      await fetch(`http://127.0.0.1:${port}/api/v1/tasks`, {
        headers: { 'X-Veloce-Token': cfg.token },
      }).catch(() => {});
    }
  } catch {
    // ignore offline desktop
  }
}

if (typeof chrome !== 'undefined' && chrome.alarms) {
  chrome.alarms.create('veloce-heartbeat', { periodInMinutes: 0.5 });
  chrome.alarms.onAlarm.addListener((alarm) => {
    if (alarm.name === 'veloce-heartbeat') {
      void pingDesktopHeartbeat();
    }
  });
}
if (typeof chrome !== 'undefined' && chrome.runtime?.onStartup) {
  chrome.runtime.onStartup.addListener(() => {
    void pingDesktopHeartbeat();
  });
}
void pingDesktopHeartbeat();

async function ensurePairedConfig(port, cfg) {
  if (cfg.token) return cfg;
  return autoPairWithVeloce(port, cfg);
}

async function sendHandoffToVeloce(port, cfg, payload) {
  let activeCfg = await ensurePairedConfig(port, cfg);
  const doPost = (tok) =>
    fetch(`http://127.0.0.1:${port}/api/v1/extension/handoff`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'X-Veloce-Token': tok || '',
        'X-Veloce-Extension': '1',
      },
      body: JSON.stringify(payload),
    });
  let resp = await doPost(activeCfg.token);
  if (resp.status === 401) {
    activeCfg = await autoPairWithVeloce(port, activeCfg);
    if (activeCfg.token) {
      resp = await doPost(activeCfg.token);
    }
  }
  if (!resp.ok) {
    throw new Error(`HTTP ${resp.status}`);
  }
  return resp.json();
}

// Intercept browser downloads
chrome.downloads.onCreated.addListener(async (item) => {
  // Never intercept our own returned downloads
  if (item.byExtensionId === chrome.runtime.id) return;
  if (returnedDownloadIds.has(item.id)) return;

  const targetUrl = item.finalUrl || item.url;
  if (!targetUrl || (!targetUrl.startsWith('http://') && !targetUrl.startsWith('https://'))) {
    return;
  }

  const candidateUrls = [targetUrl, item.url].filter(Boolean);
  if (hasInFlightBypass(candidateUrls)) return;

  // Fast-path pause BEFORE any async work so small/fast downloads cannot race ahead of takeover
  const resumeNative = () => {
    chrome.downloads.resume(item.id).catch(() => {});
  };
  let pausedForCheck = false;
  if (!cachedConfig || (cachedConfig.enabled && cachedConfig.interceptDownloads)) {
    pausedForCheck = true;
    chrome.downloads.pause(item.id).catch(() => {});
  }

  if (await isBypassedUrl(candidateUrls)) {
    if (pausedForCheck) resumeNative();
    return;
  }

  let cfg = await loadConfig();
  if (!cfg.enabled || !cfg.interceptDownloads) {
    if (pausedForCheck) resumeNative();
    return;
  }

  // Alt+Click bypass
  if (Date.now() - lastAltClickAt < ALT_CLICK_WINDOW_MS) {
    lastAltClickAt = 0;
    if (pausedForCheck) resumeNative();
    return;
  }

  const pageUrl = item.referrer || targetUrl;
  const rootDomain = extractRootDomain(pageUrl) || extractRootDomain(targetUrl);
  const targetHost = (() => {
    try {
      return new URL(pageUrl).hostname;
    } catch {
      return '';
    }
  })();
  const downloadHost = (() => {
    try {
      return new URL(targetUrl).hostname;
    } catch {
      return '';
    }
  })();

  // Check 5-minute cooldown (set when user explicitly returned download to browser)
  const cooldowns = await loadCooldowns();
  const isCoolingDown =
    (rootDomain && cooldowns[rootDomain] && cooldowns[rootDomain] > Date.now()) ||
    (downloadHost && cooldowns[downloadHost] && cooldowns[downloadHost] > Date.now());
  if (isCoolingDown) {
    if (pausedForCheck) resumeNative();
    return;
  }

  // Site Glob rule
  const ruleAction = evalSiteRule(targetHost, cfg.siteRules);
  if (ruleAction === 'skip') {
    if (pausedForCheck) resumeNative();
    return;
  }

  // Minimum size filter (unless site rule explicitly forces intercept)
  if (ruleAction !== 'intercept' && cfg.minSizeMB > 0 && item.totalBytes > 0) {
    if (item.totalBytes < cfg.minSizeMB * 1024 * 1024) {
      if (pausedForCheck) resumeNative();
      return;
    }
  }

  // Check Veloce desktop availability; if offline, resume native browser download seamlessly
  const port = await discoverVeloce(cfg.basePort);
  if (!port) {
    if (pausedForCheck) resumeNative();
    return;
  }
  cfg = await ensurePairedConfig(port, cfg);
  if (!cfg.token) {
    if (pausedForCheck) resumeNative();
    return;
  }

  // Cancel & erase browser native download immediately before handing off
  try {
    await chrome.downloads.cancel(item.id);
    await chrome.downloads.erase({ id: item.id });
  } catch {
    // Download may have already finished
  }

  const filenameHint = resolveDownloadFilenameHint(item);
  const cookie = cfg.forwardCookies ? await collectCookiesHeader(targetUrl) : '';

  try {
    const result = await sendHandoffToVeloce(port, cfg, {
      url: targetUrl,
      filenameHint: filenameHint || null,
      referer: item.referrer || null,
      cookie: cookie || null,
      userAgent: navigator.userAgent,
      pageUrl: item.referrer || null,
      fileSize: item.totalBytes > 0 ? item.totalBytes : null,
      mimeType: item.mime || null,
    });

    if (result && result.action === 'returned_to_browser') {
      if (typeof result.cooldownSeconds === 'number' && result.cooldownSeconds > 0) {
        await setDomainCooldown(rootDomain, result.cooldownSeconds);
        // If download redirected to a different CDN/storage host (e.g. itch.io -> r2.cloudflarestorage.com),
        // also cool down that specific host so the browser download won't be re-intercepted.
        if (downloadHost && extractRootDomain(targetUrl) !== rootDomain) {
          await setDomainCooldown(downloadHost, result.cooldownSeconds);
        }
      }
      await markBypassUrls(candidateUrls);
      await resumeBrowserDownload(targetUrl, filenameHint);
    } else if (result && result.action === 'cancelled') {
      if (typeof result.cooldownSeconds === 'number' && result.cooldownSeconds > 0) {
        await setDomainCooldown(rootDomain, result.cooldownSeconds);
        if (downloadHost && extractRootDomain(targetUrl) !== rootDomain) {
          await setDomainCooldown(downloadHost, result.cooldownSeconds);
        }
      }
      // Explicitly cancelled: do NOT call resumeBrowserDownload
    }
  } catch (err) {
    console.warn('[Veloce Connect] Handoff failed, returning to browser:', err);
    await markBypassUrls(candidateUrls);
    await resumeBrowserDownload(targetUrl, filenameHint);
  }
});

// Passive media & file sniffer
chrome.webRequest.onHeadersReceived.addListener(
  (details) => {
    if (details.tabId < 0) return;
    if (details.statusCode < 200 || details.statusCode >= 400) return;

    const url = details.url;
    if (!url.startsWith('http://') && !url.startsWith('https://')) return;

    let mimeType = '';
    let sizeBytes = 0;
    for (const h of details.responseHeaders || []) {
      const name = (h.name || '').toLowerCase();
      if (name === 'content-type') mimeType = h.value || '';
      else if (name === 'content-length') sizeBytes = parseInt(h.value || '0', 10) || 0;
    }

    const category = categorizeResource(url, mimeType);
    if (!category) return;
    // Skip tiny tracking pixels
    if (category === 'image' && sizeBytes > 0 && sizeBytes < 8192) return;

    let store = tabResources.get(details.tabId);
    if (!store) {
      store = new Map();
      tabResources.set(details.tabId, store);
    }
    if (store.size >= MAX_TAB_RESOURCES && !store.has(url)) return;

    store.set(url, {
      url,
      filename: extractFilenameFromUrl(url),
      category,
      mimeType: mimeType.split(';')[0].trim(),
      sizeBytes,
      detectedAt: Date.now(),
    });
  },
  { urls: ['<all_urls>'] },
  ['responseHeaders']
);

chrome.tabs.onRemoved.addListener((tabId) => tabResources.delete(tabId));
chrome.tabs.onUpdated.addListener((tabId, changeInfo) => {
  if (changeInfo.status === 'loading' && changeInfo.url) {
    tabResources.delete(tabId);
  }
});

// Context menu
chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({
    id: 'veloce-download',
    title: '使用 Veloce 下载',
    contexts: ['link', 'image', 'video', 'audio'],
  });
});

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  if (info.menuItemId !== 'veloce-download') return;
  const targetUrl = info.linkUrl || info.srcUrl;
  if (!targetUrl) return;
  let cfg = await loadConfig();
  const port = await discoverVeloce(cfg.basePort);
  if (!port) return;
  cfg = await ensurePairedConfig(port, cfg);
  if (!cfg.token) return;
  const cookie = cfg.forwardCookies ? await collectCookiesHeader(targetUrl) : '';
  await sendHandoffToVeloce(port, cfg, {
    url: targetUrl,
    filenameHint: extractFilenameFromUrl(targetUrl),
    referer: tab?.url || null,
    cookie: cookie || null,
    userAgent: navigator.userAgent,
    pageUrl: tab?.url || null,
    forceConfirm: true,
  }).catch(() => {});
});

// Messages from content script & popup
chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  (async () => {
    switch (msg?.type) {
      case 'altClick': {
        lastAltClickAt = Date.now();
        sendResponse({ ok: true });
        break;
      }
      case 'getState': {
        let cfg = await loadConfig();
        const port = await discoverVeloce(cfg.basePort);
        const cooldowns = await loadCooldowns();
        const [activeTab] = await chrome.tabs.query({ active: true, currentWindow: true });
        const rootDomain = activeTab?.url ? extractRootDomain(activeTab.url) : '';
        const cooldownUntil = rootDomain && cooldowns[rootDomain] ? cooldowns[rootDomain] : 0;

        let snapshot = null;
        if (port) {
          cfg = await ensurePairedConfig(port, cfg);
          if (cfg.token) {
            try {
              let resp = await fetch(`http://127.0.0.1:${port}/api/v1/tasks`, {
                headers: { 'X-Veloce-Token': cfg.token, ...EXT_HEADERS },
              });
              if (resp.status === 401) {
                cfg = await autoPairWithVeloce(port, cfg);
                resp = await fetch(`http://127.0.0.1:${port}/api/v1/tasks`, {
                  headers: { 'X-Veloce-Token': cfg.token, ...EXT_HEADERS },
                });
              }
              if (resp.ok) snapshot = await resp.json();
            } catch {
              snapshot = null;
            }
          }
        }

        const sniffed = activeTab?.id && tabResources.has(activeTab.id)
          ? Array.from(tabResources.get(activeTab.id).values()).reverse()
          : [];

        sendResponse({
          config: cfg,
          port,
          connected: Boolean(port && snapshot),
          authError: Boolean(port && cfg.token && !snapshot),
          snapshot,
          activeTabUrl: activeTab?.url || '',
          rootDomain,
          cooldownUntil,
          resources: sniffed,
        });
        break;
      }
      case 'updateConfig': {
        const updated = await saveConfig(msg.config || {});
        sendResponse({ ok: true, config: updated });
        break;
      }
      case 'clearCooldown': {
        await clearDomainCooldown(msg.domain);
        sendResponse({ ok: true });
        break;
      }
      case 'sendToVeloce': {
        let cfg = await loadConfig();
        const port = await discoverVeloce(cfg.basePort);
        if (!port) {
          sendResponse({ ok: false, error: '未检测到运行中的 Veloce 桌面端' });
          break;
        }
        cfg = await ensurePairedConfig(port, cfg);
        if (!cfg.token) {
          sendResponse({ ok: false, error: '自动配对失败，请确认 Veloce 已启动' });
          break;
        }
        const cookie = cfg.forwardCookies ? await collectCookiesHeader(msg.url) : '';
        try {
          const res = await sendHandoffToVeloce(port, cfg, {
            url: msg.url,
            filenameHint: msg.filename || extractFilenameFromUrl(msg.url),
            referer: msg.referer || null,
            cookie: cookie || null,
            userAgent: navigator.userAgent,
            pageUrl: msg.referer || null,
            forceConfirm: true,
          });
          sendResponse({ ok: true, result: res });
        } catch (err) {
          sendResponse({ ok: false, error: String(err) });
        }
        break;
      }
      case 'taskControl': {
        let cfg = await loadConfig();
        const port = await discoverVeloce(cfg.basePort);
        if (!port) {
          sendResponse({ ok: false });
          break;
        }
        cfg = await ensurePairedConfig(port, cfg);
        if (!cfg.token) {
          sendResponse({ ok: false });
          break;
        }
        try {
          const resp = await fetch(
            `http://127.0.0.1:${port}/api/v1/tasks/${encodeURIComponent(msg.taskId)}/${msg.action}`,
            { method: 'POST', headers: { 'X-Veloce-Token': cfg.token } }
          );
          sendResponse({ ok: resp.ok });
        } catch {
          sendResponse({ ok: false });
        }
        break;
      }
      default:
        sendResponse({ ok: false });
    }
  })();
  return true;
});
