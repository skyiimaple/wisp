import { computed, ref } from 'vue';
import { THEME_COLOR_STORAGE_KEY, THEME_MODE_STORAGE_KEY } from '@/constants/storage';
import type { ThemeColorId, ThemeMode } from '@/types';

export { THEME_COLOR_STORAGE_KEY, THEME_MODE_STORAGE_KEY };

export interface IThemeColorOption {
  id: ThemeColorId;
  label: string;
  swatch: string;
  darkSwatch: string;
}

export interface IThemeModeOption {
  id: ThemeMode;
  label: string;
}

export const THEME_COLORS: IThemeColorOption[] = [
  { id: 'blue', label: '静谧蓝', swatch: '#2563EB', darkSwatch: '#3B82F6' },
  { id: 'cyan', label: '晴空青', swatch: '#0891B2', darkSwatch: '#06B6D4' },
  { id: 'emerald', label: '青碧绿', swatch: '#059669', darkSwatch: '#10B981' },
  { id: 'violet', label: '暮光紫', swatch: '#7C3AED', darkSwatch: '#8B5CF6' },
  { id: 'rose', label: '绯樱粉', swatch: '#E11D48', darkSwatch: '#F43F5E' },
  { id: 'orange', label: '珊瑚橙', swatch: '#EA580C', darkSwatch: '#F97316' },
];

export const THEME_MODES: IThemeModeOption[] = [
  { id: 'light', label: '浅色' },
  { id: 'dark', label: '深色' },
  { id: 'system', label: '跟随系统' },
];

const VALID_COLORS = new Set<ThemeColorId>(THEME_COLORS.map((c) => c.id));
const VALID_MODES = new Set<ThemeMode>(THEME_MODES.map((m) => m.id));

const themeColor = ref<ThemeColorId>('blue');
const themeMode = ref<ThemeMode>('light');
const systemPrefersDark = ref(false);

let mediaQueryList: MediaQueryList | null = null;
let mediaListenerBound = false;

const resolvedMode = computed<'light' | 'dark'>(() => {
  if (themeMode.value === 'system') {
    return systemPrefersDark.value ? 'dark' : 'light';
  }
  return themeMode.value;
});

function isValidThemeColor(value: string | null): value is ThemeColorId {
  return value !== null && VALID_COLORS.has(value as ThemeColorId);
}

function isValidThemeMode(value: string | null): value is ThemeMode {
  return value !== null && VALID_MODES.has(value as ThemeMode);
}

function readStorage(key: string): string | null {
  try {
    if (typeof localStorage === 'undefined') return null;
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeStorage(key: string, value: string): void {
  try {
    if (typeof localStorage === 'undefined') return;
    localStorage.setItem(key, value);
  } catch {
    // Ignore storage quota or private mode errors
  }
}

function handleMediaChange(event: MediaQueryListEvent) {
  systemPrefersDark.value = event.matches;
  applyThemeToDom();
}

export function applyThemeToDom(): void {
  if (typeof document === 'undefined' || !document.documentElement) return;
  const root = document.documentElement;
  const mode = resolvedMode.value;
  root.dataset.accent = themeColor.value;
  root.dataset.mode = mode;
  root.style.colorScheme = mode;

  if (typeof document.querySelector === 'function') {
    const meta = document.querySelector('meta[name="theme-color"]');
    if (meta) {
      const color = THEME_COLORS.find((c) => c.id === themeColor.value) ?? THEME_COLORS[0];
      meta.setAttribute('content', mode === 'dark' ? color.darkSwatch : color.swatch);
    }
  }
}

export function initTheme(): void {
  const storedColor = readStorage(THEME_COLOR_STORAGE_KEY);
  const storedMode = readStorage(THEME_MODE_STORAGE_KEY);

  themeColor.value = isValidThemeColor(storedColor) ? storedColor : 'blue';
  themeMode.value = isValidThemeMode(storedMode) ? storedMode : 'light';

  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    mediaQueryList = window.matchMedia('(prefers-color-scheme: dark)');
    systemPrefersDark.value = Boolean(mediaQueryList.matches);
    if (!mediaListenerBound && typeof mediaQueryList.addEventListener === 'function') {
      mediaQueryList.addEventListener('change', handleMediaChange);
      mediaListenerBound = true;
    }
  } else {
    systemPrefersDark.value = false;
  }

  applyThemeToDom();
}

export function setThemeColor(color: ThemeColorId): void {
  const nextColor: ThemeColorId = isValidThemeColor(color) ? color : 'blue';
  themeColor.value = nextColor;
  writeStorage(THEME_COLOR_STORAGE_KEY, nextColor);
  applyThemeToDom();
}

export function setThemeMode(mode: ThemeMode): void {
  const nextMode: ThemeMode = isValidThemeMode(mode) ? mode : 'light';
  themeMode.value = nextMode;
  writeStorage(THEME_MODE_STORAGE_KEY, nextMode);
  applyThemeToDom();
}

export function cycleThemeMode(): void {
  const order: ThemeMode[] = ['light', 'dark', 'system'];
  const idx = order.indexOf(themeMode.value);
  setThemeMode(order[(idx + 1) % order.length]);
}

export function useTheme() {
  return {
    themeColor,
    themeMode,
    resolvedMode,
    setThemeColor,
    setThemeMode,
    cycleThemeMode,
    initTheme,
  };
}
