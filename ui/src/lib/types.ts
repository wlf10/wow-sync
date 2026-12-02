// Типы повторяют serde-представление структур из src-tauri (и wowrealmpulse-core).
// Поля snake_case — не оплошность: JSON приходит именно таким, переименование
// в camelCase потребовало бы serde(rename_all) на каждой структуре.

export interface SvFile {
  kind: string; // "nearbyspy" | "realmpulse"
  path: string;
  size: number;
  modified: number; // unix-секунды, 0 если mtime не прочитался
  flavor: string;
  account: string;
}

export interface Client {
  root: string;
  flavor: string;
  account: string;
  sv_dir: string;
  nearbyspy: SvFile | null;
  realmpulse: SvFile | null;
}

export interface ScanReport {
  clients: Client[];
  newest_nearbyspy: SvFile | null;
  scanned_at: number;
}

export interface UploadRecord {
  sha256: string;
  file: string;
  bytes: number;
  uploaded_at: number;
  status: string; // done | failed | duplicate | skipped
  total: number;
  new_players: number;
  updated: number;
  skipped: number;
  error: string | null;
}

export interface UploadResult extends UploadRecord {
  note: string | null;
}

/** Итог приёма файла боёв RealmPulse (POST /api/combat/sv). */
export interface CombatResult {
  file: string;
  bytes: number;
  runs: number;
  runs_new: number;
  runs_skipped: number;
  encounters: number;
  entries: number;
  spells: number;
  empty_runs: number;
  invalid_runs: number;
  truncated: boolean;
}

export interface Progress {
  stage: string; // read | hash | post | waiting | done | error | skipped
  message: string;
  elapsed_secs?: number;
}

export interface Settings {
  site: string;
  auto_upload: boolean;
  interval_secs: number;
  api_key: string;
}

export interface Paths {
  state: string;
  settings: string;
  site_default: string;
}

export interface StatusHint {
  pending: boolean;
  modified: number | null;
  path: string | null;
}

export interface WatchTick {
  at: number;
  path: string | null;
  modified: number | null;
  action: string; // idle | sent | failed | busy
  message: string | null;
}
