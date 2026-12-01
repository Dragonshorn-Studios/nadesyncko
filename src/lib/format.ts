export function formatBytes(value: number | null | undefined, precision = 1): string {
  if (!value || value <= 0) return '0 B';
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB'];
  const index = Math.min(units.length - 1, Math.floor(Math.log2(value) / 10));
  const amount = value / 2 ** (index * 10);
  const digits = amount >= 100 || index === 0 ? 0 : precision;
  return `${amount.toFixed(digits)} ${units[index]}`;
}

export function formatRate(value: number | null | undefined): string {
  return `${formatBytes(value ?? 0)}/s`;
}

export function formatPercent(value: number | null | undefined): string {
  if (value == null || Number.isNaN(value)) return '—';
  const clamped = Math.max(0, Math.min(100, value));
  if (clamped >= 99.95) return '100%';
  return `${clamped.toFixed(clamped < 10 ? 1 : 0)}%`;
}

export function formatUptime(seconds: number | null | undefined): string {
  if (!seconds || seconds < 0) return '—';
  const days = Math.floor(seconds / 86400);
  const hours = Math.floor((seconds % 86400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (days) return `${days}d ${hours}h`;
  if (hours) return `${hours}h ${minutes}m`;
  if (minutes) return `${minutes}m`;
  return `${Math.floor(seconds)}s`;
}

export function shortDeviceId(id: string): string {
  if (!id) return '—';
  const compact = id.replaceAll('-', '');
  if (compact.length <= 12) return compact;
  return `${compact.slice(0, 7)}…${compact.slice(-5)}`;
}

export function formatTime(unix: number | null | undefined): string {
  if (!unix) return '—';
  return new Date(unix * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
}

export function formatDateTime(value: string | null | undefined): string {
  if (!value || value.startsWith('0001-')) return 'never';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
}

export function folderTypeLabel(type: string): string {
  switch (type) {
    case 'sendreceive': return 'Send & Receive';
    case 'sendonly': return 'Send Only';
    case 'receiveonly': return 'Receive Only';
    default: return type || 'Send & Receive';
  }
}

export function slugifyFolderId(input: string): string {
  const slug = input
    .toLowerCase()
    .normalize('NFKD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .replace(/-{2,}/g, '-')
    .slice(0, 64);
  return slug || 'shared-folder';
}

export function errorText(error: unknown): string {
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  if (error && typeof error === 'object' && 'message' in error) return String((error as { message: unknown }).message);
  return String(error);
}
