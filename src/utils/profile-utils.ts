import yaml from 'js-yaml';
import type {
  IMihomoConnection,
  IMihomoProviderSubscriptionInfo,
  IMihomoProxy,
  IMihomoRule,
  ProxyMode,
  ISubscriptionUserInfo,
  ITrafficRankItem,
  IWispSettings,
} from '@/types';

const STRIPPED_CONTROLLER_KEYS = [
  'external-controller',
  'external-controller-tls',
  'external-controller-unix',
  'external-controller-pipe',
  'external-ui',
  'external-ui-url',
  'secret',
] as const;

export function parseSubscriptionUserInfo(header?: string | null): ISubscriptionUserInfo | null {
  if (!header) return null;

  let upload = 0;
  let download = 0;
  let total = 0;
  let expire: number | null = null;
  let found = false;

  for (const part of header.split(';')) {
    const [rawKey, rawVal] = part.trim().split('=');
    if (!rawKey || rawVal === undefined) continue;
    const key = rawKey.trim().toLowerCase();
    const num = Number(rawVal.trim());
    if (!Number.isFinite(num) || num < 0) continue;

    if (key === 'upload') {
      upload = Math.floor(num);
      found = true;
    } else if (key === 'download') {
      download = Math.floor(num);
      found = true;
    } else if (key === 'total') {
      total = Math.floor(num);
      found = true;
    } else if (key === 'expire') {
      expire = Math.floor(num);
      found = true;
    }
  }

  return found ? { upload, download, total, expire } : null;
}

export function buildRuntimeYaml(rawProfileYaml: string, settings: IWispSettings): string {
  let parsed: unknown;
  try {
    parsed = yaml.load(rawProfileYaml);
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    throw new Error(`YAML 格式无效：${message}`, { cause: err });
  }

  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    throw new Error('配置格式无效：根节点必须是对象映射');
  }

  const config: Record<string, unknown> = { ...(parsed as Record<string, unknown>) };

  for (const key of STRIPPED_CONTROLLER_KEYS) {
    delete config[key];
  }

  config['mixed-port'] = settings.mixedPort;
  config['allow-lan'] = settings.allowLan;
  config['mode'] = settings.mode;
  config['log-level'] = settings.logLevel;
  config['ipv6'] = settings.ipv6;

  if (config['geodata-mode'] === undefined) {
    config['geodata-mode'] = false;
  }

  if (settings.tunEnabled) {
    const existingDns =
      config['dns'] && typeof config['dns'] === 'object' && !Array.isArray(config['dns'])
        ? (config['dns'] as Record<string, unknown>)
        : null;
    if (existingDns?.['enable'] !== true) {
      config['dns'] = {
        ...(existingDns ?? {}),
        enable: true,
        ipv6: settings.ipv6,
        'enhanced-mode': 'fake-ip',
        'fake-ip-range': '198.18.0.1/16',
        nameserver: ['223.5.5.5', '119.29.29.29'],
        fallback: ['https://1.1.1.1/dns-query', 'https://8.8.8.8/dns-query'],
      };
    } else {
      config['dns'] = {
        ...existingDns,
        ipv6: settings.ipv6,
      };
    }

    const existingTun =
      config['tun'] && typeof config['tun'] === 'object' && !Array.isArray(config['tun'])
        ? (config['tun'] as Record<string, unknown>)
        : {};
    const existingHijack = Array.isArray(existingTun['dns-hijack'])
      ? existingTun['dns-hijack'].map(String)
      : [];
    const dnsHijack = Array.from(new Set([...existingHijack, 'any:53', 'tcp://any:53']));

    config['tun'] = {
      ...existingTun,
      enable: true,
      stack: settings.tunStack || 'gvisor',
      'auto-route': settings.tunAutoRoute,
      'auto-detect-interface': settings.tunAutoDetectInterface,
      'strict-route': settings.tunStrictRoute,
      'endpoint-independent-nat': true,
      mtu: settings.tunMtu || 1500,
      'dns-hijack': dnsHijack,
    };
  } else if (config['tun'] && typeof config['tun'] === 'object' && !Array.isArray(config['tun'])) {
    config['tun'] = {
      ...(config['tun'] as Record<string, unknown>),
      enable: false,
    };
  }

  if (!Array.isArray(config['rules'])) {
    config['rules'] = ['MATCH,DIRECT'];
  }

  return yaml.dump(config, {
    lineWidth: -1,
    noRefs: true,
    sortKeys: false,
  });
}

export function deriveProfileName(url: string, filename?: string | null): string {
  if (filename?.trim()) {
    return filename.replace(/\.(yaml|yml|txt)$/i, '').trim() || '未命名订阅';
  }
  try {
    const parsed = new URL(url);
    return parsed.hostname || '未命名订阅';
  } catch {
    return '未命名订阅';
  }
}

export function createProfileId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID().slice(0, 8);
  }
  return Math.random().toString(36).slice(2, 10);
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let idx = 0;
  let value = bytes;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  const precision = idx === 0 ? 0 : value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(precision)} ${units[idx]}`;
}

export function formatSpeed(bytesPerSec: number): string {
  return `${formatBytes(bytesPerSec)}/s`;
}

export function formatDelay(ms?: number | null): string {
  if (ms === -1) return '超时';
  if (ms === undefined || ms === null || ms <= 0) return '—';
  return `${ms} ms`;
}

export type DelayTone = 'fast' | 'warning' | 'danger' | 'muted';

/**
 * Classify a proxy latency measurement (ms) into a semantic UI tone.
 */
export function getDelayTone(ms?: number | null): DelayTone {
  if (ms === -1) return 'danger';
  if (ms === undefined || ms === null || ms <= 0) return 'muted';
  if (ms <= 250) return 'fast';
  if (ms <= 500) return 'warning';
  return 'danger';
}

export function formatExpireDate(unixSeconds?: number | null): string | null {
  if (!unixSeconds || unixSeconds <= 0) return null;
  const date = new Date(unixSeconds * 1000);
  if (Number.isNaN(date.getTime())) return null;
  return date.toISOString().slice(0, 10);
}

export function formatSafeTime(value?: string | number | null): string {
  if (value === undefined || value === null || value === '') return '—';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return '—';
  return date.toLocaleTimeString('zh-CN', { hour12: false });
}

export function formatSafeDateTime(value?: string | number | null): string {
  if (value === undefined || value === null || value === '') return '—';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return '—';
  return date.toLocaleString('zh-CN', { hour12: false });
}

export function buildShellProxyCommand(port: number): string {
  return `export https_proxy=http://127.0.0.1:${port} http_proxy=http://127.0.0.1:${port} all_proxy=socks5://127.0.0.1:${port}`;
}

/**
 * Follow nested `now` selections in Mihomo proxy groups while guarding against cycles.
 */
export function resolveProxyChain(
  proxies: Record<string, IMihomoProxy>,
  startGroup: string,
  maxDepth = 6,
): string[] {
  const chain: string[] = [];
  const visited = new Set<string>([startGroup]);
  let current = proxies[startGroup]?.now;

  while (current && chain.length < maxDepth && !visited.has(current)) {
    visited.add(current);
    chain.push(current);
    const nextProxy = proxies[current];
    if (!nextProxy?.now) break;
    current = nextProxy.now;
  }

  return chain;
}

export function normalizeProviderSubInfo(
  info?: IMihomoProviderSubscriptionInfo | null,
): ISubscriptionUserInfo | null {
  if (!info) return null;
  const upload = info.Upload ?? info.upload ?? 0;
  const download = info.Download ?? info.download ?? 0;
  const total = info.Total ?? info.total ?? 0;
  const expireRaw = info.Expire ?? info.expire;
  const expire = typeof expireRaw === 'number' && expireRaw > 0 ? expireRaw : null;

  if (upload <= 0 && download <= 0 && total <= 0 && expire === null) {
    return null;
  }

  return {
    upload: Math.max(0, Math.floor(upload)),
    download: Math.max(0, Math.floor(download)),
    total: Math.max(0, Math.floor(total)),
    expire,
  };
}

const SELECTABLE_GROUP_TYPES = new Set(['Selector', 'URLTest', 'Fallback', 'LoadBalance']);

/**
 * Order proxy groups prioritizing the MATCH rule / omitted root parent group,
 * then GLOBAL.all (original YAML order), remaining groups, and GLOBAL last.
 */
export function orderProxyGroups(
  proxies: Record<string, IMihomoProxy>,
  rules?: IMihomoRule[],
): IMihomoProxy[] {
  const selectableMap = new Map<string, IMihomoProxy>();
  for (const item of Object.values(proxies)) {
    if (SELECTABLE_GROUP_TYPES.has(item.type) && Array.isArray(item.all) && item.all.length > 0) {
      selectableMap.set(item.name, item);
    }
  }

  const referencedByNonGlobal = new Set<string>();
  for (const group of selectableMap.values()) {
    if (group.name === 'GLOBAL') continue;
    for (const member of group.all ?? []) {
      if (member !== group.name && selectableMap.has(member)) {
        referencedByNonGlobal.add(member);
      }
    }
  }

  const matchRule = rules?.find((r) => r.type.trim().toUpperCase() === 'MATCH');
  const matchTargetName = matchRule?.proxy?.trim();
  const matchTarget =
    matchTargetName && matchTargetName !== 'GLOBAL'
      ? selectableMap.get(matchTargetName)
      : undefined;

  const globalOrder = proxies.GLOBAL?.all ?? [];
  const globalOrderSet = new Set(globalOrder);

  const rootParentGroups = Array.from(selectableMap.values())
    .filter((g) => {
      if (g.name === 'GLOBAL') return false;
      if (globalOrderSet.has(g.name)) return false;
      if (referencedByNonGlobal.has(g.name)) return false;
      return (g.all ?? []).some((member) => member !== g.name && selectableMap.has(member));
    })
    .sort((a, b) => {
      const aManual = a.type === 'Selector' ? 0 : 1;
      const bManual = b.type === 'Selector' ? 0 : 1;
      return aManual - bManual;
    });

  const ordered: IMihomoProxy[] = [];
  const seen = new Set<string>();

  if (matchTarget && !seen.has(matchTarget.name)) {
    ordered.push(matchTarget);
    seen.add(matchTarget.name);
  }

  for (const rootGroup of rootParentGroups) {
    if (!seen.has(rootGroup.name)) {
      ordered.push(rootGroup);
      seen.add(rootGroup.name);
    }
  }

  for (const name of globalOrder) {
    if (name === 'GLOBAL' || seen.has(name)) continue;
    const group = selectableMap.get(name);
    if (group) {
      ordered.push(group);
      seen.add(name);
    }
  }

  const remaining = Array.from(selectableMap.values())
    .filter((g) => g.name !== 'GLOBAL' && !seen.has(g.name))
    .sort((a, b) => {
      const aManual = a.type === 'Selector' ? 0 : 1;
      const bManual = b.type === 'Selector' ? 0 : 1;
      return aManual - bManual;
    });

  ordered.push(...remaining);

  const globalGroup = selectableMap.get('GLOBAL');
  if (globalGroup) {
    ordered.push(globalGroup);
  }

  return ordered;
}

/**
 * Determine the primary entry proxy group active for the current routing mode.
 */
export function resolvePrimaryEntryGroup(
  groups: IMihomoProxy[],
  mode: ProxyMode,
  rules?: IMihomoRule[],
): IMihomoProxy | null {
  if (mode === 'direct' || groups.length === 0) return null;
  if (mode === 'global') {
    return groups.find((g) => g.name === 'GLOBAL') ?? groups[0] ?? null;
  }

  const matchRule = rules?.find((r) => r.type.trim().toUpperCase() === 'MATCH');
  const matchTargetName = matchRule?.proxy?.trim();
  if (matchTargetName && matchTargetName !== 'GLOBAL') {
    const targetGroup = groups.find((g) => g.name === matchTargetName);
    if (targetGroup) return targetGroup;
  }

  const groupMap = new Map(groups.map((g) => [g.name, g]));
  const referencedByNonGlobal = new Set<string>();
  for (const g of groups) {
    if (g.name === 'GLOBAL') continue;
    for (const member of g.all ?? []) {
      if (member !== g.name && groupMap.has(member)) {
        referencedByNonGlobal.add(member);
      }
    }
  }

  const rootParent = groups.find(
    (g) =>
      g.name !== 'GLOBAL'
      && !referencedByNonGlobal.has(g.name)
      && (g.all ?? []).some((m) => m !== g.name && groupMap.has(m)),
  );
  if (rootParent) return rootParent;

  return groups.find((g) => g.name !== 'GLOBAL') ?? groups[0] ?? null;
}

/**
 * Filter out redundant pure-wrapper Selector groups (whose members are all other Selector groups)
 * and `GLOBAL` in rule mode (when other groups exist), so the UI surfaces concrete node groups directly.
 */
export function filterDisplayProxyGroups(
  groups: IMihomoProxy[],
  proxies: Record<string, IMihomoProxy>,
  mode: ProxyMode,
): IMihomoProxy[] {
  if (groups.length === 0) return groups;

  const selectorGroupSet = new Set(
    groups.filter((g) => g.type === 'Selector').map((g) => g.name),
  );
  for (const item of Object.values(proxies)) {
    if (item.type === 'Selector') {
      selectorGroupSet.add(item.name);
    }
  }

  const isPureSelectorWrapper = (g: IMihomoProxy): boolean => {
    if (g.name === 'GLOBAL' || g.type !== 'Selector') return false;
    const members = g.all ?? [];
    return (
      members.length > 0
      && members.every((m) => m !== g.name && selectorGroupSet.has(m))
    );
  };

  let filtered = groups.filter((g) => !isPureSelectorWrapper(g));
  if (mode === 'rule') {
    const nonGlobal = filtered.filter((g) => g.name !== 'GLOBAL');
    if (nonGlobal.length > 0) {
      filtered = nonGlobal;
    }
  }

  return filtered.length > 0 ? filtered : groups;
}

/**
 * Compute bottom-up Mihomo proxy selection steps so selecting any node in a Selector group
 * automatically cascades through any ancestor Selector groups to the active entry group.
 */
export function resolveSelectionCascade(
  proxies: Record<string, IMihomoProxy>,
  groups: IMihomoProxy[],
  mode: ProxyMode,
  rules: IMihomoRule[],
  targetGroup: string,
  targetNode: string,
): Array<{ group: string; node: string }> {
  const steps: Array<{ group: string; node: string }> = [
    { group: targetGroup, node: targetNode },
  ];

  if (mode === 'direct') {
    return steps;
  }

  const entryGroup = resolvePrimaryEntryGroup(groups, mode, rules);
  if (!entryGroup || entryGroup.name === targetGroup) {
    return steps;
  }

  if (entryGroup.type === 'Selector') {
    const queue: string[][] = [[entryGroup.name]];
    const visited = new Set<string>([entryGroup.name]);
    let foundPath: string[] | null = null;

    while (queue.length > 0) {
      const path = queue.shift()!;
      const tail = path[path.length - 1];
      if (tail === targetGroup) {
        foundPath = path;
        break;
      }
      const tailProxy = proxies[tail];
      if (!tailProxy || tailProxy.type !== 'Selector') continue;
      for (const member of tailProxy.all ?? []) {
        if (visited.has(member)) continue;
        if (member === targetGroup || proxies[member]?.type === 'Selector') {
          visited.add(member);
          queue.push([...path, member]);
        }
      }
    }

    if (foundPath) {
      for (let i = foundPath.length - 2; i >= 0; i -= 1) {
        const parentGroup = foundPath[i];
        const childTarget = foundPath[i + 1];
        if (proxies[parentGroup]?.now !== childTarget) {
          steps.push({ group: parentGroup, node: childTarget });
        }
      }
      return steps;
    }

    if ((entryGroup.all ?? []).includes(targetNode) && entryGroup.now !== targetNode) {
      steps.push({ group: entryGroup.name, node: targetNode });
    }
  }

  return steps;
}

function parseVersionParts(raw?: string | null): number[] {
  if (!raw) return [];
  const cleaned = raw
    .trim()
    .replace(/^v/i, '')
    .split(/[-+\s]/)[0];
  if (!cleaned) return [];
  return cleaned.split('.').map((part) => {
    const n = Number.parseInt(part, 10);
    return Number.isFinite(n) ? n : 0;
  });
}

/**
 * Compare two semver-like strings (`v1.19.2` vs `1.19.10`).
 * Returns -1 when current < latest, 0 when equal or unparseable, 1 when current > latest.
 */
export function compareVersions(current?: string | null, latest?: string | null): number {
  const a = parseVersionParts(current);
  const b = parseVersionParts(latest);
  if (a.length === 0 || b.length === 0) return 0;
  const len = Math.max(a.length, b.length);
  for (let i = 0; i < len; i += 1) {
    const av = a[i] ?? 0;
    const bv = b[i] ?? 0;
    if (av < bv) return -1;
    if (av > bv) return 1;
  }
  return 0;
}

function aggregateConnectionsByKey(
  connections: IMihomoConnection[],
  keyExtractor: (conn: IMihomoConnection) => string,
  limit = 5,
): ITrafficRankItem[] {
  const buckets = new Map<string, { download: number; upload: number; count: number }>();
  let grandTotal = 0;

  for (const conn of connections) {
    const label = keyExtractor(conn) || '未知';
    const download = Math.max(0, conn.download || 0);
    const upload = Math.max(0, conn.upload || 0);
    grandTotal += download + upload;
    const prev = buckets.get(label);
    if (prev) {
      prev.download += download;
      prev.upload += upload;
      prev.count += 1;
    } else {
      buckets.set(label, { download, upload, count: 1 });
    }
  }

  return Array.from(buckets.entries())
    .map(([label, stats]) => {
      const total = stats.download + stats.upload;
      const percent = grandTotal > 0 ? Math.round((total / grandTotal) * 100) : 0;
      return {
        label,
        download: stats.download,
        upload: stats.upload,
        total,
        count: stats.count,
        percent,
      };
    })
    .sort((a, b) => b.total - a.total || b.count - a.count)
    .slice(0, limit);
}

export function aggregateTopHosts(connections: IMihomoConnection[], limit = 5): ITrafficRankItem[] {
  return aggregateConnectionsByKey(
    connections,
    (conn) => conn.metadata?.host || conn.metadata?.destinationIP || '未知目标',
    limit,
  );
}

export function aggregateTopChains(
  connections: IMihomoConnection[],
  limit = 5,
): ITrafficRankItem[] {
  return aggregateConnectionsByKey(
    connections,
    (conn) => {
      const chains = Array.isArray(conn.chains) ? conn.chains : [];
      return chains[0] || chains[chains.length - 1] || 'DIRECT';
    },
    limit,
  );
}
