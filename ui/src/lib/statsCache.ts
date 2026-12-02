// Module-level snapshot of the last successful /api/stats response.
//
// Why: switching tabs unmounts the stats screen, and every remount used to show
// "Загрузка…" again. The numbers change once a minute at most, so showing the
// previous snapshot immediately and refreshing in the background is both faster
// and more honest than a blank screen.
//
// The cache lives in memory only: a stale copy across app restarts would lie
// about "online now", and the first load after start has to happen anyway.

import type { Stats } from './types';

let snapshot: Stats | null = null;

export function cachedStats(): Stats | null {
  return snapshot;
}

export function rememberStats(next: Stats): void {
  snapshot = next;
}
