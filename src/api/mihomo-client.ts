import { tauriBridge } from '@/api/tauri-bridge';
import type {
  IBackendEndpoint,
  IDnsQueryResponse,
  IMemoryTick,
  IMihomoConnectionsSnapshot,
  IMihomoProxiesResponse,
  IMihomoProxyProvidersResponse,
  IMihomoRuleProvidersResponse,
  IMihomoRulesResponse,
  IMihomoRuntimeConfig,
  ITrafficTick,
} from '@/types';

const DEFAULT_DELAY_URL = 'https://www.gstatic.com/generate_204';
const DEFAULT_DELAY_TIMEOUT = 5000;
const DEFAULT_HTTP_TIMEOUT = 12000;
const MAX_WS_RECONNECTS = 5;
const WS_RETRY_DELAYS_MS = [1500, 3000, 6000, 6000, 6000];

export type MihomoTransport = 'tauri' | 'http';

export function formatHostForUrl(host: string): string {
  const trimmed = host.trim();
  if (trimmed.includes(':') && !(trimmed.startsWith('[') && trimmed.endsWith(']'))) {
    return `[${trimmed}]`;
  }
  return trimmed;
}

export class MihomoClient {
  private readonly wsBaseUrl: string;
  private readonly httpBaseUrl: string;
  private readonly secret: string;
  private readonly transport: MihomoTransport;

  constructor(
    port: number,
    secret: string,
    options?: {
      host?: string;
      useHttps?: boolean;
      transport?: MihomoTransport;
    },
  ) {
    const host = formatHostForUrl(options?.host || '127.0.0.1');
    const useHttps = Boolean(options?.useHttps);
    this.httpBaseUrl = `${useHttps ? 'https' : 'http'}://${host}:${port}`;
    this.wsBaseUrl = `${useHttps ? 'wss' : 'ws'}://${host}:${port}`;
    this.secret = secret;
    this.transport = options?.transport ?? 'tauri';
  }

  static fromBackend(backend: IBackendEndpoint): MihomoClient {
    return new MihomoClient(backend.port, backend.secret, {
      host: backend.host,
      useHttps: backend.useHttps,
      transport: 'http',
    });
  }

  private async request<T = unknown>(
    method: string,
    path: string,
    body?: unknown,
    timeoutMs = DEFAULT_HTTP_TIMEOUT,
  ): Promise<T> {
    if (this.transport === 'tauri') {
      return tauriBridge.mihomoRequest<T>(method, path, body);
    }

    const normalizedPath = path.startsWith('/') ? path : `/${path}`;
    const headers: Record<string, string> = {};
    if (this.secret) {
      headers.Authorization = `Bearer ${this.secret}`;
    }
    if (body !== undefined) {
      headers['Content-Type'] = 'application/json';
    }

    const controller = typeof AbortController !== 'undefined' ? new AbortController() : null;
    const timer = controller ? setTimeout(() => controller.abort(), timeoutMs) : null;

    let resp: Response;
    try {
      resp = await fetch(`${this.httpBaseUrl}${normalizedPath}`, {
        method,
        headers,
        body: body !== undefined ? JSON.stringify(body) : undefined,
        signal: controller?.signal,
      });
    } catch (err) {
      if (err instanceof Error && err.name === 'AbortError') {
        throw new Error('请求 Mihomo 后端超时', { cause: err });
      }
      throw err;
    } finally {
      if (timer) clearTimeout(timer);
    }

    const text = await resp.text();
    if (!resp.ok) {
      throw new Error(`Mihomo API ${resp.status}: ${text || resp.statusText}`);
    }
    if (!text.trim()) {
      return undefined as T;
    }
    try {
      return JSON.parse(text) as T;
    } catch {
      return text as T;
    }
  }

  getVersion(): Promise<{ version: string; meta?: boolean }> {
    return this.request('GET', '/version');
  }

  getConfigs(): Promise<IMihomoRuntimeConfig> {
    return this.request('GET', '/configs');
  }

  async patchConfigs(patch: Record<string, unknown>): Promise<void> {
    await this.request('PATCH', '/configs', patch);
  }

  getProxies(): Promise<IMihomoProxiesResponse> {
    return this.request('GET', '/proxies');
  }

  getRules(): Promise<IMihomoRulesResponse> {
    return this.request('GET', '/rules');
  }

  getProxyProviders(): Promise<IMihomoProxyProvidersResponse> {
    return this.request('GET', '/providers/proxies');
  }

  async updateProxyProvider(name: string): Promise<void> {
    await this.request('PUT', `/providers/proxies/${encodeURIComponent(name)}`, undefined, 25000);
  }

  async healthcheckProxyProvider(
    name: string,
    url = DEFAULT_DELAY_URL,
    timeout = DEFAULT_DELAY_TIMEOUT,
  ): Promise<void> {
    const query = new URLSearchParams({
      url,
      timeout: String(timeout),
    });
    await this.request(
      'GET',
      `/providers/proxies/${encodeURIComponent(name)}/healthcheck?${query}`,
      undefined,
      timeout + 5000,
    );
  }

  getRuleProviders(): Promise<IMihomoRuleProvidersResponse> {
    return this.request('GET', '/providers/rules');
  }

  async updateRuleProvider(name: string): Promise<void> {
    await this.request('PUT', `/providers/rules/${encodeURIComponent(name)}`, undefined, 25000);
  }

  async flushDnsCache(): Promise<void> {
    await this.request('POST', '/cache/dns/flush');
  }

  async flushFakeIpCache(): Promise<void> {
    await this.request('POST', '/cache/fakeip/flush');
  }

  async upgradeCore(): Promise<void> {
    await this.request('POST', '/upgrade', undefined, 30000);
  }

  async upgradeGeo(): Promise<void> {
    await this.request('POST', '/upgrade/geo', undefined, 30000);
  }

  queryDns(name: string, type = 'A'): Promise<IDnsQueryResponse> {
    const query = new URLSearchParams({
      name: name.trim(),
      type,
    });
    return this.request('GET', `/dns/query?${query}`);
  }

  async selectProxy(group: string, name: string): Promise<void> {
    await this.request('PUT', `/proxies/${encodeURIComponent(group)}`, { name });
  }

  testProxyDelay(
    name: string,
    url = DEFAULT_DELAY_URL,
    timeout = DEFAULT_DELAY_TIMEOUT,
  ): Promise<{ delay: number }> {
    const query = new URLSearchParams({
      url,
      timeout: String(timeout),
    });
    return this.request(
      'GET',
      `/proxies/${encodeURIComponent(name)}/delay?${query}`,
      undefined,
      timeout + 3000,
    );
  }

  testGroupDelay(
    group: string,
    url = DEFAULT_DELAY_URL,
    timeout = DEFAULT_DELAY_TIMEOUT,
  ): Promise<Record<string, number>> {
    const query = new URLSearchParams({
      url,
      timeout: String(timeout),
    });
    return this.request(
      'GET',
      `/group/${encodeURIComponent(group)}/delay?${query}`,
      undefined,
      timeout + 5000,
    );
  }

  async closeConnection(id: string): Promise<void> {
    await this.request('DELETE', `/connections/${encodeURIComponent(id)}`);
  }

  async closeAllConnections(): Promise<void> {
    await this.request('DELETE', '/connections');
  }

  private buildWsUrl(path: string, extra?: Record<string, string>): string {
    const params = new URLSearchParams(extra);
    if (this.secret) {
      params.set('token', this.secret);
    }
    const qs = params.toString();
    return `${this.wsBaseUrl}${path}${qs ? `?${qs}` : ''}`;
  }

  private openResilientSocket(
    url: string,
    onRawMessage: (raw: string) => void,
    onError?: (err: Event) => void,
  ): () => void {
    let closedByCaller = false;
    let activeWs: WebSocket | null = null;
    let retryTimer: ReturnType<typeof setTimeout> | null = null;
    let retryCount = 0;

    const cleanupSocket = (ws: WebSocket | null) => {
      if (!ws) return;
      ws.onopen = null;
      ws.onmessage = null;
      ws.onerror = null;
      ws.onclose = null;
      if (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING) {
        try {
          ws.close();
        } catch {
          // Ignore close errors on teardown
        }
      }
    };

    const scheduleReconnect = () => {
      if (closedByCaller || retryCount >= MAX_WS_RECONNECTS) return;
      const delay = WS_RETRY_DELAYS_MS[retryCount] ?? 6000;
      retryCount += 1;
      retryTimer = setTimeout(() => {
        retryTimer = null;
        connect();
      }, delay);
    };

    const connect = () => {
      if (closedByCaller || typeof WebSocket === 'undefined') return;
      let ws: WebSocket;
      try {
        ws = new WebSocket(url);
      } catch {
        scheduleReconnect();
        return;
      }

      activeWs = ws;
      ws.onopen = () => {
        retryCount = 0;
      };
      ws.onmessage = (event) => {
        if (closedByCaller) return;
        onRawMessage(String(event.data));
      };
      ws.onerror = (err) => {
        if (closedByCaller) return;
        onError?.(err);
      };
      ws.onclose = () => {
        if (activeWs === ws) {
          activeWs = null;
        }
        scheduleReconnect();
      };
    };

    connect();

    return () => {
      closedByCaller = true;
      if (retryTimer) {
        clearTimeout(retryTimer);
        retryTimer = null;
      }
      cleanupSocket(activeWs);
      activeWs = null;
    };
  }

  connectTraffic(onTick: (tick: ITrafficTick) => void, onError?: (err: Event) => void): () => void {
    return this.openResilientSocket(
      this.buildWsUrl('/traffic'),
      (raw) => {
        try {
          const data = JSON.parse(raw) as ITrafficTick;
          onTick(data);
        } catch {
          // Ignore malformed tick frame
        }
      },
      onError,
    );
  }

  connectConnections(
    onSnapshot: (snapshot: IMihomoConnectionsSnapshot) => void,
    onError?: (err: Event) => void,
  ): () => void {
    return this.openResilientSocket(
      this.buildWsUrl('/connections'),
      (raw) => {
        try {
          const data = JSON.parse(raw) as IMihomoConnectionsSnapshot;
          onSnapshot(data);
        } catch {
          // Ignore malformed snapshot frame
        }
      },
      onError,
    );
  }

  connectMemory(onTick: (tick: IMemoryTick) => void, onError?: (err: Event) => void): () => void {
    return this.openResilientSocket(
      this.buildWsUrl('/memory'),
      (raw) => {
        try {
          const data = JSON.parse(raw) as IMemoryTick;
          onTick(data);
        } catch {
          // Ignore malformed memory frame
        }
      },
      onError,
    );
  }

  connectLogs(
    level: string,
    onLog: (entry: { type: string; payload: string }) => void,
    onError?: (err: Event) => void,
  ): () => void {
    return this.openResilientSocket(
      this.buildWsUrl('/logs', { level: level || 'info' }),
      (raw) => {
        try {
          const data = JSON.parse(raw) as { type?: string; payload?: string };
          if (typeof data.payload === 'string') {
            onLog({
              type: typeof data.type === 'string' ? data.type : 'info',
              payload: data.payload,
            });
          }
        } catch {
          // Ignore malformed log frame
        }
      },
      onError,
    );
  }
}
