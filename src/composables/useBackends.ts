import { computed, ref } from 'vue';
import { formatHostForUrl, MihomoClient } from '@/core/mihomo-client';
import { createProfileId } from '@/core/profile-utils';
import type { BackendEndpoint } from '@/types';

export const LOCAL_BACKEND_ID = 'local';
export const BACKENDS_STORAGE_KEY = 'wisp:backends';
export const ACTIVE_BACKEND_STORAGE_KEY = 'wisp:active-backend';

const backends = ref<BackendEndpoint[]>([]);
const activeBackendId = ref<string>(LOCAL_BACKEND_ID);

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
    // Ignore storage errors
  }
}

function persistBackends() {
  writeStorage(BACKENDS_STORAGE_KEY, JSON.stringify(backends.value));
}

function persistActiveBackendId() {
  writeStorage(ACTIVE_BACKEND_STORAGE_KEY, activeBackendId.value);
}

function normalizeEndpoint(raw: Partial<BackendEndpoint>): BackendEndpoint | null {
  let host = typeof raw.host === 'string' ? raw.host.trim() : '';
  let port = Number(raw.port);
  let useHttps = Boolean(raw.useHttps);

  if (host.includes('://')) {
    try {
      const parsed = new URL(host);
      host = parsed.hostname;
      if (parsed.protocol === 'https:') useHttps = true;
      if (parsed.port) {
        const parsedPort = Number(parsed.port);
        if (Number.isInteger(parsedPort) && parsedPort >= 1 && parsedPort <= 65535) {
          port = parsedPort;
        }
      }
    } catch {
      host = host.replace(/^https?:\/\//i, '').replace(/\/.*$/, '');
    }
  } else {
    host = host.replace(/\/.*$/, '');
  }

  if (!host || !Number.isInteger(port) || port < 1 || port > 65535) {
    return null;
  }
  const name = (typeof raw.name === 'string' ? raw.name.trim() : '') || `${host}:${port}`;
  return {
    id: typeof raw.id === 'string' && raw.id.trim() ? raw.id.trim() : createProfileId(),
    name,
    host,
    port,
    secret: typeof raw.secret === 'string' ? raw.secret : '',
    useHttps,
  };
}

const activeBackend = computed<BackendEndpoint | null>(() => {
  if (activeBackendId.value === LOCAL_BACKEND_ID || !activeBackendId.value) {
    return null;
  }
  return backends.value.find((b) => b.id === activeBackendId.value) ?? null;
});

const isRemoteMode = computed(() => activeBackend.value !== null);

export function initBackends(): void {
  const rawList = readStorage(BACKENDS_STORAGE_KEY);
  const loaded: BackendEndpoint[] = [];
  if (rawList) {
    try {
      const parsed = JSON.parse(rawList);
      if (Array.isArray(parsed)) {
        for (const item of parsed) {
          const normalized = normalizeEndpoint(item);
          if (normalized) loaded.push(normalized);
        }
      }
    } catch {
      // Ignore malformed stored backends
    }
  }
  backends.value = loaded;

  const storedActive = readStorage(ACTIVE_BACKEND_STORAGE_KEY);
  if (storedActive && storedActive !== LOCAL_BACKEND_ID && backends.value.some((b) => b.id === storedActive)) {
    activeBackendId.value = storedActive;
  } else {
    activeBackendId.value = LOCAL_BACKEND_ID;
  }
}

export function upsertBackend(input: Partial<BackendEndpoint>): BackendEndpoint | null {
  const normalized = normalizeEndpoint(input);
  if (!normalized) return null;

  const existing = backends.value.find(
    (b) =>
      b.id === normalized.id
      || (b.host === normalized.host
        && b.port === normalized.port
        && b.useHttps === normalized.useHttps),
  );

  if (existing) {
    const updated: BackendEndpoint = {
      ...existing,
      name: normalized.name,
      host: normalized.host,
      port: normalized.port,
      secret: normalized.secret,
      useHttps: normalized.useHttps,
    };
    backends.value = backends.value.map((b) => (b.id === existing.id ? updated : b));
    persistBackends();
    return updated;
  }

  backends.value = [...backends.value, normalized];
  persistBackends();
  return normalized;
}

export function removeBackend(id: string): void {
  backends.value = backends.value.filter((b) => b.id !== id);
  persistBackends();
  if (activeBackendId.value === id) {
    activeBackendId.value = LOCAL_BACKEND_ID;
    persistActiveBackendId();
  }
}

export function setActiveBackend(id: string): void {
  if (id === LOCAL_BACKEND_ID) {
    activeBackendId.value = LOCAL_BACKEND_ID;
    persistActiveBackendId();
    return;
  }
  if (backends.value.some((b) => b.id === id)) {
    activeBackendId.value = id;
    persistActiveBackendId();
  }
}

export async function testBackendConnection(
  input: BackendEndpoint,
): Promise<{ version: string; meta?: boolean }> {
  const client = MihomoClient.fromBackend(input);
  return client.getVersion();
}

export function formatBackendUrl(endpoint: BackendEndpoint): string {
  return `${endpoint.useHttps ? 'https' : 'http'}://${formatHostForUrl(endpoint.host)}:${endpoint.port}`;
}

export function useBackends() {
  return {
    backends,
    activeBackendId,
    activeBackend,
    isRemoteMode,
    initBackends,
    upsertBackend,
    removeBackend,
    setActiveBackend,
    testBackendConnection,
    formatBackendUrl,
  };
}
