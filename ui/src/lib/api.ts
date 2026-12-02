// Thin wrapper over invoke/listen: command and event names are collected in one
// place so a mismatch with src-tauri shows up immediately instead of as an empty
// screen.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  CombatResult,
  Stats,
  Paths,
  Progress,
  ScanReport,
  Settings,
  StatusHint,
  UploadRecord,
  UploadResult,
  WatchTick
} from './types';

/** The window runs inside Tauri, not just in a browser (vite dev without the shell). */
export const isTauri = (): boolean =>
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const api = {
  scan: (): Promise<ScanReport> => invoke('scan_clients'),
  upload: (path: string, site?: string, force = false): Promise<UploadResult> =>
    invoke('upload', { path, site: site ?? null, force }),
  uploadNewest: (): Promise<UploadResult> => invoke('upload_newest_cmd'),
  /** RealmPulse fights: the path is optional, without it the freshest file is used. */
  uploadCombat: (path?: string, site?: string): Promise<CombatResult> =>
    invoke('upload_combat', { path: path ?? null, site: site ?? null }),
  /** Server aggregates; tz decides how the prime-time grid is bucketed. */
  stats: (tz?: string): Promise<Stats> => invoke('stats', { tz: tz ?? null }),
  history: (): Promise<UploadRecord[]> => invoke('history'),
  pending: (): Promise<StatusHint> => invoke('pending_upload'),
  paths: (): Promise<Paths> => invoke('paths'),
  settingsLoad: (): Promise<Settings> => invoke('settings_load'),
  settingsSave: (settings: Settings): Promise<Settings> => invoke('settings_save', { settings })
};

/** Subscriptions with auto-unsubscribe: returns a function to call on unmount. */
export function onProgress(cb: (p: Progress) => void): Promise<UnlistenFn> {
  return listen<Progress>('upload://progress', (e) => cb(e.payload));
}

export function onTick(cb: (t: WatchTick) => void): Promise<UnlistenFn> {
  return listen<WatchTick>('watch://tick', (e) => cb(e.payload));
}

export function onSettingsChanged(cb: (s: Settings) => void): Promise<UnlistenFn> {
  return listen<Settings>('settings://changed', (e) => cb(e.payload));
}