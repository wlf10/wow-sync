<script lang="ts">
  import { onMount } from 'svelte';
  import { disable, enable, isEnabled } from '@tauri-apps/plugin-autostart';
  import { isPermissionGranted, requestPermission } from '@tauri-apps/plugin-notification';
  import { api, isTauri } from '../lib/api';
  import type { Paths, Settings } from '../lib/types';

  let { settings, onSaved }: { settings: Settings | null; onSaved: (s: Settings) => void } =
    $props();

  let form = $state<Settings>({ site: '', auto_upload: true, interval_secs: 300, api_key: '' });
  let paths = $state<Paths | null>(null);
  let saving = $state(false);
  let saved = $state<string | null>(null);
  let error = $state<string | null>(null);
  let autostart = $state(false);
  let autostartBroken = $state(false);
  let showKey = $state(false);

  // The settings arrive from App asynchronously: the form is filled once they
  // are there and is not overwritten by the save response afterwards.
  $effect(() => {
    if (settings) form = { ...settings };
  });

  onMount(() => {
    if (!isTauri()) return;
    void (async () => {
      try {
        paths = await api.paths();
      } catch {
        // The paths are a hint at the bottom of the screen, the UI works without them
      }
      try {
        autostart = await isEnabled();
      } catch {
        autostartBroken = true;
      }
      // macOS/Windows notifications ask for permission once; a refusal does not
      // block uploads — there just will be no pop-up message.
      try {
        if (!(await isPermissionGranted())) await requestPermission();
      } catch {
        /* the plugin is unavailable — stay silent */
      }
    })();
  });

  async function toggleAutostart(next: boolean) {
    if (!isTauri()) return;
    error = null;
    try {
      if (next) await enable();
      else await disable();
      autostart = await isEnabled();
    } catch (e) {
      autostartBroken = true;
      error = `автозапуск недоступен: ${String(e)}`;
    }
  }

  async function save() {
    saving = true;
    saved = null;
    error = null;
    try {
      const next = await api.settingsSave({ ...form });
      form = { ...next };
      onSaved(next);
      saved = 'Настройки сохранены';
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }
</script>

<div class="stack">
  <section class="card">
    <h2>Сайт и автослежение</h2>
    <p class="muted small">Параметры хранятся рядом с историей отправок, в файле settings.json.</p>

    <div class="field">
      <label for="site">Адрес сайта</label>
      <input id="site" type="url" bind:value={form.site} placeholder="https://foragerstats.com" />
      <span class="hint">Файл уходит на <code>{form.site || '—'}/api/sv</code></span>
    </div>

    <div class="field">
      <label class="check">
        <input type="checkbox" bind:checked={form.auto_upload} />
        <span>Следить за SavedVariables и выгружать автоматически</span>
      </label>
      <span class="hint">
        Опрос mtime: файл меняется только на логауте и <code>/reload</code>. Слежение
        выгружает NearbySpy; бои RealmPulse отправляются кнопкой в разделе статуса.
      </span>
    </div>

    <div class="field">
      <label for="interval">Интервал опроса, секунды</label>
      <input
        id="interval"
        type="number"
        min="30"
        max="86400"
        step="30"
        bind:value={form.interval_secs}
        disabled={!form.auto_upload}
      />
      <span class="hint">Не чаще 30 с и не реже раза в сутки.</span>
    </div>

    <div class="field">
      <label class="check">
        <input
          type="checkbox"
          checked={autostart}
          disabled={autostartBroken || !isTauri()}
          onchange={(e) => toggleAutostart(e.currentTarget.checked)}
        />
        <span>Запускать при входе в систему</span>
      </label>
      {#if autostartBroken}
        <span class="hint warn">Автозапуск недоступен в этой сборке.</span>
      {/if}
    </div>
  </section>

  <section class="card">
    <h2>Ключ боевой статистики</h2>
    <p class="muted small">
      Бои аддона RealmPulse уходят на <code>/api/combat/sv</code> по персональному
      ключу <code>rp_…</code> — по нему сайт определяет, чьи это заходы. Ключ
      создаётся на сайте: профиль → API-ключи.
    </p>
    <div class="field">
      <label for="api-key">Ключ rp_…</label>
      <div class="with-button">
        <input
          id="api-key"
          type={showKey ? 'text' : 'password'}
          bind:value={form.api_key}
          placeholder="rp_…"
          autocomplete="off"
          spellcheck="false"
        />
        <button class="ghost" onclick={() => (showKey = !showKey)}>
          {showKey ? 'Скрыть' : 'Показать'}
        </button>
      </div>
      <span class="hint">
        Хранится в открытом виде в локальном settings.json — как и прочие настройки
        приложения.
      </span>
    </div>
  </section>

  <div class="actions">
    <button class="primary" onclick={save} disabled={saving || !isTauri()}>
      {#if saving}<span class="spinner"></span>{/if}
      Сохранить
    </button>
    {#if saved}<span class="badge ok">{saved}</span>{/if}
    {#if error}<span class="badge err">{error}</span>{/if}
  </div>

  {#if paths}
    <section class="card paths">
      <h2>Файлы приложения</h2>
      <div class="line">
        <span class="muted small">История</span>
        <code>{paths.state}</code>
      </div>
      <div class="line">
        <span class="muted small">Настройки</span>
        <code>{paths.settings}</code>
      </div>
      <div class="line">
        <span class="muted small">Сайт по умолчанию</span>
        <code>{paths.site_default}</code>
      </div>
    </section>
  {/if}
</div>

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: 720px;
  }

  h2 {
    margin: 0 0 4px;
    font-size: 14px;
    font-weight: 600;
  }

  p {
    margin: 0 0 12px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 0;
    border-top: 1px solid rgba(38, 48, 64, 0.6);
  }

  .field:first-of-type {
    border-top: none;
    padding-top: 0;
  }

  label {
    font-size: 13px;
    color: var(--text);
  }

  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }

  .check input {
    width: 15px;
    height: 15px;
    accent-color: var(--accent);
  }

  .hint {
    font-size: 12px;
    color: var(--text-faint);
  }

  .hint.warn {
    color: var(--warn);
  }

  .with-button {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .paths .line {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px 0;
  }

  .paths code {
    color: var(--text-dim);
    word-break: break-all;
  }
</style>
