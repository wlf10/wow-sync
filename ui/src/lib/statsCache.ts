// Module-level snapshot of the last successful /api/stats response.
//
// Why: switching tabs unmounts the stats screen, and every remount used to show
// "Загрузка…" again. The numbers are demography — they move on the scale of
// minutes, not seconds — so refetching on every switch is pointless traffic.
//
// Rules:
//   * a snapshot younger than STATS_MAX_AGE_MS is used as-is, no request;
//   * an older snapshot is shown immediately and refreshed in the background;
//   * a successful upload calls invalidateStats(), so new data appears without
//     waiting for the age to expire.
//
// The cache lives in memory only: a copy carried across app restarts would lie
// about "online now", and the first load after start has to happen anyway.

import type { Stats } from './types';

/** How long a snapshot is considered current. */
export const STATS_MAX_AGE_MS = 5 * 60 * 1000;

let snapshot: Stats | null = null;
let fetchedAtMs = 0;

export function cachedStats(): Stats | null {
  return snapshot;
}

/** Age of the snapshot in milliseconds; huge when there is none. */
export function statsAgeMs(): number {
  if (!snapshot) return Number.MAX_SAFE_INTEGER;
  return Date.now() - fetchedAtMs;
}

/** Is the snapshot fresh enough to skip a request entirely? */
export function statsAreFresh(): boolean {
  return snapshot !== null && statsAgeMs() < STATS_MAX_AGE_MS;
}

export function rememberStats(next: Stats): void {
  snapshot = next;
  fetchedAtMs = Date.now();
}

/**
 * Marks the snapshot stale while keeping it on screen. Called after an upload:
 * the next look at the stats tab refreshes instead of showing pre-upload
 * numbers, but the screen never goes blank.
 */
export function invalidateStats(): void {
  fetchedAtMs = 0;
}
