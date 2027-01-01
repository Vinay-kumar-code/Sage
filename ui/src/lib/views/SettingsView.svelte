<script lang="ts">
  import { version as appVersion } from '../../../package.json';
  import type {
    AppSettings,
    DictationStats,
    FloatingBarSettings,
    FloatingBarShape,
    FocusSnapshot,
    RuntimeSnapshot,
    SettingsCoverageReport,
    ThemeMode,
    ThemePalette,
    ToolPermissionMode,
    WindowsSettingEntry
  } from '../types';
  import { formatDuration, invokeCmd } from '../api';
  import CompactBar from './CompactBar.svelte';
  type AuditEntry = {timestamp:string; action:string; decision:string; status:string};
  let audit = $state<AuditEntry[]>([]);
  let auditError = $state('');
  let toolFilter = $state('');
  let inputs = $state<MediaDeviceInfo[]>([]);
  let newApprovedFolder = $state('');
  let micTesting = $state(false);
  let micTestLevel = $state(0);
  let micTestMsg = $state('');
  let micStopFn: (() => void) | null = null;
  let speechTestMsg = $state('');
  let speechTesting = $state(false);
  async function testSpeechModel(provider: 'gemini_dictation' | 'gemini_translation') {
    if (speechTesting) return;
    speechTesting = true;
    const label = provider === 'gemini_dictation' ? 'transcription' : 'translation';
    speechTestMsg = `Testing ${label} handshake…`;
    try {
      const r = await invokeCmd<{ message: string }>('test_provider', {
        provider,
        voice: settings.voice
      });
      speechTestMsg = r.message;
    } catch (e) {
      speechTestMsg = String(e);
    } finally {
      speechTesting = false;
    }
  }
  async function devices() {
    try { inputs = (await navigator.mediaDevices.enumerateDevices()).filter(d => d.kind === 'audioinput' && d.deviceId); }
    catch { inputs = []; }
  }
  async function testMic() {
    if (micTesting) {
      micStopFn?.();
      micStopFn = null;
      micTesting = false;
      micTestLevel = 0;
      return;
    }
    micTestMsg = '';
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: settings.voice.inputDevice ? { deviceId: { exact: settings.voice.inputDevice } } : true
      });
      const ctx = new AudioContext();
      const src = ctx.createMediaStreamSource(stream);
      const analyser = ctx.createAnalyser();
      analyser.fftSize = 256;
      src.connect(analyser);
      const data = new Uint8Array(analyser.frequencyBinCount);
      micTesting = true;
      const timer = window.setInterval(() => {
        analyser.getByteTimeDomainData(data);
        let sum = 0;
        for (let i = 0; i < data.length; i++) {
          const v = (data[i] - 128) / 128;
          sum += v * v;
        }
        micTestLevel = Math.min(1, Math.sqrt(sum / data.length) * 4);
      }, 60);
      const stop = () => {
        window.clearInterval(timer);
        stream.getTracks().forEach(t => t.stop());
        ctx.close().catch(() => {});
        micTesting = false;
        micTestLevel = 0;
        micStopFn = null;
      };
      micStopFn = stop;
      window.setTimeout(stop, 5000);
    } catch (e) {
      micTestMsg = `Microphone test failed: ${String(e)}`;
      micTesting = false;
    }
  }
  const splitList = (value:string) => value.split(',').map(x => x.trim()).filter(Boolean);
  const commonLangs = [
    { label: 'Auto detect', code: '' },
    { label: 'English (India)', code: 'en-IN' },
    { label: 'English (US)', code: 'en-US' },
    { label: 'Hindi', code: 'hi-IN' },
    { label: 'Telugu', code: 'te-IN' },
    { label: 'Tamil', code: 'ta-IN' },
    { label: 'Spanish', code: 'es-ES' },
    { label: 'French', code: 'fr-FR' },
    { label: 'German', code: 'de-DE' },
    { label: 'Japanese', code: 'ja-JP' }
  ];
  interface Props {
    settings: AppSettings;
    focus: FocusSnapshot;
    palette: ThemePalette;
    shortcutsStatus: Record<string, string>;
    audioAssets: { id: string; label: string; kind: string; installed: boolean; local: boolean; sizeMb: number; note: string }[];
    settingsCatalog: WindowsSettingEntry[];
    coverage: SettingsCoverageReport | null;
    toolDescriptors: { name: string; category: string; description: string; cloudRequired: boolean }[];
    dictationStats: DictationStats;
    onPreviewAccent: (hex: string, mode: ThemeMode) => void;
    onSaveSettings: (next: AppSettings) => void;
    onSetToolMode: (mode: import('../types').ToolExecutionMode) => void;
    onStartEyeBreakNow: (next: AppSettings) => Promise<void>;
    onTestSystemAlert: () => Promise<void>;
    onSetAutostart: (enabled: boolean) => void;
    onOpenWinSetting: (uri: string) => void;
    onExportProfile: () => Promise<string>;
    onRequestPower: (action: string) => Promise<string>;
  }

  let {
    settings,
    focus,
    palette,
    shortcutsStatus,
    audioAssets,
    settingsCatalog,
    coverage,
    toolDescriptors,
    dictationStats,
    onPreviewAccent,
    onSaveSettings,
    onSetToolMode,
    onStartEyeBreakNow,
    onTestSystemAlert,
    onSetAutostart,
    onOpenWinSetting,
    onExportProfile,
    onRequestPower
  }: Props = $props();

  let eyeRemaining = $derived(
    Math.max(0, focus.eyeCare.intervalSecs - focus.eyeCare.activeElapsedSecs)
  );

  let draftAccent = $state('#58B994');
  let draftMode: ThemeMode = $state('dark');
  let draftReduced = $state(false);
  let draftFollowWin = $state(false);
  let defaultBar: FloatingBarSettings = {
    shape: 'pill',
    cornerRadius: 999,
    widthPx: 196,
    heightPx: 38,
    opacity: 0.86,
    blur: 24,
    showLabels: false,
    showFeedbackPill: true,
    feedbackMaxWidth: 340,
    position: 'top_center',
    accentTint: true
  };
  let draftBar: FloatingBarSettings = $state({ ...defaultBar });
  let previewBarMode: 'ai' | 'dictation' | 'translate' = $state('dictation');
  let exportMsg = $state('');
  let powerMsg = $state('');
  let activeCat = $state('All');

  const previewRuntime: RuntimeSnapshot = {
    version: appVersion,
    voiceState: 'listening',
    controlMode: 'default',
    liveActive: true,
    liveModel: null,
    liveApiVersion: null,
    sharingActive: false,
    sharingSource: null,
    sharingRecipient: null,
    sharingStartedAt: null,
    activeWindowTitle: null,
    activeProcessName: null,
    lastError: null,
    emergencyStopped: false,
    platform: 'windows-x86_64'
  };

  const shapePresets: { id: FloatingBarShape; label: string; radius: number }[] = [
    { id: 'pill', label: 'Pill', radius: 999 },
    { id: 'rounded', label: 'Rounded', radius: 14 },
    { id: 'squircle', label: 'Squircle', radius: 11 },
    { id: 'sharp', label: 'Sharp', radius: 3 },
    { id: 'notch', label: 'Notch', radius: 16 }
  ];

  $effect(() => {
    draftAccent = settings.appearance.accentColor;
    draftMode = settings.appearance.themeMode;
    draftReduced = settings.appearance.reducedMotion;
    draftFollowWin = settings.appearance.followWindowsAccent;
  });

  $effect(() => {
    draftBar = { ...settings.floatingBar };
  });

  function selectBarShape(shape: FloatingBarShape, radius: number) {
    draftBar = { ...draftBar, shape, cornerRadius: radius };
  }

  function applyBarStyle() {
    onSaveSettings({ ...settings, floatingBar: { ...draftBar } });
  }

  function cancelBarPreview() {
    draftBar = { ...settings.floatingBar };
  }

  function resetBarDefaults() {
    draftBar = { ...defaultBar };
  }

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
          class={['swatch', { 'active': draftAccent.toLowerCase() === c.toLowerCase() }]}
          style={`background:${c};`}
          onclick={() => preview(c)}
          aria-label={`Use accent ${c}`}
        ></button>
      {/each}
      <button class="btn btn-sm" onclick={() => preview('#58B994')}>Reset</button>
    </div>

    <div class="row-wrap">
      <span class="subtle">Theme:</span>
      <button class={['btn btn-sm', { 'btn-primary': draftMode === 'dark' }]} onclick={() => preview(draftAccent, 'dark')}>Dark</button>
      <button class={['btn btn-sm', { 'btn-primary': draftMode === 'light' }]} onclick={() => preview(draftAccent, 'light')}>Light</button>
      <button class={['btn btn-sm', { 'btn-primary': draftMode === 'high_contrast' }]} onclick={() => preview(draftAccent, 'high_contrast')}>High contrast</button>
      <label class="row subtle"><input type="checkbox" bind:checked={draftReduced} /> Reduced motion</label>
      <label class="row subtle"><input type="checkbox" bind:checked={draftFollowWin} /> Match Windows accent</label>
    </div>

    <div class="row" style="justify-content:flex-end;">
      <button class="btn btn-sm" onclick={cancelAppearance}>Cancel preview</button>
      <button class="btn btn-sm btn-primary" onclick={applyAppearance}>Apply across Sage</button>
    </div>
  </section>

  <section class="card stack-sm">
    <div class="row-wrap" style="justify-content:space-between;">
      <div>
        <h3 style="margin:0;">Floating Bar Shape &amp; Live Feedback</h3>
        <div class="subtle">Adjust size, corners, opacity, blur, and live dictation pill with an interactive preview before applying.</div>
      </div>
      <div class="row" style="gap:6px;">
        <button class={['btn btn-sm btn-pill', { 'btn-primary': previewBarMode === 'ai' }]} onclick={() => (previewBarMode = 'ai')}>AI</button>
        <button class={['btn btn-sm btn-pill', { 'btn-primary': previewBarMode === 'dictation' }]} onclick={() => (previewBarMode = 'dictation')}>Dictation</button>
        <button class={['btn btn-sm btn-pill', { 'btn-primary': previewBarMode === 'translate' }]} onclick={() => (previewBarMode = 'translate')}>Translate</button>
      </div>
    </div>

    <div class={['bar-preview-stage', { 'is-bottom': draftBar.position === 'bottom_center', 'is-right': draftBar.position === 'top_right', 'is-notch': draftBar.shape === 'notch' }]}>
      <div class="bar-preview-wrap">
        <CompactBar
          barMode={previewBarMode}
          barConfig={draftBar}
          shortcuts={settings.shortcuts}
          voice={settings.voice}
          toolMode={settings.toolExecutionMode}
          dictation={{
            phase: 'listening',
            mode: previewBarMode === 'translate' ? 'translate' : 'dictation',
            preview:
              previewBarMode === 'translate'
                ? 'Hola, estamos probando la traducción en vivo…'
                : 'Listening smoothly and showing every word live…',
            message: previewBarMode === 'translate' ? 'Translating' : 'Dictating'
          }}
          dictating={previewBarMode !== 'ai'}
          runtime={previewRuntime}
          {focus}
          muted={false}
          preview={true}
          onDictate={() => {}}
          onTranslate={() => {}}
          onCancelDictation={() => {}}
          onCopyText={() => {}}
          onToggleAutoInsert={() => {}}
          onCycleTranslateLang={() => {}}
          onToggleLive={() => {}}
          onToggleMute={() => {}}
          onToggleScreenShare={() => {}}
          onToggleToolMode={() => {}}
          onTogglePills={() => {}}
        />
      </div>
    </div>

    <div class="row-wrap">
      <span class="subtle" style="min-width:48px;">Shape:</span>
      {#each shapePresets as sp}
        <button
          type="button"
          class={['btn btn-sm btn-pill', { 'btn-primary': draftBar.shape === sp.id }]}
          onclick={() => selectBarShape(sp.id, sp.radius)}
        >
          {sp.label}
        </button>
      {/each}
    </div>

    <div class="grid-2">
      <label class="field">Width ({draftBar.widthPx}px)
        <input type="range" min="156" max="320" step="2" bind:value={draftBar.widthPx} />
      </label>
      <label class="field">Height ({draftBar.heightPx}px)
        <input type="range" min="32" max="56" step="1" bind:value={draftBar.heightPx} />
      </label>
      <label class="field">Corner radius ({draftBar.shape === 'pill' ? 'Full' : `${draftBar.cornerRadius}px`})
        <input type="range" min="0" max="28" step="1" disabled={draftBar.shape === 'pill'} bind:value={draftBar.cornerRadius} />
      </label>
      <label class="field">Position
        <select class="select" bind:value={draftBar.position}>
          <option value="top_center">Top center</option>
          <option value="top_right">Top right</option>
          <option value="bottom_center">Bottom center</option>
        </select>
      </label>
      <label class="field">Opacity ({Math.round(draftBar.opacity * 100)}%)
        <input type="range" min="0.35" max="1" step="0.01" bind:value={draftBar.opacity} />
      </label>
      <label class="field">Glass blur ({draftBar.blur}px)
        <input type="range" min="0" max="40" step="1" bind:value={draftBar.blur} />
      </label>
      <label class="field">Feedback pill width ({draftBar.feedbackMaxWidth}px)
        <input type="range" min="220" max="520" step="10" bind:value={draftBar.feedbackMaxWidth} />
      </label>
      <div class="stack-sm" style="justify-content:center; gap:6px;">
        <label class="row subtle"><input type="checkbox" bind:checked={draftBar.showFeedbackPill} /> Show live feedback pill (Dictation &amp; Translate)</label>
        <label class="row subtle"><input type="checkbox" bind:checked={draftBar.showLabels} /> Show short labels inside bar</label>
        <label class="row subtle"><input type="checkbox" bind:checked={draftBar.accentTint} /> Accent border tint</label>
      </div>
    </div>

    <div class="row-wrap" style="justify-content:flex-end;">
      <button class="btn btn-sm" onclick={resetBarDefaults}>Reset defaults</button>
      <button class="btn btn-sm" onclick={cancelBarPreview}>Cancel preview</button>
      <button class="btn btn-sm btn-primary" onclick={applyBarStyle}>Apply bar style</button>
    </div>
  </section>

  <div class="grid-2">
    <section class="card stack-sm">
      <h3 style="margin:0;">Keyboard Shortcuts</h3>
      <div class="subtle">Press a shortcut to start recording and pop up its ultra-compact floating bar. Press the same shortcut again to stop, paste, and auto-close the bar.</div>
      <label class="field">Start / Stop Sage AI voice<input class="input mono" bind:value={settings.shortcuts.voiceToggle}/></label>
      <label class="field">Start / Finish dictation<input class="input mono" bind:value={settings.shortcuts.dictation}/></label>
      <label class="field">Start / Finish translate<input class="input mono" bind:value={settings.shortcuts.translateDictation}/></label>
      <label class="field">Toggle full-screen share<input class="input mono" bind:value={settings.shortcuts.screenPicker}/></label>
      <label class="field">Push to talk<input class="input mono" bind:value={settings.shortcuts.pushToTalk}/></label>
      <label class="field">Emergency stop (closes bars &amp; guides)<input class="input mono" bind:value={settings.shortcuts.emergencyStop}/></label>
      <button class="btn btn-sm btn-primary" onclick={() => onSaveSettings(settings)}>Apply shortcuts</button>
      {#each Object.entries(shortcutsStatus) as [k, v]}
        <div class="row" style="justify-content:space-between;">
          <span class="mono" style="font-size:12.5px;">{k}</span>
          <span class={['badge', { 'badge-warn': v.includes('Conflict') || v.includes('Invalid') }]}>{v}</span>
        </div>
      {/each}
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
      <label class="field">Notes folder<input class="input mono" bind:value={settings.notesDir} placeholder="Default Documents/Sage/Notes"/></label>
      <label class="field">Outputs folder (screenshots, images, exports)<input class="input mono" bind:value={settings.outputDir} placeholder="Default app data Outputs"/></label>
      <div class="stack-sm">
        <div class="subtle">Approved folders (for list_directory and read_text_file):</div>
        <div class="row">
          <input class="input mono" bind:value={newApprovedFolder} placeholder="C:\Users\You\Projects"/>
          <button class="btn btn-sm" onclick={() => {
            const p = newApprovedFolder.trim();
            if (!p || settings.approvedFolders.includes(p)) return;
            const next = { ...settings, approvedFolders: [...settings.approvedFolders, p] };
            newApprovedFolder = '';
            onSaveSettings(next);
          }}>Add</button>
        </div>
        {#if settings.approvedFolders.length > 0}
          <div class="row-wrap">
            {#each settings.approvedFolders as folder}
              <span class="badge">
                <span class="mono">{folder}</span>
                <button type="button" style="border:0;background:none;color:inherit;margin-left:6px;padding:0;" aria-label={`Remove ${folder}`} onclick={() => onSaveSettings({ ...settings, approvedFolders: settings.approvedFolders.filter((f) => f !== folder) })}>×</button>
              </span>
            {/each}
          </div>
        {/if}
      </div>
      <div class="row-wrap">
        <button class="btn btn-sm btn-primary" onclick={() => onSaveSettings(settings)}>Save storage paths</button>
        <button class="btn btn-sm" onclick={async () => (exportMsg = await onExportProfile())}>Export sanitized profile</button>
      </div>
      <h4>Power</h4>
      <div class="subtle">Save your work first. Each action needs confirmation.</div>
      <div class="row-wrap">
        {#each ['lock','sleep','restart','shutdown'] as option}
          <button class="btn btn-sm" onclick={async () => (powerMsg = await onRequestPower(option))}>{option}</button>
        {/each}
      </div>
      {#if exportMsg}<div class="subtle">{exportMsg}</div>{/if}
      {#if powerMsg}<div class="subtle">{powerMsg}</div>{/if}
    </section>
  </div>

  <section class="card stack-sm">
    <div class="row-wrap" style="justify-content:space-between">
      <div class="row-wrap" style="gap:8px;">
        <h3 style="margin:0">Voice & dictation</h3>
        <span class="badge badge-accent">{dictationStats.totalRecords} saved · {dictationStats.totalWords} words</span>
      </div>
      <button class="btn btn-primary btn-sm" onclick={() => onSaveSettings(settings)}>Save voice settings</button>
    </div>
    <div class="subtle">Press {settings.shortcuts.dictation} to dictate or {settings.shortcuts.translateDictation} to live-translate into your target language (defaults to English). Press again to finish.</div>
    <div class="grid-2">
      <label class="field">Translate to (language code)
        <input class="input" placeholder="en · e.g. en, hi, te, es" bind:value={settings.voice.translateTo}/>
      </label>
      <label class="field">Spoken language hint
        <select class="select" value={settings.voice.dictationLanguages[0] ?? ''} onchange={(e) => {
          const code = (e.currentTarget as HTMLSelectElement).value;
          settings.voice.dictationLanguages = code ? [code] : [];
        }}>
          {#each commonLangs as l}<option value={l.code}>{l.label}</option>{/each}
        </select>
      </label>
      <label class="field">Custom language codes (comma separated)
        <input class="input" placeholder="Auto · e.g. en-IN, hi-IN" value={settings.voice.dictationLanguages.join(', ')} onchange={e=>settings.voice.dictationLanguages=splitList(e.currentTarget.value)}/>
      </label>
      <label class="field">Finish after silence
        <select class="select" bind:value={settings.voice.silenceMs}>
          <option value={0}>Manual stop</option><option value={1200}>1.2 seconds</option><option value={2500}>2.5 seconds</option><option value={5000}>5 seconds</option>
        </select>
      </label>
      <label class="field">Vocabulary
        <input class="input" placeholder="Names or terms, comma separated" value={settings.voice.vocabulary.join(', ')} onchange={e=>settings.voice.vocabulary=splitList(e.currentTarget.value)}/>
      </label>
      <label class="row"><input type="checkbox" bind:checked={settings.voice.verbatim}/>Keep filler words</label>
      <label class="row"><input type="checkbox" bind:checked={settings.voice.autoInsert}/>Type into the original field when available</label>
      <label class="row"><input type="checkbox" bind:checked={settings.voice.copyToClipboard}/>Keep transcript on clipboard</label>
      <label class="row"><input type="checkbox" bind:checked={settings.voice.pasteMultiline}/>Preserve newlines via paste (Ctrl+V)</label>
      <label class="row"><input type="checkbox" bind:checked={settings.voice.chimeEnabled}/>Play dictation chimes</label>
      <label class="row"><input type="checkbox" bind:checked={settings.voice.speakCompletions}/>Speak Hermes completion alerts</label>
      <label class="row"><input type="checkbox" bind:checked={settings.focus.timerChimeEnabled}/>Play timer and eye break chimes</label>
    </div>
    <details>
      <summary>Microphone and model IDs</summary>
      <div class="stack-sm" style="padding-top:10px">
        <div class="row-wrap">
          <select class="select" style="flex:1;min-width:180px;" aria-label="Microphone" bind:value={settings.voice.inputDevice}>
            <option value={null}>System microphone</option>
            {#if settings.voice.inputDevice && !inputs.some(d=>d.deviceId===settings.voice.inputDevice)}<option value={settings.voice.inputDevice}>Saved device</option>{/if}
            {#each inputs as device, i}
              <option value={device.deviceId}>{device.label || 'Microphone ' + (i+1)}</option>
            {/each}
          </select>
          <button class="btn btn-sm" onclick={devices}>Find microphones</button>
          <button class={['btn btn-sm', { 'btn-danger': micTesting }]} onclick={testMic}>{micTesting ? 'Stop test' : 'Test mic (5s)'}</button>
        </div>
        {#if micTesting || micTestLevel > 0}<meter min="0" max="1" value={micTestLevel} style="width:100%;" aria-label="Microphone test level"></meter>{/if}
        {#if micTestMsg}<div class="subtle">{micTestMsg}</div>{/if}
        <label class="field">Transcription<input class="input mono" bind:value={settings.voice.dictationModel} placeholder="gemini-transcribe-live-1"/></label>
        <div class="row-wrap" style="gap:6px;">
          <button
            type="button"
            class={['btn btn-sm btn-pill', { 'btn-primary': settings.voice.dictationModel === 'gemini-transcribe-live-1' }]}
            onclick={() => (settings.voice.dictationModel = 'gemini-transcribe-live-1')}
          >gemini-transcribe-live-1</button>
          <button
            type="button"
            class={['btn btn-sm btn-pill', { 'btn-primary': settings.voice.dictationModel === 'gemini-3.5-transcribe-live' }]}
            onclick={() => (settings.voice.dictationModel = 'gemini-3.5-transcribe-live')}
          >gemini-3.5-transcribe-live</button>
        </div>
        <label class="field">Translation<input class="input mono" bind:value={settings.voice.translationModel} placeholder="gemini-4-live-translate"/></label>
        <div class="row-wrap" style="gap:6px;">
          <button
            type="button"
            class={['btn btn-sm btn-pill', { 'btn-primary': settings.voice.translationModel === 'gemini-4-live-translate' }]}
            onclick={() => (settings.voice.translationModel = 'gemini-4-live-translate')}
          >gemini-4-live-translate</button>
          <button
            type="button"
            class={['btn btn-sm btn-pill', { 'btn-primary': settings.voice.translationModel === 'gemini-3.5-live-translate-preview' }]}
            onclick={() => (settings.voice.translationModel = 'gemini-3.5-live-translate-preview')}
          >gemini-3.5-live-translate-preview</button>
        </div>
        <div class="row-wrap" style="gap:6px;">
          <button
            type="button"
            class="btn btn-sm btn-pill"
            disabled={speechTesting || settings.providers.localOnly}
            onclick={() => testSpeechModel('gemini_dictation')}
          >Test transcription</button>
          <button
            type="button"
            class="btn btn-sm btn-pill"
            disabled={speechTesting || settings.providers.localOnly}
            onclick={() => testSpeechModel('gemini_translation')}
          >Test translation</button>
        </div>
        {#if speechTestMsg}<div class="subtle" role="status">{speechTestMsg}</div>{/if}
        <div class="subtle">Dictation defaults to gemini-transcribe-live-1 (with fallback to gemini-3.5-transcribe-live if unavailable). Both workflows connect over v1beta (v1alpha fallback) and simplify unsupported setup fields automatically. Spoken language hints, vocabulary, and filler-word settings apply to Dictation only.</div>
      </div>
    </details>
  </section>

  <section class="card stack-sm" style={settings.focus.strictEyeCareEnabled ? 'border-color: var(--sage-accent-border);' : ''}>
    <div class="row-wrap" style="justify-content:space-between">
      <div>
        <div class="row-wrap" style="gap:8px;">
          <h3 style="margin:0;">20-20-20 Eye Care</h3>
          <span class={['badge', { 'badge-accent': focus.eyeCare.enabled }]}>
            {focus.eyeCare.enabled ? `On · ${formatDuration(eyeRemaining)}` : 'Off'}
          </span>
          <span class="badge">{settings.focus.eyeCareBlankScreen ? 'Blank black' : 'Guided message'}</span>
          <span class={['badge', { 'badge-warn': settings.focus.eyeCareStrictMode }]}>
            {settings.focus.eyeCareStrictMode ? 'Strict lock' : 'Esc can skip'}
          </span>
        </div>
        <div class="subtle">Control screen appearance, strict break locking, and video pause controls independently of normal timers.</div>
      </div>
      <div class="row-wrap">
        <button
          class="btn btn-sm"
          disabled={focus.eyeCare.phase === 'blackout' || (focus.eyeCare.strictMode && focus.eyeCare.phase === 'preparing')}
          onclick={() => onStartEyeBreakNow(settings)}
        >
          Start break now
        </button>
        <button
          class="btn btn-sm btn-primary"
          disabled={focus.eyeCare.phase === 'blackout'}
          onclick={() => onSaveSettings(settings)}
        >
          Save eye-care settings
        </button>
      </div>
    </div>

    <div class="grid-2">
      <label class="row">
        <input type="checkbox" bind:checked={settings.focus.strictEyeCareEnabled} disabled={focus.eyeCare.phase === 'blackout'}/>
        Enable 20-20-20 Eye Care timer
      </label>
      <label class="row">
        <input type="checkbox" bind:checked={settings.focus.eyeCareBlankScreen}/>
        Blank black screen (hide countdown text)
      </label>
      <label class="row">
        <input type="checkbox" bind:checked={settings.focus.eyeCareStrictMode} disabled={focus.eyeCare.phase === 'blackout' && focus.eyeCare.strictMode}/>
        Strict mode (no stopping the break early)
      </label>
      <label class="row">
        <input type="checkbox" bind:checked={settings.focus.eyeCareAllowMediaPause}/>
        Allow video pause &amp; mute buttons/keys during break
      </label>
      <label class="row">
        <input type="checkbox" bind:checked={settings.focus.timerChimeEnabled}/>
        Play timer and eye break chimes
      </label>
      <div></div>
      <label class="field">Work interval (minutes)
        <input
          class="input"
          type="number"
          min="1"
          max="180"
          value={Math.max(1, Math.round(settings.focus.eyeCareIntervalSecs / 60))}
          onchange={(e) => {
            const mins = Math.min(180, Math.max(1, Number((e.currentTarget as HTMLInputElement).value) || 20));
            settings.focus.eyeCareIntervalSecs = mins * 60;
          }}
        />
      </label>
      <label class="field">Break duration (seconds)
        <input class="input" type="number" min="5" max="300" bind:value={settings.focus.eyeCareBreakSecs}/>
      </label>
      <label class="field">Warning before break (seconds, 0 = off)
        <input class="input" type="number" min="0" max="120" bind:value={settings.focus.eyeCareWarningSecs}/>
      </label>
      <div class="subcard subtle" style="display:flex;align-items:center;font-size:12px;">
        Completed: {focus.eyeCare.completedBreaks} · Interrupted: {focus.eyeCare.interruptedBreaks}
      </div>
    </div>

    {#if settings.focus.eyeCareStrictMode}
      <div class="subcard" style="border-color: rgba(244,190,88,0.55); color: var(--warn); font-size:12.5px;">
        <strong>Strict mode is on:</strong> Once the break starts, Esc, Skip, Reset, and window close are locked until all {settings.focus.eyeCareBreakSecs} seconds complete.
        {#if settings.focus.eyeCareAllowMediaPause}
          Media Play/Pause, Volume keys, Space, and subtle hover Pause/Play &amp; Mute buttons still work so you can pause a playing video without ending the black screen.
        {:else}
          Media buttons and keys are also locked during the break.
        {/if}
      </div>
    {:else}
      <div class="subtle" style="font-size:12.5px;">
        Flexible mode: Press Esc during the break if you need to return to your screen early.
      </div>
    {/if}
  </section>

  <section class="card stack-sm">
    <div class="row-wrap" style="justify-content:space-between">
      <div>
        <h3 style="margin:0;">System health alerts</h3>
        <div class="subtle">Alerts float in the top-right corner, auto-close after 10 seconds, and play a notification sound.</div>
      </div>
      <div class="row-wrap">
        <button class="btn btn-sm" onclick={onTestSystemAlert}>Test alert (10s)</button>
        <button class="btn btn-sm btn-primary" onclick={() => onSaveSettings(settings)}>Save alerts</button>
      </div>
    </div>
    <div class="grid-2">
      <label class="row"><input type="checkbox" bind:checked={settings.focus.healthAlertsEnabled}/>Enable battery, RAM, CPU & thermal alerts</label>
      <label class="row"><input type="checkbox" bind:checked={settings.focus.quietHoursEnabled}/>Silence alerts during quiet hours</label>
      <label class="field">Low battery (%)<input class="input" type="number" min="5" max="50" bind:value={settings.focus.batteryLowPct}/></label>
      <label class="field">Full battery (%)<input class="input" type="number" min="60" max="100" bind:value={settings.focus.batteryFullPct}/></label>
      <label class="field">High RAM (%)<input class="input" type="number" min="50" max="99" bind:value={settings.focus.highRamPct}/></label>
      <label class="field">High CPU sustained (%)<input class="input" type="number" min="50" max="100" bind:value={settings.focus.highCpuPct}/></label>
      <label class="field">High temperature (°C)<input class="input" type="number" min="60" max="110" bind:value={settings.focus.highTempC}/></label>
      <label class="field">Quiet hours start<input class="input mono" placeholder="22:00" bind:value={settings.focus.quietHoursStart}/></label>
      <label class="field">Quiet hours end<input class="input mono" placeholder="07:00" bind:value={settings.focus.quietHoursEnd}/></label>
    </div>
  </section>

  <section class="card stack-sm" style={settings.toolExecutionMode === 'turbo' ? 'border-color: rgba(244,190,88,0.65);' : ''}>
    <div class="row-wrap" style="justify-content:space-between">
      <div>
        <h3 style="margin:0;">Tool execution mode & permissions</h3>
        <div class="subtle">Choose whether Sage asks for safety consent or runs every tool call immediately.</div>
      </div>
      <div class="row" style="gap:6px;">
        <button
          class={['btn btn-sm btn-pill', { 'btn-primary': settings.toolExecutionMode === 'normal' }]}
          onclick={() => onSetToolMode('normal')}
        >
          Normal
        </button>
        <button
          class={['btn btn-sm btn-pill', { 'btn-danger': settings.toolExecutionMode === 'turbo' }]}
          onclick={() => onSetToolMode('turbo')}
        >
          Turbo
        </button>
      </div>
    </div>
    {#if settings.toolExecutionMode === 'turbo'}
      <div class="subcard" style="border-color: rgba(244,190,88,0.6); color: var(--warn);">
        <strong>Turbo mode is active:</strong> Sage runs all tool calls (including power actions, file writes, clipboard, screen sharing, and MCP tools) immediately with zero approval prompts. Offline mode and 20-20-20 eye-care blackout still apply.
      </div>
    {:else}
      <div class="subtle"><strong>Normal mode is active:</strong> Sage asks before sensitive actions. Power actions and Hermes approvals always require confirmation when enabled.</div>
    {/if}
    <div class="row-wrap" style="justify-content:space-between">
      <span class="subtle">Per-tool rules (used in Normal mode)</span>
      <input class="input" style="max-width:230px" placeholder="Find a tool" bind:value={toolFilter}/>
    </div>
    <details>
      <summary>Recent activity</summary>
      <button class="btn btn-sm" onclick={async () => {try { audit=await invokeCmd('list_audit'); auditError=''; }catch(e){auditError=String(e)}}}>Load last 100</button>
      <div class="subtle">{auditError}</div>
      <div style="overflow:auto;max-height:240px">
        {#each audit as item}
          <div class="row-wrap subcard"><span class="subtle">{new Date(item.timestamp).toLocaleString()}</span><strong>{item.action}</strong> {item.decision} · {item.status}</div>
        {/each}
      </div>
    </details>
    <div class="grid-2">
      {#each toolDescriptors.filter(t=>t.name.toLowerCase().includes(toolFilter.toLowerCase())) as t}
        <div class="row subcard" style="justify-content:space-between;">
          <div>
            <div class="mono" style="font-size:12.5px;">{t.name}</div>
            <div class="subtle">{t.cloudRequired ? 'Cloud' : 'Local'}</div>
          </div>
          <select
            class="select"
            style="width:120px;"
            value={settings.toolPermissions[t.name] ?? 'ask'}
            onchange={(e) => setToolPerm(t.name, (e.currentTarget as HTMLSelectElement).value as ToolPermissionMode)}
          >
            <option value="automatic" disabled={['power_control','respond_hermes_approval'].includes(t.name)}>Auto</option>
            <option value="ask">Confirm</option>
            <option value="disabled">Disabled</option>
          </select>
        </div>
      {/each}
    </div>
  </section>

  <section class="card stack-sm">
    <h3 style="margin:0;">Local speech assets</h3>
    <div class="grid-2">
      {#each audioAssets as a}
        <div class="subcard">
          <div class="row" style="justify-content:space-between;">
            <strong>{a.label}</strong>
            <span class={['badge', { 'badge-accent': a.installed }]}>{a.installed ? 'Installed' : 'Not installed'}</span>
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
        <button class={['btn btn-sm', { 'btn-primary': activeCat === cat }]} onclick={() => (activeCat = cat)}>{cat}</button>
      {/each}
    </div>
    <div class="grid-2">
      {#each visibleCatalog as entry}
        <div class="subcard">
          <div class="row" style="justify-content:space-between; gap:6px;">
            <strong style="font-size:13px;">{entry.label}</strong>
            <span class={['badge', { 'badge-accent': entry.support === 'direct' }]}>{entry.support}</span>
          </div>
          <div class="subtle">{entry.description}</div>
          <div style="margin-top:6px;">
            <button class="btn btn-sm" onclick={() => onOpenWinSetting(entry.settingsUri)}>Open Windows page</button>
          </div>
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
  .bar-preview-stage {
    min-height: 152px;
    border-radius: 14px;
    border: 1px solid var(--border);
    background:
      radial-gradient(60% 80% at 20% 15%, rgba(var(--sage-accent-rgb), 0.25), transparent 65%),
      radial-gradient(50% 70% at 85% 80%, rgba(56, 189, 248, 0.18), transparent 65%),
      linear-gradient(145deg, #10181d, #1c242b 55%, #0c1216);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 12px 14px;
    overflow: hidden;
  }
  .bar-preview-stage.is-notch { padding-top: 0; }
  .bar-preview-stage.is-bottom { align-items: flex-end; }
  .bar-preview-stage.is-right { justify-content: flex-end; }
  .bar-preview-wrap { max-width: 100%; }
</style>
