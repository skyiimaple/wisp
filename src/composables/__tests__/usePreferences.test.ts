import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  DEFAULT_AUTO_CHECK_CORE_UPDATE,
  DEFAULT_DELAY_TEST_TIMEOUT,
  DEFAULT_DELAY_TEST_URL,
  PREFERENCES_STORAGE_KEY,
  initPreferences,
  resetPreferences,
  updatePreferences,
  usePreferences,
} from '@/composables/usePreferences';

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

describe('usePreferences', () => {
  beforeEach(() => {
    vi.stubGlobal('localStorage', createStorageMock());
    initPreferences();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('provides sensible default delay test url, timeout, and auto update check', () => {
    const { preferences } = usePreferences();
    expect(preferences.value.delayTestUrl).toBe(DEFAULT_DELAY_TEST_URL);
    expect(preferences.value.delayTestTimeout).toBe(DEFAULT_DELAY_TEST_TIMEOUT);
    expect(preferences.value.autoCheckCoreUpdate).toBe(DEFAULT_AUTO_CHECK_CORE_UPDATE);
  });

  it('persists valid preference updates and clamps timeout bounds', () => {
    const updated = updatePreferences({
      delayTestUrl: 'https://cp.cloudflare.com/generate_204',
      delayTestTimeout: 500,
      autoCheckCoreUpdate: false,
    });

    expect(updated.delayTestUrl).toBe('https://cp.cloudflare.com/generate_204');
    expect(updated.delayTestTimeout).toBe(1000);
    expect(updated.autoCheckCoreUpdate).toBe(false);

    const stored = JSON.parse(localStorage.getItem(PREFERENCES_STORAGE_KEY) || '{}');
    expect(stored.delayTestUrl).toBe('https://cp.cloudflare.com/generate_204');
    expect(stored.delayTestTimeout).toBe(1000);
    expect(stored.autoCheckCoreUpdate).toBe(false);
  });

  it('falls back to defaults on invalid URL or corrupted storage and supports reset', () => {
    vi.stubGlobal(
      'localStorage',
      createStorageMock({
        [PREFERENCES_STORAGE_KEY]: JSON.stringify({
          delayTestUrl: 'not-a-valid-url',
          delayTestTimeout: 999999,
        }),
      }),
    );

    initPreferences();
    const { preferences } = usePreferences();
    expect(preferences.value.delayTestUrl).toBe(DEFAULT_DELAY_TEST_URL);
    expect(preferences.value.delayTestTimeout).toBe(15000);

    resetPreferences();
    expect(preferences.value.delayTestUrl).toBe(DEFAULT_DELAY_TEST_URL);
    expect(preferences.value.delayTestTimeout).toBe(DEFAULT_DELAY_TEST_TIMEOUT);
  });
});
