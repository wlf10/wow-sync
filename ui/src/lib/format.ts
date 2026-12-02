// Formatting for the window: numbers and dates in Russian, sizes as in the CLI,
// so the GUI output and `wowrealmpulse history` read the same.

const nf = new Intl.NumberFormat('ru-RU');

export function fmtNumber(n: number): string {
  return nf.format(n);
}

export function fmtBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} Б`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} КБ`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} МБ`;
}

/** Human age such as "5 min ago" (rendered in Russian) — the same convention as the CLI (watcher::age_ru). */
export function fmtAge(unix: number): string {
  if (!unix) return '—';
  const now = Math.floor(Date.now() / 1000);
  if (unix > now) return '—';
  const d = now - unix;
  if (d < 60) return `${d} с назад`;
  if (d < 3600) return `${Math.floor(d / 60)} мин назад`;
  if (d < 86400) return `${Math.floor(d / 3600)} ч назад`;
  return `${Math.floor(d / 86400)} дн назад`;
}

export function fmtWhen(unix: number): string {
  if (!unix) return '—';
  return new Date(unix * 1000).toLocaleString('ru-RU', {
    day: '2-digit',
    month: '2-digit',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit'
  });
}

/** A long path in a card must not break the layout: crop the beginning. */
export function shortenPath(path: string, max = 72): string {
  if (path.length <= max) return path;
  return `…${path.slice(path.length - max + 1)}`;
}

export const statusLabel: Record<string, string> = {
  done: 'готово',
  failed: 'ошибка',
  duplicate: 'уже было',
  skipped: 'без изменений'
};

/**
 * File name without the directory part. The window shows this instead of a full
 * SavedVariables path: the path is developer detail and already lives in the
 * tooltip.
 */
export function fileName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}
