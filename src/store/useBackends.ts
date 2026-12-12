import { computed, ref } from 'vue';
import { formatHostForUrl, MihomoClient } from '@/api/mihomo-client';
import { tauriBridge } from '@/api/tauri-bridge';
import {
  ACTIVE_BACKEND_STORAGE_KEY,
  BACKENDS_STORAGE_KEY,
  LOCAL_BACKEND_ID,
} from '@/constants/storage';
import { createProfileId } from '@/utils/profile-utils';
import type { IBackendEndpoint } from '@/types';

export { ACTIVE_BACKEND_STORAGE_KEY, BACKENDS_STORAGE_KEY, LOCAL_BACKEND_ID };

const backends = ref<IBackendEndpoint[]>([]);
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

function toStoredBackend(endpoint: IBackendEndpoint): Omit<IBackendEndpoint, 'secret'> {
  return {
    id: endpoint.id,
    name: endpoint.name,
    host: endpoint.host,
    port: endpoint.port,
    useHttps: endpoint.useHttps,
  };
}

function persistBackends(): void {
  writeStorage(BACKENDS_STORAGE_KEY, JSON.stringify(backends.value.map(toStoredBackend)));
  void tauriBridge
    .saveBackendSecrets(backends.value.map((item) => ({ id: item.id, secret: item.secret })))
    .catch(() => {
      // Secrets stay in memory when the desktop vault is unavailable.
    });
}

function persistActiveBackendId() {
  writeStorage(ACTIVE_BACKEND_STORAGE_KEY, activeBackendId.value);
}

function normalizeEndpoint(raw: Partial<IBackendEndpoint>): IBackendEndpoint | null {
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

const activeBackend = computed<IBackendEndpoint | null>(() => {
  if (activeBackendId.value === LOCAL_BACKEND_ID || !activeBackendId.value) {
    return null;
  }
  return backends.value.find((b) => b.id === activeBackendId.value) ?? null;
});

const isRemoteMode = computed(() => activeBackend.value !== null);

function loadStoredBackends(): IBackendEndpoint[] {
  const rawList = readStorage(BACKENDS_STORAGE_KEY);
  const loaded: IBackendEndpoint[] = [];
  if (!rawList) return loaded;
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
  return loaded;
}

function applyActiveBackend(): void {
  const storedActive = readStorage(ACTIVE_BACKEND_STORAGE_KEY);
  if (
    storedActive
    && storedActive !== LOCAL_BACKEND_ID
    && backends.value.some((item) => item.id === storedActive)
  ) {
    activeBackendId.value = storedActive;
    return;
  }
  activeBackendId.value = LOCAL_BACKEND_ID;
}

export function initBackends(): Promise<void> {
  backends.value = loadStoredBackends();
  applyActiveBackend();
  return hydrateBackendSecrets();
}

async function hydrateBackendSecrets(): Promise<void> {
  const secrets = new Map(backends.value.map((item) => [item.id, item.secret]));
  try {
    const stored = await tauriBridge.loadBackendSecrets();
    for (const item of stored) {
      if (item.id && item.secret) secrets.set(item.id, item.secret);
    }
  } catch {
    // Keep secrets already loaded from a legacy localStorage record.
  }
  backends.value = backends.value.map((item) => ({
    ...item,
    secret: secrets.get(item.id) ?? item.secret,
  }));
  persistBackends();
}

export function upsertBackend(input: Partial<IBackendEndpoint>): IBackendEndpoint | null {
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
    const updated: IBackendEndpoint = {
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
  input: IBackendEndpoint,
): Promise<{ version: string; meta?: boolean }> {
  const client = MihomoClient.fromBackend(input);
  return client.getVersion();
}

export function formatBackendUrl(endpoint: IBackendEndpoint): string {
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
