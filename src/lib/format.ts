export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || Number.isNaN(bytes)) return '未知大小';
  if (bytes === 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let val = bytes;
  let i = 0;
  while (val >= 1024 && i < units.length - 1) {
    val /= 1024;
    i++;
  }
  const digits = i === 0 ? 0 : val >= 100 ? 0 : val >= 10 ? 1 : 2;
  return `${val.toFixed(digits)} ${units[i]}`;
}

export function formatSpeed(bps: number): string {
  if (!bps || bps <= 0) return '0 B/s';
  return `${formatBytes(bps)}/s`;
}

export function formatEta(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds)) return '--';
  if (seconds <= 0) return '< 1s';
  if (seconds < 60) return `${Math.ceil(seconds)}s`;
  const m = Math.floor(seconds / 60);
  const s = Math.floor(seconds % 60);
  if (m < 60) return `${m}m ${s}s`;
  const h = Math.floor(m / 60);
  const rm = m % 60;
  if (h < 24) return `${h}h ${rm}m`;
  return '> 1d';
}

export function formatEtaZh(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds)) return '--';
  if (seconds <= 0) return '不到 1 秒';
  if (seconds < 60) return `${Math.ceil(seconds)} 秒`;
  const m = Math.floor(seconds / 60);
  const s = Math.floor(seconds % 60);
  if (m < 60) return s > 0 ? `${m} 分 ${s} 秒` : `${m} 分钟`;
  const h = Math.floor(m / 60);
  const rm = m % 60;
  if (h < 24) return rm > 0 ? `${h} 小时 ${rm} 分` : `${h} 小时`;
  return '超过 1 天';
}

export function formatRelativeDate(ms: number | null | undefined): string {
  if (!ms) return '--';
  const d = new Date(ms);
  const now = new Date();
  const diffMin = Math.floor((now.getTime() - ms) / 60_000);
  if (diffMin >= 0 && diffMin < 1) return '刚刚';
  if (diffMin >= 1 && diffMin < 60) return `${diffMin} 分钟前`;
  const pad = (n: number) => String(n).padStart(2, '0');
  const timeStr = `${pad(d.getHours())}:${pad(d.getMinutes())}`;

  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const startOfDay = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const diffDays = Math.round((startOfToday - startOfDay) / 86_400_000);

  if (diffDays === 0) return `今天 ${timeStr}`;
  if (diffDays === 1) return '昨天';
  if (d.getFullYear() === now.getFullYear()) return `${d.getMonth() + 1}月${d.getDate()}日`;
  return `${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日`;
}

export function formatTimestamp(ms: number | null | undefined): string {
  if (!ms) return '--';
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function calcProgress(downloaded: number, total: number | null): number {
  if (!total || total <= 0) return 0;
  return Math.max(0, Math.min(100, (downloaded / total) * 100));
}

export type FileKind = 'video' | 'audio' | 'image' | 'archive' | 'doc' | 'app' | 'code' | 'other';

export function detectFileKind(filename: string): FileKind {
  const dot = filename.lastIndexOf('.');
  if (dot <= 0) return 'other';
  const ext = filename.slice(dot + 1).toLowerCase();
  if (['mp4', 'mkv', 'mov', 'avi', 'webm', 'flv', 'ts', 'm4v'].includes(ext)) return 'video';
  if (['mp3', 'flac', 'wav', 'aac', 'ogg', 'm4a', 'opus'].includes(ext)) return 'audio';
  if (['png', 'jpg', 'jpeg', 'webp', 'gif', 'svg', 'avif', 'bmp'].includes(ext)) return 'image';
  if (['zip', 'rar', '7z', 'tar', 'gz', 'bz2', 'xz', 'zst'].includes(ext)) return 'archive';
  if (['pdf', 'doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx', 'md', 'txt', 'epub'].includes(ext)) return 'doc';
  if (['exe', 'msi', 'dmg', 'pkg', 'deb', 'rpm', 'appimage', 'apk', 'iso'].includes(ext)) return 'app';
  if (['rs', 'ts', 'js', 'py', 'go', 'json', 'yaml', 'toml', 'sql', 'html', 'css'].includes(ext)) return 'code';
  return 'other';
}

export function statusLabel(status: string): string {
  switch (status) {
    case 'running':
      return '下载中';
    case 'probing':
      return '探测中';
    case 'queued':
      return '排队中';
    case 'paused':
      return '已暂停';
    case 'merging':
      return '校验落盘';
    case 'completed':
      return '已完成';
    case 'failed':
      return '失败';
    default:
      return status;
  }
}
