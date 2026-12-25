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

const OPAQUE_UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const OPAQUE_HEX_RE = /^[0-9a-f]{24,}$/i;
const OPAQUE_DIGITS_RE = /^\d+$/;

function sanitizeHintBasename(raw) {
  if (!raw || typeof raw !== 'string') return '';
  let val = raw.trim();
  if (!val) return '';
  const base = val.split(/[\\/]/).pop()?.trim() || '';
  return base.replace(/^["']|["']$/g, '').trim();
}

export function isOpaqueSegment(name) {
  const s = (name || '').trim();
  if (!s || s.toLowerCase() === 'download') return true;
  if (!s.includes('.') && (OPAQUE_DIGITS_RE.test(s) || OPAQUE_UUID_RE.test(s) || OPAQUE_HEX_RE.test(s))) {
    return true;
  }
  return false;
}

export function parseContentDispositionFilename(raw) {
  if (!raw || typeof raw !== 'string') return '';
  // RFC 5987 filename*=UTF-8''...
  const extMatch = raw.match(/filename\*\s*=\s*(?:"([^"]+)"|([^;\r\n]+))/i);
  if (extMatch) {
    const token = (extMatch[1] || extMatch[2] || '').trim();
    const parts = token.split("'");
    if (parts.length >= 3) {
      const encoded = parts.slice(2).join("'").trim();
      try {
        const decoded = decodeURIComponent(encoded);
        const clean = sanitizeHintBasename(decoded);
        if (clean) return clean;
      } catch {
        // ignore malformed percent encoding
      }
    }
  }
  // Standard filename="..." or filename=...
  const stdMatch = raw.match(/(?:^|[;\s])filename\s*=\s*(?:"((?:[^"\\]|\\.)*)"|([^;\r\n]+))/i);
  if (stdMatch) {
    let val = (stdMatch[1] || stdMatch[2] || '').trim();
    if (stdMatch[1]) {
      val = val.replace(/\\"/g, '"').replace(/\\\\/g, '\\');
    }
    try {
      val = decodeURIComponent(val);
    } catch {
      // keep raw if not valid percent encoding
    }
    const clean = sanitizeHintBasename(val);
    if (clean) return clean;
  }
  return '';
}

export function extractFilenameFromQuery(rawUrl) {
  if (!rawUrl || typeof rawUrl !== 'string') return '';
  try {
    const params = new URL(rawUrl).searchParams;
    for (const key of ['rscd', 'response-content-disposition']) {
      for (const [k, v] of params.entries()) {
        if (k.toLowerCase() === key && v) {
          const parsed = parseContentDispositionFilename(v);
          if (parsed && !isOpaqueSegment(parsed)) return parsed;
        }
      }
    }
    for (const key of ['attname', 'filename', 'file', 'name']) {
      for (const [k, v] of params.entries()) {
        if (k.toLowerCase() === key && v) {
          const clean = sanitizeHintBasename(v);
          if (clean && !isOpaqueSegment(clean)) return clean;
        }
      }
    }
  } catch {
    // ignore invalid URL
  }
  return '';
}

function extractPathBasename(rawUrl) {
  if (!rawUrl || typeof rawUrl !== 'string') return '';
  try {
    const pathname = new URL(rawUrl).pathname;
    const seg = pathname.split('/').filter(Boolean).pop();
    if (!seg) return '';
    try {
      return sanitizeHintBasename(decodeURIComponent(seg));
    } catch {
      return sanitizeHintBasename(seg);
    }
  } catch {
    return '';
  }
}

export function extractFilenameFromUrl(rawUrl) {
  const fromQuery = extractFilenameFromQuery(rawUrl);
  if (fromQuery) return fromQuery;
  const fromPath = extractPathBasename(rawUrl);
  return fromPath || 'download';
}

export function resolveDownloadFilenameHint(item) {
  if (!item) return null;
  if (item.filename) {
    const base = sanitizeHintBasename(item.filename);
    if (base && !isOpaqueSegment(base)) return base;
  }
  const fromFinalQuery = extractFilenameFromQuery(item.finalUrl);
  if (fromFinalQuery) return fromFinalQuery;
  const fromUrlQuery = extractFilenameFromQuery(item.url);
  if (fromUrlQuery) return fromUrlQuery;
  const fromUrlPath = extractPathBasename(item.url);
  if (fromUrlPath && !isOpaqueSegment(fromUrlPath)) return fromUrlPath;
  const fromFinalPath = extractPathBasename(item.finalUrl);
  if (fromFinalPath && !isOpaqueSegment(fromFinalPath)) return fromFinalPath;
  return null;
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
