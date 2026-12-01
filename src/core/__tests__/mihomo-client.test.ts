import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { MihomoClient, formatHostForUrl } from '@/core/mihomo-client';

class MockWebSocket {
  static CONNECTING = 0;
  static OPEN = 1;
  static CLOSING = 2;
  static CLOSED = 3;
  static instances: MockWebSocket[] = [];

  readonly url: string;
  readyState = MockWebSocket.CONNECTING;
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  onclose: (() => void) | null = null;
  closedCount = 0;

  constructor(url: string) {
    this.url = url;
    MockWebSocket.instances.push(this);
  }

  emitOpen() {
    this.readyState = MockWebSocket.OPEN;
    this.onopen?.();
  }

  emitMessage(payload: unknown) {
    this.onmessage?.({
      data: typeof payload === 'string' ? payload : JSON.stringify(payload),
    });
  }

  emitClose() {
    this.readyState = MockWebSocket.CLOSED;
    this.onclose?.();
  }

  close() {
    this.closedCount += 1;
    this.readyState = MockWebSocket.CLOSED;
  }
}

describe('MihomoClient', () => {
  beforeEach(() => {
    MockWebSocket.instances = [];
    vi.useFakeTimers();
    vi.stubGlobal('WebSocket', MockWebSocket);
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it('formats IPv4, hostnames, and IPv6 addresses safely for URLs', () => {
    expect(formatHostForUrl('127.0.0.1')).toBe('127.0.0.1');
    expect(formatHostForUrl('::1')).toBe('[::1]');
    expect(formatHostForUrl('[fd00::1]')).toBe('[fd00::1]');
  });

  it('sends Bearer auth, handles 204 empty responses, and surfaces HTTP errors', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({
        ok: true,
        status: 200,
        text: async () => JSON.stringify({ version: 'v1.19.10', meta: true }),
      })
      .mockResolvedValueOnce({
        ok: true,
        status: 204,
        text: async () => '',
      })
      .mockResolvedValueOnce({
        ok: false,
        status: 401,
        statusText: 'Unauthorized',
        text: async () => 'unauthorized',
      });

    vi.stubGlobal('fetch', fetchMock);

    const client = MihomoClient.fromBackend({
      id: 'b1',
      name: 'NAS',
      host: '::1',
      port: 9090,
      secret: 'top-secret',
      useHttps: true,
    });

    const ver = await client.getVersion();
    expect(ver.version).toBe('v1.19.10');
    expect(fetchMock).toHaveBeenNthCalledWith(
      1,
      'https://[::1]:9090/version',
      expect.objectContaining({
        method: 'GET',
        headers: { Authorization: 'Bearer top-secret' },
      }),
    );

    await expect(client.flushDnsCache()).resolves.toBeUndefined();
    await expect(client.getProxies()).rejects.toThrow('Mihomo API 401: unauthorized');
  });

  it('aborts hung HTTP requests on timeout with a localized error', async () => {
    const fetchMock = vi.fn((_url: string, init?: RequestInit) => {
      return new Promise((_resolve, reject) => {
        init?.signal?.addEventListener('abort', () => {
          const err = new Error('The operation was aborted');
          err.name = 'AbortError';
          reject(err);
        });
      });
    });
    vi.stubGlobal('fetch', fetchMock);

    const client = MihomoClient.fromBackend({
      id: 'b1',
      name: 'Timeout',
      host: '192.0.2.1',
      port: 9090,
      secret: '',
      useHttps: false,
    });

    const promise = client.getVersion();
    const expectation = expect(promise).rejects.toThrow('请求 Mihomo 后端超时');
    await vi.advanceTimersByTimeAsync(12000);
    await expectation;
  });

  it('reconnects dropped WebSockets with backoff and cancels cleanly on stop()', async () => {
    const received: Array<{ up: number; down: number }> = [];
    const client = new MihomoClient(9090, 'sec');

    const stop = client.connectTraffic((tick) => {
      received.push(tick);
    });

    expect(MockWebSocket.instances).toHaveLength(1);
    const first = MockWebSocket.instances[0];
    expect(first.url).toBe('ws://127.0.0.1:9090/traffic?token=sec');

    first.emitOpen();
    first.emitMessage('not-json');
    first.emitMessage({ up: 120, down: 480 });
    expect(received).toEqual([{ up: 120, down: 480 }]);

    // Drop unexpectedly -> should schedule reconnect after 1500ms
    first.emitClose();
    await vi.advanceTimersByTimeAsync(1500);
    expect(MockWebSocket.instances).toHaveLength(2);

    const second = MockWebSocket.instances[1];
    second.emitOpen();
    second.emitMessage({ up: 10, down: 20 });
    expect(received).toHaveLength(2);

    // Caller stops -> cancels pending timers and prevents future reconnects
    stop();
    second.emitClose();
    await vi.advanceTimersByTimeAsync(10000);
    expect(MockWebSocket.instances).toHaveLength(2);
    expect(second.closedCount).toBe(1);
  });
});
