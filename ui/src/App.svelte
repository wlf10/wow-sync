<script lang="ts">
  import { onMount } from 'svelte';
  import StatusScreen from './screens/StatusScreen.svelte';
  import StatsScreen from './screens/StatsScreen.svelte';
  import SettingsScreen from './screens/SettingsScreen.svelte';
  import { api, isTauri, onSettingsChanged } from './lib/api';
  import type { Settings } from './lib/types';

  // Stats is the landing tab: uploading is a once-a-day action, looking at the
  // server is what the window is opened for.
  let tab = $state<'stats' | 'upload' | 'settings'>('stats');
  let settings = $state<Settings | null>(null);
  let outside = $state(false);

  onMount(() => {
    let off: (() => void) | undefined;
    void (async () => {
      // Without Tauri (a plain `npm run dev` in the browser) the commands are
      // unavailable: we say so honestly instead of showing empty cards.
      if (!isTauri()) {
        outside = true;
        return;
      }
      try {
        settings = await api.settingsLoad();
      } catch {
        outside = true;
        return;
      }
      off = await onSettingsChanged((s) => {
        settings = s;
      });
    })();
    return () => off?.();
  });
</script>

<div class="shell">
  <header class="topbar">
    <div class="brand">
      <span class="logo">wrp</span>
      <strong>RealmPulse</strong>
    </div>
    <nav class="tabs">
      <button class="tab" class:active={tab === 'stats'} onclick={() => (tab = 'stats')}>
        Статистика
      </button>
      <button class="tab" class:active={tab === 'upload'} onclick={() => (tab = 'upload')}>
        Выгрузка
      </button>
      <button class="tab" class:active={tab === 'settings'} onclick={() => (tab = 'settings')}>
        Настройки
      </button>
    </nav>
  </header>

  {#if outside}
    <div class="notice">
      Окно открыто вне Tauri: команды недоступны. Интерфейс можно смотреть, но
      данные появятся только в собранном приложении.
    </div>
  {/if}

  <main>
    {#if tab === 'stats'}
      <StatsScreen {settings} />
    {:else if tab === 'upload'}
      <StatusScreen {settings} />
    {:else}
      <SettingsScreen {settings} onSaved={(s) => (settings = s)} />
    {/if}
  </main>
</div>

<style>
  .shell {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 20px;
    border-bottom: 1px solid var(--border);
    background: var(--bg-elev);
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 14px;
  }

  .logo {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 7px;
    background: linear-gradient(140deg, var(--accent), #2c4fd6);
    color: #08101c;
    font-weight: 800;
    font-size: 12px;
    letter-spacing: -0.02em;
  }

  .tabs {
    display: flex;
    gap: 4px;
    background: var(--bg);
    padding: 3px;
    border-radius: 9px;
    border: 1px solid var(--border);
  }

  .tab {
    border: none;
    background: transparent;
    padding: 6px 16px;
    border-radius: 7px;
    color: var(--text-dim);
  }

  .tab:hover:not(.active) {
    background: var(--bg-elev-2);
    color: var(--text);
  }

  .tab.active {
    background: var(--bg-elev-2);
    color: var(--text);
    box-shadow: inset 0 0 0 1px var(--border-strong);
  }

  .notice {
    margin: 12px 20px 0;
    padding: 10px 14px;
    border-radius: 8px;
    background: rgba(240, 180, 41, 0.1);
    border: 1px solid rgba(240, 180, 41, 0.3);
    color: var(--warn);
    font-size: 13px;
  }

  main {
    flex: 1;
    overflow: auto;
    padding: 18px 20px 28px;
  }
</style>
