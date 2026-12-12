import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ACTIVE_BACKEND_STORAGE_KEY,
  BACKENDS_STORAGE_KEY,
  LOCAL_BACKEND_ID,
  formatBackendUrl,
  initBackends,
  removeBackend,
  setActiveBackend,
  upsertBackend,
  useBackends,
} from '@/store/useBackends';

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

describe('useBackends', () => {
  beforeEach(() => {
    vi.stubGlobal('localStorage', createStorageMock());
    vi.stubGlobal('window', {
      location: { search: '', hash: '' },
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('defaults to local Tauri backend when no remote backend is active', () => {
    initBackends();
    const { backends, activeBackend, activeBackendId, isRemoteMode } = useBackends();
    expect(backends.value).toEqual([]);
    expect(activeBackend.value).toBeNull();
    expect(activeBackendId.value).toBe(LOCAL_BACKEND_ID);
    expect(isRemoteMode.value).toBe(false);
  });

  it('adds, switches, persists, and falls back to local backend when removing active remote backend', () => {
    initBackends();
    const created = upsertBackend({
      name: '软路由',
      host: '192.168.1.2',
      port: 9090,
      secret: 'my-secret',
      useHttps: false,
    });
    expect(created).not.toBeNull();
    setActiveBackend(created!.id);

    const { backends, activeBackend, activeBackendId, isRemoteMode } = useBackends();
    expect(backends.value).toHaveLength(1);
    expect(activeBackend.value?.host).toBe('192.168.1.2');
    expect(activeBackendId.value).toBe(created!.id);
    expect(isRemoteMode.value).toBe(true);
    expect(localStorage.getItem(ACTIVE_BACKEND_STORAGE_KEY)).toBe(created!.id);
    const storedBackends = JSON.parse(localStorage.getItem(BACKENDS_STORAGE_KEY) || '[]');
    expect(storedBackends).toHaveLength(1);
    expect(storedBackends[0].secret).toBeUndefined();
    expect(backends.value[0]?.secret).toBe('my-secret');

    removeBackend(created!.id);
    expect(backends.value).toHaveLength(0);
    expect(activeBackend.value).toBeNull();
    expect(activeBackendId.value).toBe(LOCAL_BACKEND_ID);
    expect(isRemoteMode.value).toBe(false);
  });

  it('restores stored active remote backend on init if still present', () => {
    const stored = [
      { id: 'nas1', name: 'NAS', host: 'nas.local', port: 9099, secret: 'abc123', useHttps: true },
    ];
    localStorage.setItem(BACKENDS_STORAGE_KEY, JSON.stringify(stored));
    localStorage.setItem(ACTIVE_BACKEND_STORAGE_KEY, 'nas1');

    initBackends();
    const { activeBackend, isRemoteMode } = useBackends();
    expect(isRemoteMode.value).toBe(true);
    expect(activeBackend.value).toMatchObject({
      id: 'nas1',
      name: 'NAS',
      host: 'nas.local',
      port: 9099,
      secret: 'abc123',
      useHttps: true,
    });
  });

  it('sanitizes pasted full URLs and rejects invalid ports', () => {
    initBackends();
    const sanitized = upsertBackend({
      name: '',
      host: 'https://192.168.1.10:9091/ui',
      port: 9090,
      secret: '',
      useHttps: false,
    });

    expect(sanitized).toMatchObject({
      name: '192.168.1.10:9091',
      host: '192.168.1.10',
      port: 9091,
      useHttps: true,
    });

    expect(upsertBackend({ host: '127.0.0.1', port: 0 })).toBeNull();
    expect(upsertBackend({ host: '   ', port: 9090 })).toBeNull();
  });

  it('brackets IPv6 hosts in formatBackendUrl', () => {
    expect(
      formatBackendUrl({
        id: 'v6',
        name: 'IPv6',
        host: '::1',
        port: 9090,
        secret: '',
        useHttps: false,
      }),
    ).toBe('http://[::1]:9090');
    expect(
      formatBackendUrl({
        id: 'v6s',
        name: 'IPv6S',
        host: '[fd00::1]',
        port: 9443,
        secret: '',
        useHttps: true,
      }),
    ).toBe('https://[fd00::1]:9443');
  });
});
