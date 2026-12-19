import { categorizeResource, extractFilenameFromUrl, extractRootDomain, matchGlob } from './utils.js';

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

let cachedPort = null;
let lastAltClickAt = 0;
const tabResources = new Map(); // tabId -> Map<url, resource>

async function loadConfig() {
  const stored = await chrome.storage.local.get('config');
  return { ...DEFAULT_CONFIG, ...(stored.config || {}) };
}

async function saveConfig(next) {
  const merged = { ...DEFAULT_CONFIG, ...next };
  await chrome.storage.local.set({ config: merged });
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

async function probePort(port) {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), 300);
  try {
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
    if (base) opts.filename = base;
  }
  try {
    await chrome.downloads.download(opts);
  } catch (err) {
    console.warn('[Veloce Connect] Failed to return download to browser:', err);
  }
}

async function sendHandoffToVeloce(port, cfg, payload) {
  const resp = await fetch(`http://127.0.0.1:${port}/api/v1/extension/handoff`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      'X-Veloce-Token': cfg.token || '',
    },
    body: JSON.stringify(payload),
  });
  if (!resp.ok) {
    throw new Error(`HTTP ${resp.status}`);
  }
  return resp.json();
}

// Intercept browser downloads
chrome.downloads.onCreated.addListener(async (item) => {
  // Never intercept our own returned downloads
  if (item.byExtensionId === chrome.runtime.id) return;

  const targetUrl = item.finalUrl || item.url;
  if (!targetUrl || (!targetUrl.startsWith('http://') && !targetUrl.startsWith('https://'))) {
    return;
  }

  const cfg = await loadConfig();
  if (!cfg.enabled || !cfg.interceptDownloads || !cfg.token) return;

  // Alt+Click bypass
  if (Date.now() - lastAltClickAt < ALT_CLICK_WINDOW_MS) {
    lastAltClickAt = 0;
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

  // Check 5-minute root-domain cooldown
  const cooldowns = await loadCooldowns();
  if (rootDomain && cooldowns[rootDomain] && cooldowns[rootDomain] > Date.now()) {
    return;
  }

  // Site Glob rule
  const ruleAction = evalSiteRule(targetHost, cfg.siteRules);
  if (ruleAction === 'skip') return;

  // Minimum size filter (unless site rule explicitly forces intercept)
  if (ruleAction !== 'intercept' && cfg.minSizeMB > 0 && item.totalBytes > 0) {
    if (item.totalBytes < cfg.minSizeMB * 1024 * 1024) return;
  }

  // Check Veloce desktop availability; if offline, leave browser download untouched
  const port = await discoverVeloce(cfg.basePort);
  if (!port) return;

  // Cancel & erase browser native download immediately before handing off
  try {
    await chrome.downloads.cancel(item.id);
    await chrome.downloads.erase({ id: item.id });
  } catch {
    // Download may have already finished
  }

  const filenameHint = item.filename
    ? item.filename.split(/[\\/]/).pop()
    : extractFilenameFromUrl(targetUrl);
  const cookie = cfg.forwardCookies ? await collectCookiesHeader(targetUrl) : '';

  try {
    const result = await sendHandoffToVeloce(port, cfg, {
      url: targetUrl,
      filenameHint,
      referer: item.referrer || null,
      cookie: cookie || null,
      userAgent: navigator.userAgent,
      pageUrl: item.referrer || null,
      fileSize: item.totalBytes > 0 ? item.totalBytes : null,
      mimeType: item.mime || null,
    });

    if (result && result.action === 'returned_to_browser') {
      await setDomainCooldown(rootDomain, result.cooldownSeconds || 300);
      await resumeBrowserDownload(targetUrl, filenameHint);
    }
  } catch (err) {
    console.warn('[Veloce Connect] Handoff failed, returning to browser:', err);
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
  const cfg = await loadConfig();
  const port = await discoverVeloce(cfg.basePort);
  if (!port || !cfg.token) return;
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
        const cfg = await loadConfig();
        const port = await discoverVeloce(cfg.basePort);
        const cooldowns = await loadCooldowns();
        const [activeTab] = await chrome.tabs.query({ active: true, currentWindow: true });
        const rootDomain = activeTab?.url ? extractRootDomain(activeTab.url) : '';
        const cooldownUntil = rootDomain && cooldowns[rootDomain] ? cooldowns[rootDomain] : 0;

        let snapshot = null;
        if (port && cfg.token) {
          try {
            const resp = await fetch(`http://127.0.0.1:${port}/api/v1/tasks`, {
              headers: { 'X-Veloce-Token': cfg.token },
            });
            if (resp.ok) snapshot = await resp.json();
          } catch {
            snapshot = null;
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
        const cfg = await loadConfig();
        const port = await discoverVeloce(cfg.basePort);
        if (!port || !cfg.token) {
          sendResponse({ ok: false, error: '未连接到 Veloce 或未填写 API Token' });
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
        const cfg = await loadConfig();
        const port = await discoverVeloce(cfg.basePort);
        if (!port || !cfg.token) {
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
