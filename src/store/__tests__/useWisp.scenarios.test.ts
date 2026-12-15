import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  LOCAL_BACKEND_ID,
  initBackends,
  setActiveBackend,
  upsertBackend,
  useBackends,
} from '@/store/useBackends';
import { initPreferences } from '@/store/usePreferences';
import { useWisp } from '@/store/useWisp';
import { tauriBridge } from '@/api/tauri-bridge';

const mockTauriState = {
  coreStatus: {
    running: true,
    port: 19090,
    secret: 'local-sec',
    binaryPath: '/app/mihomo',
    version: 'v1.19.34',
    lastError: null,
  },
  settings: {
    mixedPort: 17890,
    allowLan: false,
    mode: 'rule' as const,
    logLevel: 'warning' as const,
    systemProxy: false,
    corePath: null,
    activeProfileId: null,
    tunEnabled: false,
    tunStack: 'mixed' as const,
    tunAutoRoute: true,
    tunAutoDetectInterface: true,
    tunStrictRoute: false,
    tunMtu: 9000,
    ipv6: false,
    autoUpdateIntervalMins: 0,
    autoLaunch: false,
    silentStart: false,
    autoLightweightMode: false,
    autoLightweightDelayMins: 10,
  },
  proxies: {
    GLOBAL: { name: 'GLOBAL', type: 'Selector', all: ['LocalNode'], now: 'LocalNode' },
    LocalNode: { name: 'LocalNode', type: 'Shadowsocks' },
  },
};

vi.mock('@/api/tauri-bridge', () => ({
  tauriBridge: {
    getCoreStatus: vi.fn(async () => ({ ...mockTauriState.coreStatus })),
    getSettings: vi.fn(async () => ({ ...mockTauriState.settings })),
    listProfiles: vi.fn(async () => []),
    getAppPaths: vi.fn(async () => ({
      appDataDir: '/tmp/wisp',
      runtimeConfigPath: '/tmp/wisp/runtime.yaml',
    })),
    checkTunPrivilege: vi.fn(async () => ({
      supported: true,
      authorized: false,
      binaryPath: null,
      message: '',
    })),
    mihomoRequest: vi.fn(async (_method: string, path: string) => {
      if (path === '/proxies') return { proxies: mockTauriState.proxies };
      if (path === '/configs') {
        return {
          'mixed-port': 17890,
          sniffing: true,
          tun: { enable: false, device: '', stack: 'mixed', mtu: 1500 },
        };
      }
      return {};
    }),
    checkCoreRelease: vi.fn(async () => ({
      latestVersion: 'v1.20.0',
      releaseUrl: 'https://github.com/MetaCubeX/mihomo/releases/tag/v1.20.0',
      publishedAt: '2026-11-30T00:00:00Z',
    })),
    enterLightweightMode: vi.fn(async () => undefined),
    setAutoLightweight: vi.fn(async (enable: boolean, delayMins?: number | null) => ({
      ...mockTauriState.settings,
      autoLightweightMode: enable,
      autoLightweightDelayMins:
        delayMins !== null && delayMins !== undefined
          ? delayMins
          : mockTauriState.settings.autoLightweightDelayMins,
    })),
    onStateChanged: vi.fn(async () => () => {}),
    loadBackendSecrets: vi.fn(async () => []),
    saveBackendSecrets: vi.fn(async () => undefined),
  },
}));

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

function deferred<T>() {
  let resolve!: (val: T) => void;
  let reject!: (err: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe('useWisp scenarios & concurrency resilience', () => {
  beforeEach(() => {
    vi.stubGlobal('localStorage', createStorageMock());
    vi.stubGlobal('window', {
      location: { search: '', hash: '' },
    });
    initPreferences();
    initBackends();
  });

  afterEach(() => {
    vi.clearAllMocks();
    vi.unstubAllGlobals();
  });

  it('prevents stale slow backend responses from overwriting a newer backend switch', async () => {
    const slowVersion = deferred<Response>();
    const fetchMock = vi.fn((url: string) => {
      if (url.startsWith('http://10.0.0.1:9090')) {
        return slowVersion.promise;
      }
      if (url.endsWith('/version')) {
        return Promise.resolve({
          ok: true,
          status: 200,
          text: async () => JSON.stringify({ version: 'v1.19.99', meta: true }),
        });
      }
      if (url.endsWith('/configs')) {
        return Promise.resolve({
          ok: true,
          status: 200,
          text: async () => JSON.stringify({ mode: 'global', ipv6: true }),
        });
      }
      return Promise.resolve({
        ok: true,
        status: 200,
        text: async () =>
          JSON.stringify({
            proxies: {
              GLOBAL: { name: 'GLOBAL', type: 'Selector', all: ['FastNode'], now: 'FastNode' },
              FastNode: { name: 'FastNode', type: 'Shadowsocks' },
            },
          }),
      });
    });
    vi.stubGlobal('fetch', fetchMock);

    const backendA = upsertBackend({ name: 'SlowA', host: '10.0.0.1', port: 9090, secret: '' })!;
    const backendB = upsertBackend({ name: 'FastB', host: '10.0.0.2', port: 9090, secret: '' })!;

    const wisp = useWisp();
    wisp.nodeTimeouts.value = { OldNode: true };

    const switchA = wisp.switchBackend(backendA.id);
    // Old timeout flags must be cleared immediately when switching backends
    expect(wisp.nodeTimeouts.value).toEqual({});

    await wisp.switchBackend(backendB.id);
    expect(wisp.coreStatus.value.version).toBe('v1.19.99');
    expect(wisp.settings.value.mode).toBe('global');
    expect(wisp.proxies.value.FastNode?.name).toBe('FastNode');

    // Now resolve slow Backend A with stale data -> must be ignored!
    slowVersion.resolve({
      ok: true,
      status: 200,
      text: async () => JSON.stringify({ version: 'v1.0.0-stale', meta: true }),
    } as Response);
    await switchA;

    expect(wisp.coreStatus.value.version).toBe('v1.19.99');
    expect(wisp.proxies.value.FastNode?.name).toBe('FastNode');
  });

  it('guards remote mode system proxy and handles remote TUN PATCH cleanly', async () => {
    const fetchMock = vi.fn((url: string, init?: RequestInit) => {
      if (init?.method === 'PATCH' && url.endsWith('/configs')) {
        return Promise.resolve({ ok: true, status: 204, text: async () => '' });
      }
      if (url.endsWith('/version')) {
        return Promise.resolve({
          ok: true,
          status: 200,
          text: async () => JSON.stringify({ version: 'v1.19.5' }),
        });
      }
      if (url.endsWith('/configs')) {
        return Promise.resolve({
          ok: true,
          status: 200,
          text: async () => JSON.stringify({ mode: 'rule', tun: { enable: false } }),
        });
      }
      return Promise.resolve({
        ok: true,
        status: 200,
        text: async () => JSON.stringify({ proxies: {} }),
      });
    });
    vi.stubGlobal('fetch', fetchMock);

    const backend = upsertBackend({
      name: 'Remote',
      host: '192.168.1.9',
      port: 9090,
      secret: 's',
    })!;
    const wisp = useWisp();
    await wisp.switchBackend(backend.id);

    await wisp.toggleSystemProxy();
    expect(wisp.toastMessage.value).toEqual({
      text: '远端后端模式下不支持修改本机系统代理',
      tone: 'error',
    });

    await wisp.toggleTunMode();
    expect(wisp.settings.value.tunEnabled).toBe(true);
    expect(fetchMock).toHaveBeenCalledWith(
      'http://192.168.1.9:9090/configs',
      expect.objectContaining({
        method: 'PATCH',
        body: JSON.stringify({ tun: { enable: true } }),
      }),
    );
  });

  it('respects 12-hour cooldown for automatic core update checks and allows manual override', async () => {
    const wisp = useWisp();
    setActiveBackend(LOCAL_BACKEND_ID);
    wisp.coreStatus.value = {
      running: true,
      port: 9090,
      secret: '',
      binaryPath: null,
      version: 'v1.19.1',
      lastError: null,
    };

    localStorage.setItem('wisp:last-core-check', String(Date.now()));
    await wisp.checkCoreUpdate(false);
    expect(tauriBridge.checkCoreRelease).not.toHaveBeenCalled();

    await wisp.checkCoreUpdate(true);
    expect(tauriBridge.checkCoreRelease).toHaveBeenCalledTimes(1);
    expect(wisp.coreUpdate.value?.hasUpdate).toBe(true);
    expect(wisp.coreUpdate.value?.latestVersion).toBe('v1.20.0');
  });

  it('falls back to local Tauri backend cleanly when deleting active remote backend', async () => {
    const fetchMock = vi.fn((url: string) => {
      if (url.endsWith('/version')) {
        return Promise.resolve({
          ok: true,
          status: 200,
          text: async () => JSON.stringify({ version: 'v1.19.8' }),
        });
      }
      if (url.endsWith('/configs')) {
        return Promise.resolve({
          ok: true,
          status: 200,
          text: async () => JSON.stringify({ mode: 'rule' }),
        });
      }
      return Promise.resolve({
        ok: true,
        status: 200,
        text: async () =>
          JSON.stringify({
            proxies: {
              GLOBAL: { name: 'GLOBAL', type: 'Selector', all: ['NodeX'], now: 'NodeX' },
              NodeX: { name: 'NodeX', type: 'Shadowsocks' },
            },
          }),
      });
    });
    vi.stubGlobal('fetch', fetchMock);

    const backend = upsertBackend({ name: 'ToDelete', host: '10.0.0.8', port: 9090, secret: '' })!;
    const wisp = useWisp();
    const { activeBackendId } = useBackends();
    await wisp.switchBackend(backend.id);
    expect(wisp.isRemoteMode.value).toBe(true);
    expect(wisp.proxies.value.NodeX?.name).toBe('NodeX');

    await wisp.deleteBackend(backend.id);
    expect(activeBackendId.value).toBe(LOCAL_BACKEND_ID);
    expect(wisp.isRemoteMode.value).toBe(false);
    expect(wisp.coreStatus.value.version).toBe('v1.19.34');
    expect(wisp.proxies.value.LocalNode?.name).toBe('LocalNode');
    expect(wisp.toastMessage.value).toEqual({ text: '已删除远端后端', tone: 'info' });
  });

  it('resolves nested currentActiveNode chain, leaf latency, and direct mode cleanly', () => {
    const wisp = useWisp();
    setActiveBackend(LOCAL_BACKEND_ID);
    wisp.coreStatus.value = {
      running: true,
      port: 19090,
      secret: 'sec',
      binaryPath: '/app/mihomo',
      version: 'v1.19.34',
      lastError: null,
    };
    wisp.settings.value = { ...mockTauriState.settings, mode: 'rule' };
    wisp.nodeTimeouts.value = {};
    wisp.proxies.value = {
      GLOBAL: {
        name: 'GLOBAL',
        type: 'Selector',
        all: ['AI云边规则选组', '美国固定IP'],
        now: '美国固定IP',
      },
      AI云边规则选组: {
        name: 'AI云边规则选组',
        type: 'Selector',
        all: ['美国固定IP'],
        now: '美国固定IP',
      },
      美国固定IP: {
        name: '美国固定IP',
        type: 'Selector',
        all: ['美国-anyt🇺🇸'],
        now: '美国-anyt🇺🇸',
      },
      '美国-anyt🇺🇸': {
        name: '美国-anyt🇺🇸',
        type: 'anytls',
        history: [{ time: '2026-12-01T10:00:00Z', delay: 128 }],
      },
    };

    expect(wisp.currentActiveNode.value).toMatchObject({
      mode: 'rule',
      groupName: 'AI云边规则选组',
      leafName: '美国-anyt🇺🇸',
      chain: ['美国固定IP', '美国-anyt🇺🇸'],
      protocol: 'anytls',
      delay: 128,
    });

    wisp.settings.value = { ...wisp.settings.value, mode: 'direct' };
    expect(wisp.currentActiveNode.value).toMatchObject({
      mode: 'direct',
      groupName: null,
      leafName: '直连 (DIRECT)',
      chain: ['DIRECT'],
      protocol: 'Direct',
    });
  });

  it('tracks root selector when GLOBAL.all omits it and updates immediately on region switch', () => {
    const wisp = useWisp();
    setActiveBackend(LOCAL_BACKEND_ID);
    wisp.coreStatus.value = {
      running: true,
      port: 19090,
      secret: 'sec',
      binaryPath: '/app/mihomo',
      version: 'v1.19.34',
      lastError: null,
    };
    wisp.settings.value = { ...mockTauriState.settings, mode: 'rule' };
    wisp.nodeTimeouts.value = {};
    wisp.rules.value = [];
    wisp.proxies.value = {
      GLOBAL: {
        name: 'GLOBAL',
        type: 'Selector',
        all: ['美国固定IP', '日本固定IP'],
        now: '美国固定IP',
      },
      美国固定IP: {
        name: '美国固定IP',
        type: 'Selector',
        all: ['美国-anyt🇺🇸'],
        now: '美国-anyt🇺🇸',
      },
      日本固定IP: {
        name: '日本固定IP',
        type: 'Selector',
        all: ['日本-固定IP-anyt-1🇯🇵'],
        now: '日本-固定IP-anyt-1🇯🇵',
      },
      AI云边规则选组: {
        name: 'AI云边规则选组',
        type: 'Selector',
        all: ['美国固定IP', '日本固定IP'],
        now: '日本固定IP',
      },
      '美国-anyt🇺🇸': { name: '美国-anyt🇺🇸', type: 'anytls' },
      '日本-固定IP-anyt-1🇯🇵': {
        name: '日本-固定IP-anyt-1🇯🇵',
        type: 'anytls',
        history: [{ time: '2026-12-01T10:00:00Z', delay: 65 }],
      },
    };

    expect(wisp.proxyGroups.value[0]?.name).toBe('AI云边规则选组');
    expect(wisp.currentActiveNode.value).toMatchObject({
      mode: 'rule',
      groupName: 'AI云边规则选组',
      leafName: '日本-固定IP-anyt-1🇯🇵',
      chain: ['日本固定IP', '日本-固定IP-anyt-1🇯🇵'],
      protocol: 'anytls',
      delay: 65,
    });

    // Switch AI云边规则选组 to 美国固定IP -> currentActiveNode follows immediately
    wisp.proxies.value = {
      ...wisp.proxies.value,
      AI云边规则选组: { ...wisp.proxies.value.AI云边规则选组, now: '美国固定IP' },
    };
    expect(wisp.currentActiveNode.value).toMatchObject({
      groupName: 'AI云边规则选组',
      leafName: '美国-anyt🇺🇸',
      chain: ['美国固定IP', '美国-anyt🇺🇸'],
    });
  });

  it('supports entering lightweight mode, toggling auto-lightweight, and validating delay minutes', async () => {
    const wisp = useWisp();
    setActiveBackend(LOCAL_BACKEND_ID);
    wisp.settings.value = { ...mockTauriState.settings };

    await wisp.enterLightweightMode();
    expect(tauriBridge.enterLightweightMode).toHaveBeenCalledTimes(1);

    await wisp.toggleAutoLightweight();
    expect(tauriBridge.setAutoLightweight).toHaveBeenCalledWith(true);
    expect(wisp.settings.value.autoLightweightMode).toBe(true);

    await wisp.updateAutoLightweightDelay(15);
    expect(tauriBridge.setAutoLightweight).toHaveBeenLastCalledWith(true, 15);
    expect(wisp.settings.value.autoLightweightDelayMins).toBe(15);

    const callsBeforeInvalid = vi.mocked(tauriBridge.setAutoLightweight).mock.calls.length;
    await wisp.updateAutoLightweightDelay(0);
    expect(wisp.toastMessage.value?.tone).toBe('error');
    await wisp.updateAutoLightweightDelay(1441);
    expect(wisp.toastMessage.value?.tone).toBe('error');
    expect(vi.mocked(tauriBridge.setAutoLightweight).mock.calls.length).toBe(callsBeforeInvalid);
  });

  it('cascades node selection through wrapper groups so clicking any node activates it immediately', async () => {
    const wisp = useWisp();
    setActiveBackend(LOCAL_BACKEND_ID);
    wisp.coreStatus.value = {
      running: true,
      port: 19090,
      secret: 'sec',
      binaryPath: '/app/mihomo',
      version: 'v1.19.34',
      lastError: null,
    };
    wisp.settings.value = { ...mockTauriState.settings, mode: 'rule' };
    wisp.rules.value = [];

    const liveProxies: Record<string, { name: string; type: string; all?: string[]; now?: string }> = {
      GLOBAL: { name: 'GLOBAL', type: 'Selector', all: ['美国固定IP', '日本固定IP'], now: '美国固定IP' },
      美国固定IP: { name: '美国固定IP', type: 'Selector', all: ['美国-anyt🇺🇸'], now: '美国-anyt🇺🇸' },
      日本固定IP: { name: '日本固定IP', type: 'Selector', all: ['日本-固定IP-anyt-1🇯🇵'], now: '日本-固定IP-anyt-1🇯🇵' },
      AI云边规则选组: { name: 'AI云边规则选组', type: 'Selector', all: ['美国固定IP', '日本固定IP'], now: '美国固定IP' },
      '美国-anyt🇺🇸': { name: '美国-anyt🇺🇸', type: 'anytls' },
      '日本-固定IP-anyt-1🇯🇵': { name: '日本-固定IP-anyt-1🇯🇵', type: 'anytls' },
    };

    vi.mocked(tauriBridge.mihomoRequest).mockImplementation(async (method: string, path: string, body?: unknown) => {
      if (method === 'PUT' && path.startsWith('/proxies/')) {
        const groupName = decodeURIComponent(path.slice('/proxies/'.length));
        const selected = (body as { name: string }).name;
        if (liveProxies[groupName]) {
          liveProxies[groupName] = { ...liveProxies[groupName], now: selected };
        }
        return {};
      }
      if (path === '/proxies') return { proxies: { ...liveProxies } };
      return {};
    });

    await wisp.refreshProxies();
    expect(wisp.displayProxyGroups.value.map((g) => g.name)).toEqual(['美国固定IP', '日本固定IP']);
    expect(wisp.currentActiveNode.value).toMatchObject({
      leafGroupName: '美国固定IP',
      leafName: '美国-anyt🇺🇸',
    });

    await wisp.selectNode('日本固定IP', '日本-固定IP-anyt-1🇯🇵');

    const putCalls = vi
      .mocked(tauriBridge.mihomoRequest)
      .mock.calls.filter(([method]) => method === 'PUT');
    expect(putCalls).toEqual([
      ['PUT', `/proxies/${encodeURIComponent('日本固定IP')}`, { name: '日本-固定IP-anyt-1🇯🇵' }],
      ['PUT', `/proxies/${encodeURIComponent('AI云边规则选组')}`, { name: '日本固定IP' }],
    ]);
    expect(wisp.currentActiveNode.value).toMatchObject({
      groupName: 'AI云边规则选组',
      leafGroupName: '日本固定IP',
      leafName: '日本-固定IP-anyt-1🇯🇵',
    });
  });
});
