<script lang="ts">
  import { onMount } from 'svelte';
  import { api, isTauri, onProgress, onTick } from '../lib/api';
  import { fileName, fmtAge, fmtBytes, fmtNumber, fmtWhen, statusLabel } from '../lib/format';
  // A successful upload changes the server numbers, so the stats snapshot is
  // marked stale: switching to that tab refetches instead of showing pre-upload
  // demography.
  import { invalidateStats } from '../lib/statsCache';
  import type {
    Client,
    Progress,
    ScanReport,
    Settings,
    SvFile,
    UploadRecord,
    WatchTick
  } from '../lib/types';

  let { settings }: { settings: Settings | null } = $props();

  let report = $state<ScanReport | null>(null);
  let history = $state<UploadRecord[]>([]);
  let progress = $state<Progress | null>(null);
  let lastTick = $state<WatchTick | null>(null);
  let busy = $state(false);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let note = $state<string | null>(null);
  let offline = $state(!isTauri());

  // A folder added in Settings must take effect immediately: rescan when the
  // list of game folders changes, but not on the first render (initial refresh
  // already runs on mount).
  let lastRoots = $state<string | null>(null);
  $effect(() => {
    const key = (settings?.game_roots ?? []).join('|');
    if (lastRoots === null) {
      lastRoots = key;
      return;
    }
    if (key === lastRoots) return;
    lastRoots = key;
    if (!offline) void refresh();
  });

  function filesOf(client: Client): SvFile[] {
    return [client.nearbyspy, client.realmpulse].filter((f): f is SvFile => f !== null);
  }

  async function refresh() {
    if (offline) {
      loading = false;
      return;
    }
    loading = true;
    try {
      const [r, h] = await Promise.all([api.scan(), api.history()]);
      report = r;
      history = h;
      error = null;
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function refreshHistory() {
    if (offline) return;
    try {
      history = await api.history();
    } catch {
      // The history is an auxiliary part of the screen: its failure must not
      // wipe the upload result already shown.
    }
  }

  async function upload(path: string) {
    if (busy || offline) return;
    busy = true;
    note = null;
    error = null;
    // The first event arrives from Rust in a moment; this line only exists so
    // the button does not look "dead" for the first milliseconds.
    progress = { stage: 'read', message: 'готовлюсь…' };
    try {
      const res = await api.upload(path, settings?.site);
      note = res.note ?? null;
      invalidateStats();
      await refreshHistory();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
      progress = null;
    }
  }

  async function uploadNewest() {
    if (busy || offline) return;
    busy = true;
    note = null;
    error = null;
    progress = { stage: 'read', message: 'ищу самый свежий NearbySpy…' };
    try {
      const res = await api.uploadNewest();
      note = res.note ?? null;
      invalidateStats();
      await refreshHistory();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
      progress = null;
    }
  }

  async function uploadCombat(path: string) {
    if (busy || offline) return;
    busy = true;
    note = null;
    error = null;
    progress = { stage: 'read', message: 'читаю RealmPulse.lua…' };
    try {
      const res = await api.uploadCombat(path, settings?.site);
      // The counters come from the server: it does the parsing, the client only
      // carries bytes. Here we turn them into one human-readable line.
      const parts = [
        `заходов ${fmtNumber(res.runs)}`,
        res.runs_new > 0 ? `новых ${fmtNumber(res.runs_new)}` : 'новых нет',
        res.runs_skipped > 0 ? `уже было ${fmtNumber(res.runs_skipped)}` : ''
      ].filter(Boolean);
      note = `Бои: ${parts.join(', ')} · энкаунтеров ${fmtNumber(res.encounters)}`;
      if (res.truncated) {
        note += ' · файл обрезан до последних заходов';
      }
      invalidateStats();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
      progress = null;
    }
  }

  onMount(() => {
    if (offline) {
      loading = false;
      return;
    }
    const offs: Array<() => void> = [];
    void (async () => {
      // The tray and the watcher upload without the window involved — progress
      // and outcome arrive as events, so the subscription is needed always, not
      // only while the button is working.
      offs.push(
        await onProgress((p) => {
          progress = p;
          if (p.stage === 'done' || p.stage === 'skipped') {
            note = p.message;
            progress = null;
            void refreshHistory();
          } else if (p.stage === 'error') {
            error = p.message;
            progress = null;
            void refreshHistory();
          }
        })
      );
      offs.push(
        await onTick((t) => {
          lastTick = t;
          if (t.action === 'sent') {
            // Auto-watch uploaded something: the server numbers moved too.
            invalidateStats();
            void refreshHistory();
            void refresh();
          }
        })
      );
    })();
    void refresh();
    return () => offs.forEach((off) => off());
  });
</script>

<div class="stack">
  <!-- Sync status: which site the data goes to and when it last left this
       machine. That is a property of synchronization, not of the statistics
       screen, which is why it lives here. -->
  <section class="card row head">
    <div>
      <h2>Синхронизация с сайтом</h2>
      <p class="muted small">
        {settings?.site ?? 'адрес сайта не задан'}
        {#if history.length > 0}
          · последняя выгрузка {fmtAge(history[0].uploaded_at)}
        {:else}
          · выгрузок ещё не было
        {/if}
        {#if settings}
          · автослежение {settings.auto_upload
            ? `включено, опрос раз в ${settings.interval_secs} с`
            : 'выключено'}
        {/if}
      </p>
    </div>
  </section>

  <section class="card row head">
    <div>
      <h2>Клиенты World of Warcraft</h2>
      <p class="muted small">
        {#if report}
          найдено {report.clients.length}, проверено {fmtWhen(report.scanned_at)}
        {:else}
          поиск по стандартным местам macOS, Windows и Linux
        {/if}
      </p>
    </div>
    <div class="actions">
      <button onclick={refresh} disabled={loading || offline}>
        {#if loading}<span class="spinner"></span>{/if}
        Обновить
      </button>
      <button
        class="primary"
        onclick={uploadNewest}
        disabled={busy || offline || !report?.newest_nearbyspy}
        title={report?.newest_nearbyspy ? report.newest_nearbyspy.path : 'NearbySpy.lua не найден'}
      >
        Выгрузить сейчас
      </button>
    </div>
  </section>

  {#if progress}
    <section class="card row progress">
      <span class="spinner"></span>
      <span>{progress.message}</span>
      {#if progress.elapsed_secs !== undefined}
        <span class="muted small">{progress.elapsed_secs} с</span>
      {/if}
    </section>
  {:else if error}
    <section class="card row progress err">
      <span class="badge err">ошибка</span>
      <span>{error}</span>
      <button class="ghost" onclick={() => (error = null)}>Скрыть</button>
    </section>
  {:else if note}
    <section class="card row progress ok">
      <span class="badge ok">готово</span>
      <span>{note}</span>
      <button class="ghost" onclick={() => (note = null)}>Скрыть</button>
    </section>
  {/if}

  {#if report && report.clients.length === 0}
    <section class="card empty">
      <p>Клиенты не найдены.</p>
      <p class="muted small">
        Если игра установлена в нестандартном месте — на другом диске, на внешнем
        накопителе или в своём Wine-префиксе — укажите её папку в разделе
        «Настройки», блок «Где установлена игра».
      </p>
    </section>
  {/if}

  {#each report?.clients ?? [] as client (client.sv_dir)}
    <section class="card client">
      <!-- The full SavedVariables path is developer detail: it stays in the
           tooltip for support cases instead of cluttering the row. -->
      <div class="client-head" title={client.sv_dir}>
        <span class="flavor mono">{client.flavor}</span>
        <span class="muted small">{client.account}</span>
      </div>
      {#each filesOf(client) as file (file.path)}
        <div class="file">
          <span class="badge dim">{file.kind === 'nearbyspy' ? 'NearbySpy' : 'RealmPulse'}</span>
          <span class="mono size">{fmtBytes(file.size)}</span>
          <span class="muted small">записан {fmtAge(file.modified)}</span>
          {#if file.kind === 'nearbyspy'}
            <button class="ghost" onclick={() => upload(file.path)} disabled={busy}>
              Выгрузить
            </button>
          {:else}
            <button
              class="ghost"
              onclick={() => uploadCombat(file.path)}
              disabled={busy}
              title={settings?.api_key
                ? 'Бои уходят на /api/combat/sv с ключом rp_…'
                : 'Добавьте ключ rp_… в настройках — без него бои не принимаются'}
            >
              Выгрузить бои
            </button>
            {#if !settings?.api_key}
              <span class="badge warn">нужен ключ rp_…</span>
            {/if}
          {/if}
        </div>
      {/each}
    </section>
  {/each}

  {#if lastTick}
    <p class="muted small tick">
      Автослежение: проверка {fmtWhen(lastTick.at)}
      {#if lastTick.action === 'sent'}
        — отправлено ({lastTick.message})
      {:else if lastTick.action === 'failed'}
        — ошибка: {lastTick.message}
      {:else if lastTick.action === 'busy'}
        — отправка уже идёт, ждём
      {:else if lastTick.message}
        — {lastTick.message}
      {:else}
        — изменений нет
      {/if}
    </p>
  {/if}

  <section class="card">
    <div class="row head">
      <div>
        <h2>История отправок</h2>
        <p class="muted small">локальная база истории (SQLite), её же читает CLI</p>
      </div>
    </div>
    {#if history.length === 0}
      <p class="muted">Пока пусто.</p>
    {:else}
      <table>
        <thead>
          <tr>
            <th>Когда</th>
            <th>Файл</th>
            <th>Статус</th>
            <th class="num">Размер</th>
            <th class="num">Всего</th>
            <th class="num">Новых</th>
            <th class="num">Обновлено</th>
            <th class="num">Пропущено</th>
          </tr>
        </thead>
        <tbody>
          {#each history as rec (rec.sha256 + rec.uploaded_at)}
            <tr>
              <td class="nowrap" title={fmtWhen(rec.uploaded_at)}>{fmtAge(rec.uploaded_at)}</td>
              <td class="mono ellipsis" title={rec.file}>{fileName(rec.file)}</td>
              <td>
                <span
                  class="badge"
                  class:ok={rec.status === 'done'}
                  class:err={rec.status === 'failed'}
                  class:warn={rec.status !== 'done' && rec.status !== 'failed'}
                >
                  {statusLabel[rec.status] ?? rec.status}
                </span>
                {#if rec.error}
                  <div class="muted small">{rec.error}</div>
                {/if}
              </td>
              <td class="num">{fmtBytes(rec.bytes)}</td>
              <td class="num">{fmtNumber(rec.total)}</td>
              <td class="num ok-text">{fmtNumber(rec.new_players)}</td>
              <td class="num">{fmtNumber(rec.updated)}</td>
              <td class="num">{fmtNumber(rec.skipped)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </section>
</div>

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .head {
    justify-content: space-between;
    align-items: flex-start;
  }

  h2 {
    margin: 0 0 2px;
    font-size: 14px;
    font-weight: 600;
    letter-spacing: 0.01em;
  }

  p {
    margin: 0;
  }

  .actions {
    display: flex;
    gap: 8px;
    flex-shrink: 0;
  }

  .progress {
    background: var(--bg-elev-2);
  }

  .progress.ok {
    border-color: rgba(63, 191, 127, 0.35);
  }

  .progress.err {
    border-color: rgba(239, 91, 107, 0.35);
  }

  .empty p + p {
    margin-top: 6px;
  }

  .client {
    padding: 12px 16px;
  }

  .client-head {
    display: flex;
    align-items: baseline;
    gap: 10px;
    flex-wrap: wrap;
    padding-bottom: 8px;
    border-bottom: 1px dashed var(--border);
  }

  .flavor {
    color: var(--accent);
    font-weight: 600;
  }

  .file {
    display: flex;
    align-items: center;
    gap: 12px;
    padding-top: 8px;
  }

  .file button {
    margin-left: auto;
  }

  .size {
    color: var(--text);
  }

  .tick {
    margin: 0 2px;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    margin-top: 12px;
    font-size: 13px;
  }

  th {
    text-align: left;
    font-weight: 500;
    color: var(--text-faint);
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    padding: 6px 8px;
    border-bottom: 1px solid var(--border);
    white-space: nowrap;
  }

  td {
    padding: 8px;
    border-bottom: 1px solid rgba(38, 48, 64, 0.55);
    vertical-align: top;
  }

  tr:last-child td {
    border-bottom: none;
  }

  .num {
    text-align: right;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .ok-text {
    color: var(--ok);
  }

  .nowrap {
    white-space: nowrap;
  }

  .ellipsis {
    max-width: 320px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>