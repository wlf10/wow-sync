// The types mirror the serde representation of the structs in src-tauri (and
// wowrealmpulse-core). The snake_case fields are not a slip: the JSON arrives
// exactly like that, and renaming to camelCase would require serde(rename_all)
// on every struct.

export interface SvFile {
  kind: string; // "nearbyspy" | "realmpulse"
  path: string;
  size: number;
  modified: number; // unix seconds, 0 if the mtime could not be read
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

/** Result of accepting a RealmPulse combat file (POST /api/combat/sv). */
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
  /** Extra game folders; the platform defaults are always searched as well. */
  game_roots: string[];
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

/** One bucket of an aggregate: a class, a faction, an hour, a level. */
export interface Kv {
  name: string;
  count: number;
}

export interface ClassFaction {
  class: string;
  alliance: number;
  horde: number;
  other: number;
  total: number;
}

/** Server aggregates from GET /api/stats (see site/api_stats.go). */
export interface Stats {
  generated_at: number;
  total: number;
  today: number;
  new_today: number;
  classes: Kv[];
  class_faction: ClassFaction[];
  factions: Kv[];
  races: Kv[];
  levels: Kv[];
  /** Unique players per hour over the last 24 hours. */
  online: Kv[];
  /** [weekday][hour] for 28 days; weekday 0 = Monday. */
  prime_heat: number[][];
}
