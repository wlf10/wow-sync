<script lang="ts">
  // Server statistics — the same aggregates the site front page and the addon's
  // server window show. The data comes from GET /api/stats, which the site
  // caches for a minute, so a manual refresh is cheap.
  import { onMount } from 'svelte';
  import { api, isTauri } from '../lib/api';
  import {
    cachedStats,
    rememberStats,
    statsAgeMs,
    statsAreFresh
  } from '../lib/statsCache';
  import { fmtNumber } from '../lib/format';
  import type { Kv, Stats } from '../lib/types';

  // The site address and the last sync time belong to the sync tab; here only
  // the data itself and how old it is.

  // The last snapshot is shown immediately; the refresh runs silently and only
  // the small "обновляется…" hint betrays it. A blank "Загрузка…" on every tab
  // switch was the actual complaint: a cold site cache answers in ~4 s.
  const initial = cachedStats();
  let stats = $state<Stats | null>(initial);
  let loading = $state(initial === null);
  let refreshing = $state(false);
  let error = $state<string | null>(null);

  // Class tokens come from the game client; the window speaks Russian.
  const CLASS_RU: Record<string, string> = {
    WARRIOR: 'Воин',
    PALADIN: 'Паладин',
    HUNTER: 'Охотник',
    ROGUE: 'Разбойник',
    PRIEST: 'Жрец',
    DEATHKNIGHT: 'Рыцарь смерти',
    SHAMAN: 'Шаман',
    MAGE: 'Маг',
    WARLOCK: 'Чернокнижник',
    MONK: 'Монах',
    DRUID: 'Друид',
    DEMONHUNTER: 'Охотник на демонов',
    EVOKER: 'Пробудитель'
  };

  const FACTION_RU: Record<string, string> = {
    Alliance: 'Альянс',
    Horde: 'Орда'
  };

  const WEEKDAYS = ['Пн', 'Вт', 'Ср', 'Чт', 'Пт', 'Сб', 'Вс'];

  function className(token: string): string {
    return CLASS_RU[token.toUpperCase()] ?? token;
  }

  function factionName(token: string): string {
    return FACTION_RU[token] ?? token;
  }

  /** Widest entry of one list: every chart scales by its own maximum. */
  function maxOf(list: Kv[]): number {
    return list.reduce((m, kv) => Math.max(m, kv.count), 0);
  }

  function pct(value: number, max: number): number {
    if (max <= 0) return 0;
    return Math.max(value > 0 ? 1 : 0, Math.round((value / max) * 100));
  }

  function zoneHint(): string {
    try {
      return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
    } catch {
      return 'UTC';
    }
  }

  /** "5 мин назад" — the snapshot's age, not the site's update time. */
  function ageLabel(): string {
    const ms = statsAgeMs();
    if (ms === Number.MAX_SAFE_INTEGER) return '';
    const minutes = Math.floor(ms / 60000);
    if (minutes < 1) return 'только что';
    return `${minutes} мин назад`;
  }

  async function load() {
    if (!isTauri()) {
      loading = false;
      return;
    }
    // With data already on screen the refresh must not blank it out.
    if (stats) refreshing = true;
    else loading = true;
    error = null;
    try {
      const fresh = await api.stats(zoneHint());
      stats = fresh;
      rememberStats(fresh);
    } catch (e) {
      // A failed refresh keeps the previous numbers visible: stale data with a
      // visible error beats an empty screen.
      error = String(e);
    } finally {
      loading = false;
      refreshing = false;
    }
  }

  onMount(() => {
    // A snapshot younger than the TTL is used as-is: demography does not change
    // between two glances at the window, and every request costs the site a
    // cold-cache recompute when its own minute has expired.
    if (!statsAreFresh()) void load();
  });

  // Prime-time intensity: scale by the busiest cell of the grid.
  const heatMax = $derived(
    (stats?.prime_heat ?? [])
      .flat()
      .reduce((m, v) => Math.max(m, v), 0)
  );

  function heatAlpha(value: number): number {
    if (heatMax <= 0 || value <= 0) return 0;
    return 0.12 + 0.78 * (value / heatMax);
  }

  const classesMax = $derived(maxOf(stats?.classes ?? []));
  const levelsMax = $derived(maxOf(stats?.levels ?? []));
  const factionsTotal = $derived(
    (stats?.factions ?? []).reduce((sum, kv) => sum + kv.count, 0)
  );
</script>

<div class="stack">
  <div class="head">
    <div>
      <h1>Статистика сервера</h1>
      <p class="muted small">
        {#if stats}
          Данные обновлены {new Date(stats.generated_at * 1000).toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' })} ({ageLabel()}){#if refreshing} · обновляется…{/if}
        {:else}
          Те же агрегаты, что на сайте и в окне аддона
        {/if}
      </p>
    </div>
    <button onclick={load} disabled={loading || refreshing}>
      {#if loading || refreshing}<span class="spinner"></span>{/if}
      Обновить
    </button>
  </div>

  {#if error}
    <section class="card error">
      <p>
        {#if stats}
          Статистика не обновилась — на экране прошлые данные.
        {:else}
          Не удалось получить статистику.
        {/if}
      </p>
      <p class="muted small">{error}</p>
      <p class="muted small">
        Проверьте адрес сайта в настройках — приложение читает <code>/api/stats</code>.
      </p>
    </section>
  {/if}

  {#if !stats}
    <p class="muted small">Загрузка…</p>
  {:else}
    <section class="totals">
      <div class="total">
        <span class="value">{fmtNumber(stats.total)}</span>
        <span class="muted small">всего игроков</span>
      </div>
      <div class="total">
        <span class="value">{fmtNumber(stats.today)}</span>
        <span class="muted small">встречено за сутки</span>
      </div>
      <div class="total">
        <span class="value">{fmtNumber(stats.new_today)}</span>
        <span class="muted small">новых за сутки</span>
      </div>
    </section>

    <div class="grid">
      <section class="card">
        <h2>Фракции</h2>
        {#each stats.factions as f (f.name)}
          <div class="row">
            <span class="label">{factionName(f.name)}</span>
            <span class="bar">
              <span
                class="fill"
                style="width: {pct(f.count, factionsTotal)}%; background: {f.name === 'Horde'
                  ? 'var(--err)'
                  : 'var(--accent)'}"
              ></span>
            </span>
            <span class="num">{fmtNumber(f.count)}</span>
          </div>
        {/each}
      </section>

      <section class="card">
        <h2>Классы</h2>
        {#each stats.classes as c (c.name)}
          <div class="row">
            <span class="label">{className(c.name)}</span>
            <span class="bar">
              <span class="fill" style="width: {pct(c.count, classesMax)}%"></span>
            </span>
            <span class="num">{fmtNumber(c.count)}</span>
          </div>
        {/each}
      </section>
    </div>

    <section class="card">
      <h2>Уровни</h2>
      <div class="levels">
        {#each stats.levels as l (l.name)}
          <div class="level" title="{l.name} уровень: {fmtNumber(l.count)}">
            <span
              class="level-fill"
              style="height: {pct(l.count, levelsMax)}%"
            ></span>
            {#if Number(l.name) % 10 === 0 || Number(l.name) === 1}
              <span class="level-label">{l.name}</span>
            {/if}
          </div>
        {/each}
      </div>
    </section>

    {#if stats.online.length > 0}
      <section class="card">
        <h2>Онлайн по часам</h2>
        <p class="muted small">Уникальные игроки за последние сутки, по часам.</p>
        <div class="hours">
          {#each stats.online as h (h.name)}
            <div class="hour" title="{h.name}:00 — {fmtNumber(h.count)}">
              <span
                class="hour-fill"
                style="height: {pct(h.count, maxOf(stats.online))}%"
              ></span>
              <span class="hour-label">{h.name}</span>
            </div>
          {/each}
        </div>
      </section>
    {/if}

    {#if stats.prime_heat.length === 7}
      <section class="card">
        <h2>Прайм-тайм</h2>
        <p class="muted small">
          Уникальные игроки по дням и часам за 28 дней, в вашем часовом поясе
          ({zoneHint()}).
        </p>
        <div class="heat">
          <span></span>
          {#each Array(24) as _, hour}
            <span class="heat-hour">{String(hour).padStart(2, '0')}</span>
          {/each}
          {#each stats.prime_heat as row, day}
            <span class="heat-day">{WEEKDAYS[day] ?? day}</span>
            {#each row as value, hour}
              <span
                class="heat-cell"
                title="{WEEKDAYS[day] ?? day}, {String(hour).padStart(2, '0')}:00 — {fmtNumber(value)}"
                style="background: rgba(91, 140, 255, {heatAlpha(value)})"
              ></span>
            {/each}
          {/each}
        </div>
      </section>
    {/if}
  {/if}
</div>

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: 900px;
  }

  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  h1 {
    margin: 0;
    font-size: 18px;
    font-weight: 600;
  }

  h2 {
    margin: 0 0 8px;
    font-size: 14px;
    font-weight: 600;
  }

  .head p {
    margin: 2px 0 0;
  }

  .totals {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
  }

  .total {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 14px 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-elev);
  }

  .total .value {
    font-size: 26px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--text);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }

  .row {
    display: grid;
    grid-template-columns: 130px 1fr 70px;
    align-items: center;
    gap: 10px;
    padding: 3px 0;
  }

  .label {
    font-size: 13px;
    color: var(--text-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bar {
    height: 8px;
    border-radius: 4px;
    background: rgba(38, 48, 64, 0.8);
    overflow: hidden;
  }

  .fill {
    display: block;
    height: 100%;
    border-radius: 4px;
    background: var(--accent);
  }

  .num {
    font-size: 12px;
    text-align: right;
    font-variant-numeric: tabular-nums;
    color: var(--text-dim);
  }

  .levels {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 120px;
    padding-top: 6px;
  }

  .level {
    position: relative;
    flex: 1 1 0;
    height: 100%;
    display: flex;
    align-items: flex-end;
    justify-content: center;
  }

  .level-fill {
    width: 100%;
    min-height: 1px;
    border-radius: 2px 2px 0 0;
    background: linear-gradient(180deg, var(--accent), rgba(91, 140, 255, 0.35));
  }

  .level-label {
    position: absolute;
    bottom: -16px;
    font-size: 10px;
    color: var(--text-faint);
  }

  .hours {
    display: flex;
    align-items: flex-end;
    gap: 4px;
    height: 110px;
    padding: 6px 0 18px;
  }

  .hour {
    position: relative;
    flex: 1 1 0;
    height: 100%;
    display: flex;
    align-items: flex-end;
    justify-content: center;
  }

  .hour-fill {
    width: 100%;
    min-height: 1px;
    border-radius: 2px 2px 0 0;
    background: var(--ok);
  }

  .hour-label {
    position: absolute;
    bottom: -16px;
    font-size: 10px;
    color: var(--text-faint);
  }

  .heat {
    display: grid;
    grid-template-columns: 28px repeat(24, minmax(0, 1fr));
    gap: 2px;
    align-items: center;
  }

  .heat-hour,
  .heat-day {
    font-size: 9px;
    color: var(--text-faint);
    text-align: center;
  }

  .heat-cell {
    aspect-ratio: 1 / 1;
    border-radius: 2px;
    background: rgba(38, 48, 64, 0.5);
  }

  .card.error p {
    margin: 0 0 6px;
  }
</style>
