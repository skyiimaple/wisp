import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  THEME_COLOR_STORAGE_KEY,
  THEME_MODE_STORAGE_KEY,
  initTheme,
  setThemeColor,
  setThemeMode,
  useTheme,
} from '@/composables/useTheme';

function createStorageMock(initial: Record<string, string> = {}) {
  const store = new Map<string, string>(Object.entries(initial));
  return {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => {
      store.set(key, value);
    },
    removeItem: (key: string) => {
      store.delete(key);
    },
    clear: () => {
      store.clear();
    },
  };
}

function createDomMock(prefersDark = false) {
  const dataset: Record<string, string> = {};
  const style: Record<string, string> = {};
  return {
    documentElement: {
      dataset,
      style,
    },
    matchMedia: vi.fn().mockReturnValue({
      matches: prefersDark,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    }),
  };
}

describe('useTheme', () => {
  beforeEach(() => {
    const storage = createStorageMock();
    const dom = createDomMock(false);
    vi.stubGlobal('localStorage', storage);
    vi.stubGlobal('document', { documentElement: dom.documentElement });
    vi.stubGlobal('window', { matchMedia: dom.matchMedia });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('defaults to blue accent color and light mode when storage is empty', () => {
    initTheme();
    const { themeColor, themeMode, resolvedMode } = useTheme();

    expect(themeColor.value).toBe('blue');
    expect(themeMode.value).toBe('light');
    expect(resolvedMode.value).toBe('light');
    expect(document.documentElement.dataset.accent).toBe('blue');
    expect(document.documentElement.dataset.mode).toBe('light');
    expect(document.documentElement.style.colorScheme).toBe('light');
  });

  it('updates reactive state, DOM attributes, and localStorage when switching accent color', () => {
    initTheme();
    setThemeColor('emerald');
    const { themeColor } = useTheme();

    expect(themeColor.value).toBe('emerald');
    expect(document.documentElement.dataset.accent).toBe('emerald');
    expect(localStorage.getItem(THEME_COLOR_STORAGE_KEY)).toBe('emerald');
  });

  it('updates resolvedMode, DOM attributes, and localStorage when switching mode', () => {
    initTheme();
    setThemeMode('dark');
    const { themeMode, resolvedMode } = useTheme();

    expect(themeMode.value).toBe('dark');
    expect(resolvedMode.value).toBe('dark');
    expect(document.documentElement.dataset.mode).toBe('dark');
    expect(document.documentElement.style.colorScheme).toBe('dark');
    expect(localStorage.getItem(THEME_MODE_STORAGE_KEY)).toBe('dark');
  });

  it('falls back to blue and light when stored values are invalid', () => {
    const storage = createStorageMock({
      [THEME_COLOR_STORAGE_KEY]: 'invalid-color',
      [THEME_MODE_STORAGE_KEY]: 'invalid-mode',
    });
    vi.stubGlobal('localStorage', storage);

    initTheme();
    const { themeColor, themeMode, resolvedMode } = useTheme();

    expect(themeColor.value).toBe('blue');
    expect(themeMode.value).toBe('light');
    expect(resolvedMode.value).toBe('light');
    expect(document.documentElement.dataset.accent).toBe('blue');
    expect(document.documentElement.dataset.mode).toBe('light');
  });

  it('resolves system mode using prefers-color-scheme media query', () => {
    const dom = createDomMock(true);
    vi.stubGlobal('document', { documentElement: dom.documentElement });
    vi.stubGlobal('window', { matchMedia: dom.matchMedia });
    vi.stubGlobal(
      'localStorage',
      createStorageMock({
        [THEME_COLOR_STORAGE_KEY]: 'violet',
        [THEME_MODE_STORAGE_KEY]: 'system',
      }),
    );

    initTheme();
    const { themeColor, themeMode, resolvedMode } = useTheme();

    expect(themeColor.value).toBe('violet');
    expect(themeMode.value).toBe('system');
    expect(resolvedMode.value).toBe('dark');
    expect(document.documentElement.dataset.accent).toBe('violet');
    expect(document.documentElement.dataset.mode).toBe('dark');
  });
});
