import type { FloatingBarSettings, ThemePalette } from './types';

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
    __SAGE_VIEW__?: 'main' | 'compact' | 'widget' | 'timer_pill' | 'blackout' | 'system_toast' | 'overlay';
    __SAGE_BAR_MODE__?: 'ai' | 'dictation' | 'translate';
    __SAGE_BAR_CONFIG__?: FloatingBarSettings | null;
    __SAGE_WIDGET_ID__?: string;
    __SAGE_TIMER_ID__?: string;
  }
}

export const isTauri = (): boolean => typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__);

export async function invokeCmd<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    throw new Error(`Desktop backend unavailable for '${cmd}' (running in browser preview).`);
  }
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(cmd, args);
}

export async function listenEvent<T>(event: string, cb: (payload: T) => void): Promise<() => void> {
  if (!isTauri()) {
    return () => {};
  }
  const { listen } = await import('@tauri-apps/api/event');
  return listen<T>(event, (e) => cb(e.payload));
}

export function applyPaletteToDom(palette: ThemePalette, reducedMotion: boolean): void {
  const root = document.documentElement;
  root.setAttribute('data-theme', palette.mode);
  root.classList.toggle('reduced-motion', reducedMotion);
  for (const [k, v] of Object.entries(palette.cssVars)) {
    root.style.setProperty(k, v);
  }
}

export function formatDuration(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  if (h > 0) {
    return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${String(rem).padStart(2, '0')}`;
  }
  return `${String(m).padStart(2, '0')}:${String(rem).padStart(2, '0')}`;
}
