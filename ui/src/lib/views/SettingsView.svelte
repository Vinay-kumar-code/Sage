<script lang="ts">
  import type {
    AppSettings,
    SettingsCoverageReport,
    ThemeMode,
    ThemePalette,
    ToolPermissionMode,
    WindowsSettingEntry
  } from '../types';

  interface Props {
    settings: AppSettings;
    palette: ThemePalette;
    shortcutsStatus: Record<string, string>;
    audioAssets: { id: string; label: string; kind: string; installed: boolean; local: boolean; sizeMb: number; note: string }[];
    settingsCatalog: WindowsSettingEntry[];
    coverage: SettingsCoverageReport | null;
    toolDescriptors: { name: string; category: string; description: string; cloudRequired: boolean }[];
    onPreviewAccent: (hex: string, mode: ThemeMode) => void;
    onSaveSettings: (next: AppSettings) => void;
    onSetAutostart: (enabled: boolean) => void;
    onOpenWinSetting: (uri: string) => void;
    onExportProfile: () => Promise<string>;
    onRequestPower: (action: string) => Promise<string>;
  }

  let {
    settings,
    palette,
    shortcutsStatus,
    audioAssets,
    settingsCatalog,
    coverage,
    toolDescriptors,
    onPreviewAccent,
    onSaveSettings,
    onSetAutostart,
    onOpenWinSetting,
    onExportProfile,
    onRequestPower
  }: Props = $props();

  let draftAccent = $state('#58B994');
  let draftMode: ThemeMode = $state('dark');
  let draftReduced = $state(false);
  let draftFollowWin = $state(false);
  let exportMsg = $state('');
  let powerMsg = $state('');
  let activeCat = $state('All');

  $effect(() => {
    draftAccent = settings.appearance.accentColor;
    draftMode = settings.appearance.themeMode;
    draftReduced = settings.appearance.reducedMotion;
    draftFollowWin = settings.appearance.followWindowsAccent;
  });

  const presets = ['#58B994', '#3B82F6', '#8B5CF6', '#E07A5F', '#F2B84B', '#14B8A6', '#EC4899'];

  function preview(hex: string, mode: ThemeMode = draftMode) {
    draftAccent = hex;
    draftMode = mode;
    onPreviewAccent(hex, mode);
  }

  function applyAppearance() {
    const recent = [draftAccent, ...settings.appearance.recentColors.filter((c) => c.toLowerCase() !== draftAccent.toLowerCase())].slice(0, 8);
    onSaveSettings({
      ...settings,
      appearance: {
        accentColor: draftAccent,
        themeMode: draftMode,
        followWindowsAccent: draftFollowWin,
        reducedMotion: draftReduced,
        recentColors: recent
      }
    });
  }

  function cancelAppearance() {
    draftAccent = settings.appearance.accentColor;
    draftMode = settings.appearance.themeMode;
    draftReduced = settings.appearance.reducedMotion;
    draftFollowWin = settings.appearance.followWindowsAccent;
    onPreviewAccent(settings.appearance.accentColor, settings.appearance.themeMode);
  }

  function setToolPerm(tool: string, mode: ToolPermissionMode) {
    onSaveSettings({
      ...settings,
      toolPermissions: { ...settings.toolPermissions, [tool]: mode }
    });
  }

  let categories = $derived(['All', ...Array.from(new Set(settingsCatalog.map((e) => e.category)))]);
  let visibleCatalog = $derived(
    activeCat === 'All' ? settingsCatalog : settingsCatalog.filter((e) => e.category === activeCat)
  );
</script>

<div class="stack">
  <div>
    <h2 style="margin:0;">Settings & Behavior</h2>
    <p class="subtle" style="margin:2px 0 0;">Accent color updates every open Sage window, menu, timer, and widget in real time (strict blackouts stay pure #000000).</p>
  </div>

  <section class="card stack-sm">
    <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
      <h3 style="margin:0;">Appearance & Accent Color</h3>
      <span class="badge badge-accent">Contrast {palette.contrastRatioOnAccent}:1 ({palette.onAccent})</span>
    </div>

    <div class="row-wrap">
      <input
        type="color"
        value={draftAccent}
        oninput={(e) => preview((e.currentTarget as HTMLInputElement).value)}
        aria-label="Accent color picker"
        style="width:46px; height:36px; border:1px solid var(--border); border-radius:6px; background:none; padding:2px;"
      />
      <input
        class="input mono"
        style="width:120px;"
        value={draftAccent}
        oninput={(e) => {
          const val = (e.currentTarget as HTMLInputElement).value;
          draftAccent = val;
          if (/^#?[0-9a-fA-F]{6}$/.test(val.trim())) {
            onPreviewAccent(val.startsWith('#') ? val : `#${val}`, draftMode);
          }
        }}
        aria-label="Accent HEX value"
      />
      {#each presets as c}
        <button
          type="button"
          class="swatch"
          class:active={draftAccent.toLowerCase() === c.toLowerCase()}
          style={`background:${c};`}
          onclick={() => preview(c)}
          aria-label={`Use accent ${c}`}
        ></button>
      {/each}
      <button class="btn btn-sm" onclick={() => preview('#58B994')}>Reset</button>
    </div>

    <div class="row-wrap">
      <span class="subtle">Theme:</span>
      <button class="btn btn-sm" class:btn-primary={draftMode === 'dark'} onclick={() => preview(draftAccent, 'dark')}>Dark</button>
      <button class="btn btn-sm" class:btn-primary={draftMode === 'light'} onclick={() => preview(draftAccent, 'light')}>Light</button>
      <button class="btn btn-sm" class:btn-primary={draftMode === 'high_contrast'} onclick={() => preview(draftAccent, 'high_contrast')}>High contrast</button>
      <label class="row subtle"><input type="checkbox" bind:checked={draftReduced} /> Reduced motion</label>
      <label class="row subtle"><input type="checkbox" bind:checked={draftFollowWin} /> Match Windows accent</label>
    </div>

    <div class="row" style="justify-content:flex-end;">
      <button class="btn btn-sm" onclick={cancelAppearance}>Cancel preview</button>
      <button class="btn btn-sm btn-primary" onclick={applyAppearance}>Apply across Sage</button>
    </div>
  </section>

  <div class="grid-2">
    <section class="card stack-sm">
      <h3 style="margin:0;">Keyboard Shortcuts</h3>
      <div class="subtle">Default voice session shortcut: <code class="mono">Alt+J</code> (opens compact glass pill and toggles Gemini Live).</div>
      {#each Object.entries(shortcutsStatus) as [k, v]}
        <div class="row" style="justify-content:space-between;">
          <span class="mono" style="font-size:12.5px;">{k}</span>
          <span class="badge" class:badge-warn={v.includes('Conflict') || v.includes('Invalid')}>{v}</span>
        </div>
      {/each}
      <div class="field">
        <label for="voice-sc">Voice toggle shortcut (restart to apply)</label>
        <div class="row">
          <input id="voice-sc" class="input mono" bind:value={settings.shortcuts.voiceToggle} placeholder="Alt+J" />
          <button class="btn btn-sm btn-pill btn-primary" onclick={() => onSaveSettings(settings)}>Save</button>
        </div>
      </div>
    </section>

    <section class="card stack-sm">
      <h3 style="margin:0;">Startup, Storage & Power</h3>
      <label class="row">
        <input
          type="checkbox"
          checked={settings.launchAtSignIn}
          onchange={(e) => onSetAutostart((e.currentTarget as HTMLInputElement).checked)}
        />
        Launch Sage at Windows sign-in (tray)
      </label>
      <div class="subtle">Notes dir: <code class="mono">{settings.notesDir}</code></div>
      <div class="row-wrap">
        <button class="btn btn-sm" onclick={async () => (exportMsg = await onExportProfile())}>Export sanitized profile</button>
        <button class="btn btn-sm" onclick={async () => (powerMsg = await onRequestPower('lock'))}>Test lock challenge</button>
      </div>
      {#if exportMsg}<div class="subtle">{exportMsg}</div>{/if}
      {#if powerMsg}<div class="subtle">{powerMsg}</div>{/if}
    </section>
  </div>

  <section class="card stack-sm">
    <h3 style="margin:0;">Voice & Local Speech Assets</h3>
    <div class="grid-2">
      {#each audioAssets as a}
        <div class="subcard">
          <div class="row" style="justify-content:space-between;">
            <strong>{a.label}</strong>
            <span class="badge" class:badge-accent={a.installed}>{a.installed ? 'Installed' : 'Not installed'}</span>
          </div>
          <div class="subtle">{a.note} {a.sizeMb > 0 ? `(${a.sizeMb} MB)` : ''}</div>
        </div>
      {/each}
    </div>
  </section>

  <section class="card stack-sm">
    <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
      <h3 style="margin:0;">Windows 11 Settings Catalog</h3>
      {#if coverage}
        <span class="badge">
          v{coverage.catalogVersion}: {coverage.directCount} Direct · {coverage.guidedCount} Guided · {coverage.adminRequiredCount} Admin · {coverage.directRatioPct}% direct (target {coverage.targetPct}%)
        </span>
      {/if}
    </div>
    <div class="row-wrap">
      {#each categories as cat}
        <button class="btn btn-sm" class:btn-primary={activeCat === cat} onclick={() => (activeCat = cat)}>{cat}</button>
      {/each}
    </div>
    <div class="grid-2">
      {#each visibleCatalog as entry}
        <div class="subcard">
          <div class="row" style="justify-content:space-between; gap:6px;">
            <strong style="font-size:13px;">{entry.label}</strong>
            <span class="badge" class:badge-accent={entry.support === 'direct'}>{entry.support}</span>
          </div>
          <div class="subtle">{entry.description}</div>
          <div style="margin-top:6px;">
            <button class="btn btn-sm" onclick={() => onOpenWinSetting(entry.settingsUri)}>Open Windows page</button>
          </div>
        </div>
      {/each}
    </div>
  </section>

  <section class="card stack-sm">
    <h3 style="margin:0;">Tool Permissions</h3>
    <div class="grid-2">
      {#each toolDescriptors as t}
        <div class="row subcard" style="justify-content:space-between;">
          <div>
            <div class="mono" style="font-size:12.5px;">{t.name}</div>
            <div class="subtle">{t.cloudRequired ? 'Cloud' : 'Local'}</div>
          </div>
          <select
            class="select"
            style="width:120px;"
            value={settings.toolPermissions[t.name] ?? (t.cloudRequired ? 'ask' : 'automatic')}
            onchange={(e) => setToolPerm(t.name, (e.currentTarget as HTMLSelectElement).value as ToolPermissionMode)}
          >
            <option value="automatic">Automatic</option>
            <option value="ask">Ask</option>
            <option value="disabled">Disabled</option>
          </select>
        </div>
      {/each}
    </div>
  </section>
</div>

<style>
  .stack { display: flex; flex-direction: column; gap: 14px; }
  .stack-sm { display: flex; flex-direction: column; gap: 10px; }
  .swatch { width: 26px; height: 26px; border-radius: 50%; border: 2px solid transparent; padding: 0; }
  .swatch.active { border-color: var(--text); transform: scale(1.08); }
  .subcard { padding: 10px; background: var(--bg-panel); border: 1px solid var(--border); border-radius: var(--radius-sm); }
</style>
