<script lang="ts">
  // Server statistics — the same aggregates the site front page and the addon's
  // server window show. The data comes from GET /api/stats, which the site
  // caches for a minute, so a manual refresh is cheap.
  import { onMount } from 'svelte';
  import { api, isTauri } from '../lib/api';
  import { cachedStats, rememberStats, statsAreFresh } from '../lib/statsCache';
  import { fmtNumber } from '../lib/format';
  import type { Kv, Stats } from '../lib/types';

  // The site address and the last sync time belong to the sync tab; here only
  // the data itself and how old it is.

  // The last snapshot is shown immediately; the refresh runs silently and only
  // the small "обновляется…" hint betrays it. A blank "Загрузка…" on every tab
  // switch was the actual complaint: a cold site cache answers in ~4 s.
  const initial = cachedStats();
  let stats = $state<Stats | null>(initial);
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

  async function load() {
    if (!isTauri()) return;
    error = null;
    try {
      const fresh = await api.stats(zoneHint());
      stats = fresh;
      rememberStats(fresh);
    } catch (e) {
      // A failed refresh keeps the previous numbers visible: stale data with a
      // visible error beats an empty screen.
      error = String(e);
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

  // Hourly online is drawn as the site draws it: a gold line with a soft fill.
  // Coordinates are normalised to 0..100 so the SVG stretches to any width
  // without distorting the stroke (vector-effect keeps the line 2px).
  const onlineMax = $derived(maxOf(stats?.online ?? []));

  /** Bucket key from "01.12 16:00" — day*24+hour, enough to spot gaps. */
  function bucketKey(name: string): number | null {
    const m = /^(\d{1,2})\.(\d{1,2})\s+(\d{1,2}):\d{2}$/.exec(name);
    if (!m) return null;
    return parseInt(m[1], 10) * 24 + parseInt(m[3], 10);
  }

  type Segment = { line: string; area: string };

  // A straight line between 18:00 and 21:00 would claim data that was never
  // collected: those hours simply had no upload. So the curve is split into
  // segments wherever consecutive buckets are more than an hour apart.
  const onlineSegments = $derived.by<Segment[]>(() => {
    const list = stats?.online ?? [];
    if (list.length === 0 || onlineMax <= 0) return [];
    const n = list.length;
    const x = (i: number) => (n <= 1 ? 0 : (i / (n - 1)) * 100);
    // 3% top padding: the peak sat exactly on the border and the 2px stroke
    // was clipped by half.
    const y = (count: number) => 97 - (count / onlineMax) * 94;

    const segments: Segment[] = [];
    let run: { x: number; y: number }[] = [];
    const flush = () => {
      if (run.length === 0) return;
      if (run.length === 1) {
        // Одинокая точка: рисуем короткий штрих, иначе её не видно.
        const p = run[0];
        segments.push({
          line: `${(p.x - 0.4).toFixed(2)},${p.y.toFixed(2)} ${(p.x + 0.4).toFixed(2)},${p.y.toFixed(2)}`,
          area: ''
        });
      } else {
        const line = run.map((p) => `${p.x.toFixed(2)},${p.y.toFixed(2)}`).join(' ');
        const first = run[0];
        const last = run[run.length - 1];
        segments.push({
          line,
          area: `${first.x.toFixed(2)},100 ${line} ${last.x.toFixed(2)},100`
        });
      }
      run = [];
    };

    list.forEach((bucket, i) => {
      const key = bucketKey(bucket.name);
      const prevKey = i > 0 ? bucketKey(list[i - 1].name) : null;
      if (i > 0 && key !== null && prevKey !== null && key - prevKey > 1) flush();
      run.push({ x: x(i), y: y(bucket.count) });
    });
    flush();
    return segments;
  });
  /** The site sends bucket names as "01.12 16:00"; the axis needs the hour. */
  function hourLabel(name: string): string {
    const m = /(\d{1,2}):\d{2}$/.exec(name);
    return m ? m[1] : name;
  }

  // Every nth hour label, so they never collide on a narrow window.
  const onlineStep = $derived(Math.max(1, Math.ceil((stats?.online.length ?? 0) / 8)));
  const levelsMax = $derived(maxOf(stats?.levels ?? []));
  const factionsTotal = $derived(
    (stats?.factions ?? []).reduce((sum, kv) => sum + kv.count, 0)
  );
</script>

<div class="stack">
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

    <div class="grid">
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
        <h2>
          Онлайн по часам
          <span class="muted small">(24 ч, уникальных игроков)</span>
        </h2>
        <div class="plot-wrap">
          <!-- Подписи шкалы отдельной колонкой: абсолютное позиционирование
               цепляло ноль за границу графика и его не было видно. -->
          <div class="yaxis">
            <span>{fmtNumber(onlineMax)}</span>
            <span>{fmtNumber(Math.round(onlineMax / 2))}</span>
            <span>0</span>
          </div>
          <div class="plot">
            <svg class="plot-svg" viewBox="0 0 100 100" preserveAspectRatio="none">
              {#each [0, 25, 50, 75, 100] as gy}
                <line class="grid" x1="0" y1={gy} x2="100" y2={gy} />
              {/each}
              {#each onlineSegments as seg, i (i)}
                {#if seg.area}
                  <polyline class="area" points={seg.area} />
                {/if}
                <polyline class="line" points={seg.line} />
              {/each}
            </svg>
          </div>
        </div>
        <div class="xlabels">
          {#each stats.online as h, i (h.name)}
            {#if i % onlineStep === 0 || i === stats.online.length - 1}
              <span>{hourLabel(h.name)}</span>
            {:else}
              <span></span>
            {/if}
          {/each}
        </div>
      </section>
      {/if}
    </div>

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
  /* The window is often maximised: the layout has to fill it instead of
     leaving a narrow column on the left. */
  .stack {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  h2 {
    margin: 0 0 8px;
    font-size: 14px;
    font-weight: 600;
  }

  .totals {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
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

  /* auto-fit: two columns on a normal window, more when it is stretched. */
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(340px, 1fr));
    gap: 12px;
    align-items: start;
  }

  .row {
    display: grid;
    grid-template-columns: minmax(110px, 170px) 1fr 72px;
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

  /* Chart card: the plot stretches, labels stay HTML so they are never
     distorted by the SVG scaling. */
  .plot-wrap {
    display: flex;
    gap: 8px;
    align-items: stretch;
  }

  .yaxis {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    min-width: 44px;
    padding-bottom: 1px;
    font-size: 10px;
    color: var(--text-faint);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .plot {
    flex: 1 1 auto;
    height: 180px;
    border-left: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
  }

  .plot-svg {
    width: 100%;
    height: 100%;
    display: block;
  }

  .grid {
    stroke: rgba(255, 255, 255, 0.06);
    stroke-width: 1;
    vector-effect: non-scaling-stroke;
  }

  .line {
    fill: none;
    stroke: #f0b90b;
    stroke-width: 2;
    stroke-linejoin: round;
    stroke-linecap: round;
    vector-effect: non-scaling-stroke;
  }

  .area {
    fill: rgba(240, 185, 11, 0.15);
    stroke: none;
  }

  .xlabels {
    display: flex;
    justify-content: space-between;
    margin-top: 4px;
    font-size: 10px;
    color: var(--text-faint);
    font-variant-numeric: tabular-nums;
  }

  /* Cells keep a fixed height and stretch horizontally instead: on a
     maximised window the grid fills the card, and the rows stay compact. */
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
    height: 26px;
    border-radius: 3px;
    background: rgba(38, 48, 64, 0.5);
  }

  .card.error p {
    margin: 0 0 6px;
  }
</style>