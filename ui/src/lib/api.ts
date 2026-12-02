// Тонкая обёртка над invoke/listen: имена команд и событий собраны в одном
// месте, чтобы рассинхрон с src-tauri был виден сразу, а не по пустому экрану.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  CombatResult,
  Paths,
  Progress,
  ScanReport,
  Settings,
  StatusHint,
  UploadRecord,
  UploadResult,
  WatchTick
} from './types';

/** Окно открыто внутри Tauri, а не просто в браузере (vite dev без оболочки). */
export const isTauri = (): boolean =>
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const api = {
  scan: (): Promise<ScanReport> => invoke('scan_clients'),
  upload: (path: string, site?: string, force = false): Promise<UploadResult> =>
    invoke('upload', { path, site: site ?? null, force }),
  uploadNewest: (): Promise<UploadResult> => invoke('upload_newest_cmd'),
  /** Бои RealmPulse: путь необязателен, без него берётся самый свежий файл. */
  uploadCombat: (path?: string, site?: string): Promise<CombatResult> =>
    invoke('upload_combat', { path: path ?? null, site: site ?? null }),
  history: (): Promise<UploadRecord[]> => invoke('history'),
  pending: (): Promise<StatusHint> => invoke('pending_upload'),
  paths: (): Promise<Paths> => invoke('paths'),
  settingsLoad: (): Promise<Settings> => invoke('settings_load'),
  settingsSave: (settings: Settings): Promise<Settings> => invoke('settings_save', { settings })
};

/** Подписки с автоотпиской: возвращает функцию, которую зовут при размонтировании. */
export function onProgress(cb: (p: Progress) => void): Promise<UnlistenFn> {
  return listen<Progress>('upload://progress', (e) => cb(e.payload));
}

export function onTick(cb: (t: WatchTick) => void): Promise<UnlistenFn> {
  return listen<WatchTick>('watch://tick', (e) => cb(e.payload));
}

export function onSettingsChanged(cb: (s: Settings) => void): Promise<UnlistenFn> {
  return listen<Settings>('settings://changed', (e) => cb(e.payload));
}
