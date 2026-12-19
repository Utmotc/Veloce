function parseRepo(url) {
  const m = String(url || '').match(/^https?:\/\/github\.com\/([^\/\s]+)\/([^\/\s#?]+)/i);
  if (!m) return null;
  const owner = m[1];
  const repo = m[2].replace(/\.git$/i, '');
  if (!owner || !repo) return null;
  return { owner, repo };
}

globalThis.onResolve = function (ctx) {
  const target = String(ctx.url || ctx.rawInput || '').trim();
  // Direct asset / archive / raw URLs do not need the GitHub REST API (avoids HTTP 403 rate limits).
  if (/^https?:\/\/github\.com\/[^/\s]+\/[^/\s]+\/(releases\/download|archive|raw)\//i.test(target)) {
    const cleanPath = target.split(/[?#]/)[0];
    const name = decodeURIComponent(cleanPath.split('/').pop() || 'download');
    return {
      title: name,
      items: [{
        name,
        url: target,
        size: null,
        mimeType: null,
        selectedByDefault: true
      }],
      note: 'GitHub 直链下载'
    };
  }

  const info = parseRepo(target);
  if (!info) {
    throw new Error('无法从链接中提取 GitHub 仓库路径: ' + target);
  }

  const headers = {
    Accept: 'application/vnd.github+json',
    'User-Agent': 'Veloce-Extension/1.0'
  };
  const account = veloce.vault.getAccount('github');
  if (account && account.token) {
    headers.Authorization = 'Bearer ' + account.token;
  }

  const apiUrl = 'https://api.github.com/repos/' + info.owner + '/' + info.repo + '/releases/latest';
  const resp = veloce.http.fetch(apiUrl, { method: 'GET', headers });
  if (!resp.ok) {
    if (resp.status === 403 || resp.status === 429) {
      throw new Error('GitHub API 匿名请求已触发限流 (HTTP ' + resp.status + ')，可在凭据保险箱中添加 siteKey=github 的 Token');
    }
    throw new Error('GitHub API 请求失败 (HTTP ' + resp.status + ')');
  }

  const release = JSON.parse(resp.body);
  const items = [];
  if (Array.isArray(release.assets)) {
    for (const a of release.assets) {
      items.push({
        name: a.name,
        url: a.browser_download_url,
        size: typeof a.size === 'number' ? a.size : null,
        mimeType: a.content_type || null,
        selectedByDefault: /windows|win64|x64|setup|exe|zip/i.test(a.name)
      });
    }
  }
  if (release.zipball_url) {
    items.push({
      name: info.repo + '-' + (release.tag_name || 'latest') + '-source.zip',
      url: release.zipball_url,
      size: null,
      mimeType: 'application/zip',
      selectedByDefault: false
    });
  }

  veloce.log('Resolved', info.owner + '/' + info.repo, release.tag_name, 'items=' + items.length);

  return {
    title: info.owner + '/' + info.repo + ' · ' + (release.tag_name || 'latest'),
    items,
    note: release.name ? ('Release: ' + release.name) : null
  };
};
