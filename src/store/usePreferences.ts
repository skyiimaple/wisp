import { ref } from 'vue';
import { PREFERENCES_STORAGE_KEY } from '@/constants/storage';

export interface IWispPreferences {
  delayTestUrl: string;
  delayTestTimeout: number;
  autoCheckCoreUpdate: boolean;
}

export { PREFERENCES_STORAGE_KEY };
export const DEFAULT_DELAY_TEST_URL = 'https://www.gstatic.com/generate_204';
export const DEFAULT_DELAY_TEST_TIMEOUT = 5000;
export const DEFAULT_AUTO_CHECK_CORE_UPDATE = true;

export const DELAY_TEST_PRESETS = [
  { label: 'Google 204', url: 'https://www.gstatic.com/generate_204' },
  { label: 'Cloudflare', url: 'https://cp.cloudflare.com/generate_204' },
  { label: 'GitHub', url: 'https://github.com/favicon.ico' },
] as const;

const preferences = ref<IWispPreferences>({
  delayTestUrl: DEFAULT_DELAY_TEST_URL,
  delayTestTimeout: DEFAULT_DELAY_TEST_TIMEOUT,
  autoCheckCoreUpdate: DEFAULT_AUTO_CHECK_CORE_UPDATE,
});

function isValidHttpUrl(url: string): boolean {
  try {
    const parsed = new URL(url.trim());
    return parsed.protocol === 'http:' || parsed.protocol === 'https:';
  } catch {
    return false;
  }
}

function clampTimeout(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_DELAY_TEST_TIMEOUT;
  return Math.min(15000, Math.max(1000, Math.round(value)));
}

function normalizePreferences(raw: Partial<IWispPreferences> | null | undefined): IWispPreferences {
  const url =
    typeof raw?.delayTestUrl === 'string' && isValidHttpUrl(raw.delayTestUrl)
      ? raw.delayTestUrl.trim()
      : DEFAULT_DELAY_TEST_URL;
  const timeout =
    typeof raw?.delayTestTimeout === 'number'
      ? clampTimeout(raw.delayTestTimeout)
      : DEFAULT_DELAY_TEST_TIMEOUT;
  const autoCheckCoreUpdate =
    typeof raw?.autoCheckCoreUpdate === 'boolean'
      ? raw.autoCheckCoreUpdate
      : DEFAULT_AUTO_CHECK_CORE_UPDATE;
  return {
    delayTestUrl: url,
    delayTestTimeout: timeout,
    autoCheckCoreUpdate,
  };
}

function readStorage(): string | null {
  try {
    if (typeof localStorage === 'undefined') return null;
    return localStorage.getItem(PREFERENCES_STORAGE_KEY);
  } catch {
    return null;
  }
}

function writeStorage(value: IWispPreferences): void {
  try {
    if (typeof localStorage === 'undefined') return;
    localStorage.setItem(PREFERENCES_STORAGE_KEY, JSON.stringify(value));
  } catch {
    // Ignore storage errors
  }
}

export function initPreferences(): void {
  const raw = readStorage();
  if (!raw) {
    preferences.value = {
      delayTestUrl: DEFAULT_DELAY_TEST_URL,
      delayTestTimeout: DEFAULT_DELAY_TEST_TIMEOUT,
      autoCheckCoreUpdate: DEFAULT_AUTO_CHECK_CORE_UPDATE,
    };
    return;
  }
  try {
    const parsed = JSON.parse(raw) as Partial<IWispPreferences>;
    preferences.value = normalizePreferences(parsed);
  } catch {
    preferences.value = {
      delayTestUrl: DEFAULT_DELAY_TEST_URL,
      delayTestTimeout: DEFAULT_DELAY_TEST_TIMEOUT,
      autoCheckCoreUpdate: DEFAULT_AUTO_CHECK_CORE_UPDATE,
    };
  }
}

export function updatePreferences(partial: Partial<IWispPreferences>): IWispPreferences {
  const next = normalizePreferences({
    ...preferences.value,
    ...partial,
  });
  preferences.value = next;
  writeStorage(next);
  return next;
}

export function resetPreferences(): IWispPreferences {
  const next: IWispPreferences = {
    delayTestUrl: DEFAULT_DELAY_TEST_URL,
    delayTestTimeout: DEFAULT_DELAY_TEST_TIMEOUT,
    autoCheckCoreUpdate: DEFAULT_AUTO_CHECK_CORE_UPDATE,
  };
  preferences.value = next;
  writeStorage(next);
  return next;
}

export function usePreferences() {
  return {
    preferences,
    initPreferences,
    updatePreferences,
    resetPreferences,
  };
}
