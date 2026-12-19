import { formatBytes, formatCooldown, formatSpeed } from './utils.js';

let currentState = null;
let activeCat = 'all';
let cooldownTimer = null;

const el = (id) => document.getElementById(id);

const catLabels = {
  all: '全部',
  video: '视频',
  audio: '音频',
  image: '图片',
  archive: '压缩包',
  program: '程序',
  document: '文档',
};

function switchTab(name) {
  document.querySelectorAll('.tab').forEach((btn) => {
    btn.classList.toggle('active', btn.dataset.tab === name);
  });
  el('tabTasks').classList.toggle('hidden', name !== 'tasks');
  el('tabSniffer').classList.toggle('hidden', name !== 'sniffer');
  el('tabSettings').classList.toggle('hidden', name !== 'settings');
}

document.querySelectorAll('.tab').forEach((btn) => {
  btn.addEventListener('click', () => switchTab(btn.dataset.tab));
});

function renderCooldown() {
  const banner = el('cooldownBanner');
  if (!currentState?.cooldownUntil || currentState.cooldownUntil <= Date.now()) {
    banner.classList.add('hidden');
    return;
  }
  banner.classList.remove('hidden');
  const rem = currentState.cooldownUntil - Date.now();
  el('cooldownText').textContent = `${currentState.rootDomain} 还有 ${formatCooldown(rem)} 恢复捕获`;
}

function renderTasks() {
  const container = el('tabTasks');
  if (!currentState?.connected) {
    container.innerHTML = `<div class="empty">${
      currentState?.authError
        ? 'API Token 不匹配，请在「连接与规则」中重新粘贴。'
        : '未检测到运行中的 Veloce 桌面端。<br/>离线期间浏览器下载不受任何影响。'
    }</div>`;
    return;
  }
  const tasks = currentState.snapshot?.tasks || [];
  if (tasks.length === 0) {
    container.innerHTML = `<div class="empty">当前没有下载任务</div>`;
    return;
  }
  container.innerHTML = tasks
    .slice(0, 12)
    .map((t) => {
      const pct = t.totalBytes ? Math.min(100, (t.downloadedBytes / t.totalBytes) * 100) : 0;
      const canPause = ['running', 'queued', 'probing'].includes(t.status);
      const canResume = t.status === 'paused' || t.status === 'failed';
      return `
        <div class="card">
          <div class="card-top">
            <span class="card-name" title="${t.filename}">${t.filename}</span>
            ${canPause ? `<button class="btn-mini" data-ctrl="pause" data-id="${t.id}">暂停</button>` : ''}
            ${canResume ? `<button class="btn-mini" data-ctrl="resume" data-id="${t.id}">继续</button>` : ''}
          </div>
          <div class="bar"><div style="width:${pct.toFixed(1)}%"></div></div>
          <div class="card-meta">
            <span>${formatBytes(t.downloadedBytes)} / ${formatBytes(t.totalBytes)}</span>
            <span>${t.status === 'running' ? formatSpeed(t.speedBps) : t.status}</span>
          </div>
        </div>
      `;
    })
    .join('');

  container.querySelectorAll('[data-ctrl]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      await chrome.runtime.sendMessage({
        type: 'taskControl',
        taskId: btn.dataset.id,
        action: btn.dataset.ctrl,
      });
      refreshState();
    });
  });
}

function renderSniffer() {
  const resources = currentState?.resources || [];
  el('sniffCount').textContent = resources.length > 0 ? `(${resources.length})` : '';

  const catBar = el('catBar');
  catBar.innerHTML = Object.entries(catLabels)
    .map(
      ([k, label]) =>
        `<button class="cat-pill ${activeCat === k ? 'active' : ''}" data-cat="${k}">${label}</button>`
    )
    .join('');
  catBar.querySelectorAll('[data-cat]').forEach((btn) => {
    btn.addEventListener('click', () => {
      activeCat = btn.dataset.cat;
      renderSniffer();
    });
  });

  const filtered =
    activeCat === 'all' ? resources : resources.filter((r) => r.category === activeCat);
  const list = el('sniffList');
  if (filtered.length === 0) {
    list.innerHTML = `<div class="empty">当前页面尚未嗅探到${catLabels[activeCat]}资源</div>`;
    return;
  }

  list.innerHTML = filtered
    .slice(0, 40)
    .map(
      (r, idx) => `
      <div class="card">
        <div class="card-top">
          ${r.category === 'image' ? `<img class="thumb" src="${r.url}" alt="" />` : ''}
          <div style="flex:1;min-width:0;">
            <div class="card-name" title="${r.url}">${r.filename}</div>
            <div class="card-meta">
              <span>${catLabels[r.category] || r.category} · ${formatBytes(r.sizeBytes)}</span>
              <span>${r.mimeType || ''}</span>
            </div>
          </div>
          <button class="btn-mini" data-send="${idx}">下载</button>
        </div>
      </div>
    `
    )
    .join('');

  list.querySelectorAll('[data-send]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const item = filtered[parseInt(btn.dataset.send, 10)];
      if (!item) return;
      btn.textContent = '已发送';
      await chrome.runtime.sendMessage({
        type: 'sendToVeloce',
        url: item.url,
        filename: item.filename,
        referer: currentState?.activeTabUrl || null,
      });
    });
  });
}

function hydrateSettings(cfg) {
  el('tokenInput').value = cfg.token || '';
  el('portInput').value = cfg.basePort || 17890;
  el('minSizeInput').value = cfg.minSizeMB || 0;
  el('chkEnabled').checked = Boolean(cfg.enabled);
  el('chkIntercept').checked = Boolean(cfg.interceptDownloads);
  el('chkCookies').checked = Boolean(cfg.forwardCookies);
  el('rulesInput').value = (cfg.siteRules || []).map((r) => `${r.action} ${r.pattern}`).join('\n');
}

async function refreshState(initSettings = false) {
  const res = await chrome.runtime.sendMessage({ type: 'getState' });
  currentState = res;

  const badge = el('statusBadge');
  if (res.connected) {
    badge.className = 'badge online';
    badge.textContent = `:${res.port} · ${formatSpeed(res.snapshot?.totalDownloadBps || 0)}`;
  } else if (res.authError) {
    badge.className = 'badge error';
    badge.textContent = 'Token 无效';
  } else {
    badge.className = 'badge offline';
    badge.textContent = '未连接';
  }

  renderCooldown();
  renderTasks();
  renderSniffer();
  if (initSettings && res.config) hydrateSettings(res.config);
}

el('clearCooldownBtn').addEventListener('click', async () => {
  if (!currentState?.rootDomain) return;
  await chrome.runtime.sendMessage({ type: 'clearCooldown', domain: currentState.rootDomain });
  refreshState();
});

el('saveCfgBtn').addEventListener('click', async () => {
  const rulesText = el('rulesInput').value || '';
  const siteRules = rulesText
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean)
    .map((line) => {
      const [action, pattern] = line.split(/\s+/);
      if (!pattern || !['skip', 'intercept'].includes(action)) return null;
      return { action, pattern };
    })
    .filter(Boolean);

  await chrome.runtime.sendMessage({
    type: 'updateConfig',
    config: {
      token: el('tokenInput').value.trim(),
      basePort: parseInt(el('portInput').value, 10) || 17890,
      minSizeMB: Math.max(0, parseFloat(el('minSizeInput').value) || 0),
      enabled: el('chkEnabled').checked,
      interceptDownloads: el('chkIntercept').checked,
      forwardCookies: el('chkCookies').checked,
      siteRules,
    },
  });
  el('saveTip').textContent = '设置已保存';
  setTimeout(() => (el('saveTip').textContent = ''), 2200);
  refreshState();
});

refreshState(true);
cooldownTimer = setInterval(renderCooldown, 1000);
window.addEventListener('unload', () => clearInterval(cooldownTimer));
