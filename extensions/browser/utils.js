const MULTI_PART_TLDS = new Set([
  'co.uk', 'org.uk', 'gov.uk', 'ac.uk',
  'com.cn', 'net.cn', 'org.cn', 'gov.cn', 'edu.cn',
  'com.tw', 'org.tw', 'net.tw', 'com.hk', 'org.hk',
  'co.jp', 'ne.jp', 'or.jp', 'ac.jp',
  'com.au', 'net.au', 'org.au', 'co.nz', 'com.br', 'co.kr',
]);

export function extractRootDomain(rawUrl) {
  try {
    const host = new URL(rawUrl).hostname.toLowerCase();
    if (!host || /^\d+\.\d+\.\d+\.\d+$/.test(host) || host === 'localhost') {
      return host;
    }
    const parts = host.split('.').filter(Boolean);
    if (parts.length <= 2) return host;
    const lastTwo = parts.slice(-2).join('.');
    if (MULTI_PART_TLDS.has(lastTwo) && parts.length >= 3) {
      return parts.slice(-3).join('.');
    }
    return lastTwo;
  } catch {
    return '';
  }
}

export function matchGlob(hostname, pattern) {
  const h = (hostname || '').toLowerCase();
  const p = (pattern || '').trim().toLowerCase();
  if (!h || !p) return false;
  const escaped = p.replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.');
  return new RegExp(`^${escaped}$`).test(h);
}

export function categorizeResource(url, mimeType = '') {
  const lowerUrl = (url || '').toLowerCase().split('?')[0];
  const mime = (mimeType || '').toLowerCase().split(';')[0].trim();

  if (lowerUrl.endsWith('.m3u8') || lowerUrl.endsWith('.mpd') || mime.includes('mpegurl') || mime.includes('dash+xml')) {
    return 'video';
  }
  if (mime.startsWith('video/') || /\.(mp4|mkv|webm|mov|avi|flv|ts|m4v)$/.test(lowerUrl)) {
    return 'video';
  }
  if (mime.startsWith('audio/') || /\.(mp3|flac|wav|aac|ogg|m4a|opus)$/.test(lowerUrl)) {
    return 'audio';
  }
  if (mime.startsWith('image/') || /\.(png|jpe?g|webp|gif|svg|avif|bmp)$/.test(lowerUrl)) {
    return 'image';
  }
  if (/\.(zip|rar|7z|tar|gz|bz2|xz|zst)$/.test(lowerUrl) || mime.includes('zip') || mime.includes('7z-compressed') || mime.includes('x-rar')) {
    return 'archive';
  }
  if (/\.(exe|msi|dmg|pkg|deb|rpm|appimage|apk|iso)$/.test(lowerUrl) || mime.includes('x-msdownload')) {
    return 'program';
  }
  if (/\.(pdf|docx?|xlsx?|pptx?|epub|txt|md)$/.test(lowerUrl) || mime === 'application/pdf') {
    return 'document';
  }
  return null;
}

export function extractFilenameFromUrl(rawUrl) {
  try {
    const pathname = new URL(rawUrl).pathname;
    const seg = pathname.split('/').filter(Boolean).pop();
    return seg ? decodeURIComponent(seg) : 'download';
  } catch {
    return 'download';
  }
}

export function formatBytes(bytes) {
  if (!bytes || bytes <= 0) return '--';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let val = bytes;
  let i = 0;
  while (val >= 1024 && i < units.length - 1) {
    val /= 1024;
    i++;
  }
  return `${val.toFixed(i === 0 ? 0 : val >= 10 ? 1 : 2)} ${units[i]}`;
}

export function formatSpeed(bps) {
  if (!bps || bps <= 0) return '0 B/s';
  return `${formatBytes(bps)}/s`;
}

export function formatCooldown(ms) {
  const sec = Math.max(0, Math.ceil(ms / 1000));
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${m} 分 ${String(s).padStart(2, '0')} 秒`;
}
