import { describe, expect, it } from 'vitest';
import yaml from 'js-yaml';
import {
  aggregateTopChains,
  aggregateTopHosts,
  buildRuntimeYaml,
  buildShellProxyCommand,
  compareVersions,
  deriveProfileName,
  filterDisplayProxyGroups,
  formatBytes,
  formatDelay,
  formatSafeDateTime,
  formatSafeTime,
  getDelayTone,
  normalizeProviderSubInfo,
  orderProxyGroups,
  parseSubscriptionUserInfo,
  resolvePrimaryEntryGroup,
  resolveProxyChain,
  resolveSelectionCascade,
} from '@/utils/profile-utils';

interface IRuntimeYamlDoc {
  ipv6?: boolean;
  dns?: {
    enable?: boolean;
    ipv6?: boolean;
    'enhanced-mode'?: string;
    nameserver?: string[];
  };
  sniffer?: {
    enable?: boolean;
    sniff?: { TLS?: { ports?: number[] } };
  };
  tun?: {
    enable?: boolean;
    stack?: string;
    mtu?: number;
    'auto-route'?: boolean;
    'strict-route'?: boolean;
    'endpoint-independent-nat'?: boolean;
    'dns-hijack'?: string[];
  };
}
import type { IMihomoConnection, IMihomoProxy, IMihomoRule, IWispSettings } from '@/types';

const baseSettings: IWispSettings = {
  mixedPort: 17890,
  allowLan: false,
  mode: 'rule',
  logLevel: 'warning',
  systemProxy: false,
  corePath: null,
  activeProfileId: null,
  tunEnabled: false,
  tunStack: 'gvisor',
  tunAutoRoute: true,
  tunAutoDetectInterface: true,
  tunStrictRoute: false,
  tunMtu: 1500,
  ipv6: false,
  autoUpdateIntervalMins: 0,
  autoLaunch: false,
  silentStart: false,
  autoLightweightMode: false,
  autoLightweightDelayMins: 10,
};

describe('parseSubscriptionUserInfo', () => {
  it('parses valid subscription-userinfo headers', () => {
    const parsed = parseSubscriptionUserInfo(
      'upload=1048576; download=2097152; total=10737418240; expire=1800000000',
    );
    expect(parsed).toEqual({
      upload: 1048576,
      download: 2097152,
      total: 10737418240,
      expire: 1800000000,
    });
  });

  it('returns null when header is empty or lacks fields', () => {
    expect(parseSubscriptionUserInfo(undefined)).toBeNull();
    expect(parseSubscriptionUserInfo('foo=bar')).toBeNull();
  });
});

describe('buildRuntimeYaml', () => {
  it('strips controller keys and injects Wisp settings', () => {
    const raw = `
mixed-port: 7890
external-controller: 0.0.0.0:9090
secret: leaked-secret
mode: global
proxies:
  - name: NodeA
    type: ss
    server: 1.2.3.4
    port: 443
    cipher: aes-128-gcm
    password: pass
rules:
  - MATCH,NodeA
`;
    const output = buildRuntimeYaml(raw, baseSettings);
    const doc = yaml.load(output) as Record<string, unknown>;

    expect(doc['mixed-port']).toBe(17890);
    expect(doc['allow-lan']).toBe(false);
    expect(doc['mode']).toBe('rule');
    expect(doc['log-level']).toBe('warning');
    expect(doc['geodata-mode']).toBe(false);
    expect(doc['external-controller']).toBeUndefined();
    expect(doc['secret']).toBeUndefined();
    expect(Array.isArray(doc['proxies'])).toBe(true);
    expect(doc['rules']).toEqual(['MATCH,NodeA']);
  });

  it('throws localized error on invalid YAML or non-object root', () => {
    expect(() => buildRuntimeYaml('- item1\n- item2', baseSettings)).toThrow(
      /根节点必须是对象映射/,
    );
    expect(() => buildRuntimeYaml('foo: [unclosed', baseSettings)).toThrow(/YAML 格式无效/);
  });
});

describe('formatters and helpers', () => {
  it('formats byte sizes and delays cleanly', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(1536)).toBe('1.50 KB');
    expect(formatDelay(0)).toBe('—');
    expect(formatDelay(-1)).toBe('超时');
    expect(formatDelay(42)).toBe('42 ms');
  });

  it('classifies delay tones with 250ms fast and 500ms warning thresholds', () => {
    expect(getDelayTone(undefined)).toBe('muted');
    expect(getDelayTone(null)).toBe('muted');
    expect(getDelayTone(0)).toBe('muted');
    expect(getDelayTone(-1)).toBe('danger');
    expect(getDelayTone(1)).toBe('fast');
    expect(getDelayTone(150)).toBe('fast');
    expect(getDelayTone(234)).toBe('fast');
    expect(getDelayTone(250)).toBe('fast');
    expect(getDelayTone(251)).toBe('warning');
    expect(getDelayTone(400)).toBe('warning');
    expect(getDelayTone(500)).toBe('warning');
    expect(getDelayTone(501)).toBe('danger');
    expect(getDelayTone(963)).toBe('danger');
  });

  it('derives readable profile names and shell proxy command', () => {
    expect(deriveProfileName('https://sub.example.com/api/v1?token=1', 'My Airport.yaml')).toBe(
      'My Airport',
    );
    expect(deriveProfileName('https://sub.example.com/api/v1')).toBe('sub.example.com');
    expect(buildShellProxyCommand(17890)).toBe(
      'export https_proxy=http://127.0.0.1:17890 http_proxy=http://127.0.0.1:17890 all_proxy=socks5://127.0.0.1:17890',
    );
  });

  it('resolves nested proxy chains safely without infinite loops', () => {
    const proxies: Record<string, IMihomoProxy> = {
      PROXY: { name: 'PROXY', type: 'Selector', now: 'AUTO' },
      AUTO: { name: 'AUTO', type: 'URLTest', now: 'HK-01' },
      'HK-01': { name: 'HK-01', type: 'Shadowsocks' },
      LOOP_A: { name: 'LOOP_A', type: 'Selector', now: 'LOOP_B' },
      LOOP_B: { name: 'LOOP_B', type: 'Selector', now: 'LOOP_A' },
    };

    expect(resolveProxyChain(proxies, 'PROXY')).toEqual(['AUTO', 'HK-01']);
    expect(resolveProxyChain(proxies, 'LOOP_A')).toEqual(['LOOP_B']);
  });

  it('normalizes provider subscription info fields across casings', () => {
    expect(
      normalizeProviderSubInfo({
        Upload: 1024,
        Download: 2048,
        Total: 10240,
        Expire: 1800000000,
      }),
    ).toEqual({
      upload: 1024,
      download: 2048,
      total: 10240,
      expire: 1800000000,
    });

    expect(normalizeProviderSubInfo(null)).toBeNull();
  });

  it('injects tun and fallback dns blocks into runtime yaml when tunEnabled is true', () => {
    const raw = `
proxies:
  - name: NodeA
    type: ss
    server: 1.2.3.4
    port: 443
    cipher: aes-128-gcm
    password: pass
rules:
  - MATCH,NodeA
`;
    const output = buildRuntimeYaml(raw, {
      ...baseSettings,
      tunEnabled: true,
      tunStack: 'gvisor',
      ipv6: true,
    });
    const doc = yaml.load(output) as IRuntimeYamlDoc;

    expect(doc.ipv6).toBe(true);
    expect(doc.dns?.enable).toBe(true);
    expect(doc.dns?.ipv6).toBe(true);
    expect(doc.dns?.['enhanced-mode']).toBe('fake-ip');
    expect(doc.sniffer).toBeUndefined();
    expect(doc.tun?.enable).toBe(true);
    expect(doc.tun?.stack).toBe('gvisor');
    expect(doc.tun?.mtu).toBe(1500);
    expect(doc.tun?.['auto-route']).toBe(true);
    expect(doc.tun?.['strict-route']).toBe(false);
    expect(doc.tun?.['endpoint-independent-nat']).toBe(true);
    expect(doc.tun?.['dns-hijack']).toEqual(['any:53', 'tcp://any:53']);
  });

  it('syncs dns.ipv6 to false and preserves existing sniffer without force-injecting one', () => {
    const rawWithDns = `
dns:
  enable: true
  ipv6: true
  nameserver:
    - https://223.5.5.5/dns-query
tun:
  mtu: 1500
proxies:
  - name: NodeA
    type: ss
    server: 1.2.3.4
    port: 443
    cipher: aes-128-gcm
    password: pass
rules:
  - MATCH,NodeA
`;
    const output = buildRuntimeYaml(rawWithDns, {
      ...baseSettings,
      tunEnabled: true,
      ipv6: false,
    });
    const doc = yaml.load(output) as IRuntimeYamlDoc;

    expect(doc.dns?.ipv6).toBe(false);
    expect(doc.sniffer).toBeUndefined();
    expect(doc.tun?.stack).toBe('gvisor');
    expect(doc.tun?.['strict-route']).toBe(false);
    expect(doc.tun?.mtu).toBe(1500);
    expect(doc.tun?.['dns-hijack']).toEqual(['any:53', 'tcp://any:53']);

    const rawWithCustomSniffer = `
sniffer:
  enable: true
  sniff:
    TLS:
      ports: [443]
${rawWithDns}`;
    const preservedDoc = yaml.load(
      buildRuntimeYaml(rawWithCustomSniffer, { ...baseSettings, tunEnabled: true }),
    ) as IRuntimeYamlDoc;
    expect(preservedDoc.sniffer?.enable).toBe(true);
    expect(preservedDoc.sniffer?.sniff?.TLS?.ports).toEqual([443]);
  });

  it('orders proxy groups following GLOBAL.all original YAML order with GLOBAL last', () => {
    const proxies: Record<string, IMihomoProxy> = {
      GLOBAL: {
        name: 'GLOBAL',
        type: 'Selector',
        all: ['Auto', 'Proxy', 'Streaming', 'DIRECT'],
      },
      Streaming: { name: 'Streaming', type: 'Selector', all: ['NodeA'] },
      Auto: { name: 'Auto', type: 'URLTest', all: ['NodeA'] },
      Proxy: { name: 'Proxy', type: 'Selector', all: ['Auto', 'NodeA'] },
      NodeA: { name: 'NodeA', type: 'Shadowsocks' },
    };

    const ordered = orderProxyGroups(proxies).map((g) => g.name);
    expect(ordered).toEqual(['Auto', 'Proxy', 'Streaming', 'GLOBAL']);
  });

  it('places omitted root parent / MATCH group first and resolves primary entry group', () => {
    const proxies: Record<string, IMihomoProxy> = {
      GLOBAL: {
        name: 'GLOBAL',
        type: 'Selector',
        all: ['美国固定IP', '日本固定IP', '香港固定IP'],
        now: '美国固定IP',
      },
      美国固定IP: { name: '美国固定IP', type: 'Selector', all: ['US-1'], now: 'US-1' },
      日本固定IP: { name: '日本固定IP', type: 'Selector', all: ['JP-1'], now: 'JP-1' },
      香港固定IP: { name: '香港固定IP', type: 'Selector', all: ['HK-1'], now: 'HK-1' },
      AI云边规则选组: {
        name: 'AI云边规则选组',
        type: 'Selector',
        all: ['美国固定IP', '日本固定IP', '香港固定IP'],
        now: '日本固定IP',
      },
      'US-1': { name: 'US-1', type: 'anytls' },
      'JP-1': { name: 'JP-1', type: 'anytls' },
      'HK-1': { name: 'HK-1', type: 'anytls' },
    };

    const orderedNoRules = orderProxyGroups(proxies);
    expect(orderedNoRules.map((g) => g.name)).toEqual([
      'AI云边规则选组',
      '美国固定IP',
      '日本固定IP',
      '香港固定IP',
      'GLOBAL',
    ]);

    const rules: IMihomoRule[] = [
      { type: 'GEOIP', payload: 'CN', proxy: 'DIRECT' },
      { type: 'MATCH', payload: '', proxy: 'AI云边规则选组' },
    ];
    const orderedWithRules = orderProxyGroups(proxies, rules);
    expect(orderedWithRules[0]?.name).toBe('AI云边规则选组');

    expect(resolvePrimaryEntryGroup(orderedNoRules, 'rule')?.name).toBe('AI云边规则选组');
    expect(resolvePrimaryEntryGroup(orderedNoRules, 'global', rules)?.name).toBe('GLOBAL');
    expect(resolvePrimaryEntryGroup(orderedNoRules, 'direct', rules)).toBeNull();

    // Even if GLOBAL.all included sub-groups before a custom MATCH target, MATCH wins in rule mode
    const overrideRules: IMihomoRule[] = [{ type: 'MATCH', payload: '', proxy: '香港固定IP' }];
    expect(
      resolvePrimaryEntryGroup(orderProxyGroups(proxies, overrideRules), 'rule', overrideRules)
        ?.name,
    ).toBe('香港固定IP');
  });

  it('compares Mihomo version tags accurately', () => {
    expect(compareVersions('v1.19.2', 'v1.19.10')).toBe(-1);
    expect(compareVersions('1.19.10', 'v1.19.10')).toBe(0);
    expect(compareVersions('v1.20.0-alpha1', 'v1.19.99')).toBe(1);
    expect(compareVersions(null, 'v1.19.10')).toBe(0);
  });

  it('aggregates top hosts and top outbound chains with percentages', () => {
    const conns: IMihomoConnection[] = [
      {
        id: '1',
        metadata: { host: 'github.com' },
        upload: 100,
        download: 500,
        start: '2026-01-01T00:00:00Z',
        chains: ['HK-01', 'PROXY'],
        rule: 'MATCH',
        rulePayload: '',
      },
      {
        id: '2',
        metadata: { host: 'github.com' },
        upload: 50,
        download: 150,
        start: '2026-01-01T00:00:01Z',
        chains: ['HK-01', 'PROXY'],
        rule: 'MATCH',
        rulePayload: '',
      },
      {
        id: '3',
        metadata: { host: 'google.com' },
        upload: 50,
        download: 150,
        start: '2026-01-01T00:00:02Z',
        chains: ['JP-01', 'PROXY'],
        rule: 'MATCH',
        rulePayload: '',
      },
    ];

    const hosts = aggregateTopHosts(conns, 5);
    expect(hosts).toHaveLength(2);
    expect(hosts[0]).toMatchObject({ label: 'github.com', total: 800, count: 2, percent: 80 });
    expect(hosts[1]).toMatchObject({ label: 'google.com', total: 200, count: 1, percent: 20 });

    const chains = aggregateTopChains(conns, 5);
    expect(chains[0]).toMatchObject({ label: 'HK-01', total: 800, count: 2, percent: 80 });
  });

  it('preserves enabled dns config and disables tun cleanly when tunEnabled is false', () => {
    const rawWithDnsAndTun = `
dns:
  enable: true
  nameserver:
    - 1.1.1.1
tun:
  enable: true
  stack: system
proxies:
  - name: NodeA
    type: ss
    server: 1.2.3.4
    port: 443
    cipher: aes-128-gcm
    password: pass
rules:
  - MATCH,NodeA
`;
    const tunOnDoc = yaml.load(
      buildRuntimeYaml(rawWithDnsAndTun, { ...baseSettings, tunEnabled: true }),
    ) as IRuntimeYamlDoc;
    expect(tunOnDoc.dns?.nameserver).toEqual(['1.1.1.1']);
    expect(tunOnDoc.tun?.enable).toBe(true);

    const tunOffDoc = yaml.load(
      buildRuntimeYaml(rawWithDnsAndTun, { ...baseSettings, tunEnabled: false }),
    ) as IRuntimeYamlDoc;
    expect(tunOffDoc.tun?.enable).toBe(false);
  });

  it('handles empty and zero-byte connections safely in traffic rank aggregation', () => {
    expect(aggregateTopHosts([])).toEqual([]);
    expect(aggregateTopChains([])).toEqual([]);

    const zeroConn: IMihomoConnection[] = [
      {
        id: 'z1',
        metadata: { destinationIP: '8.8.8.8' },
        upload: 0,
        download: 0,
        start: '2026-01-01T00:00:00Z',
        chains: [],
        rule: 'MATCH',
        rulePayload: '',
      },
    ];
    expect(aggregateTopHosts(zeroConn)[0]).toMatchObject({
      label: '8.8.8.8',
      total: 0,
      percent: 0,
    });
    expect(aggregateTopChains(zeroConn)[0]).toMatchObject({
      label: 'DIRECT',
      total: 0,
      percent: 0,
    });
  });

  it('formats dates safely and survives malformed connection metadata/chains', () => {
    expect(formatSafeTime(null)).toBe('—');
    expect(formatSafeTime('not-a-date')).toBe('—');
    expect(formatSafeDateTime(undefined)).toBe('—');
    expect(formatSafeDateTime('invalid-iso')).toBe('—');
    expect(formatSafeTime('2026-01-01T12:34:56Z')).not.toBe('—');
    expect(formatSafeDateTime('2026-01-01T12:34:56Z')).not.toBe('—');

    const malformed = [
      {
        id: 'm1',
        metadata: undefined,
        upload: 10,
        download: 20,
        start: '',
        chains: undefined,
        rule: 'MATCH',
        rulePayload: '',
      },
    ] as unknown as IMihomoConnection[];

    expect(aggregateTopHosts(malformed)[0]).toMatchObject({ label: '未知目标', total: 30 });
    expect(aggregateTopChains(malformed)[0]).toMatchObject({ label: 'DIRECT', total: 30 });
  });

  it('filters pure wrapper Selector groups and GLOBAL in rule mode with safe fallback', () => {
    const proxies: Record<string, IMihomoProxy> = {
      GLOBAL: { name: 'GLOBAL', type: 'Selector', all: ['Entry', 'HK', 'JP'], now: 'Entry' },
      Entry: { name: 'Entry', type: 'Selector', all: ['HK', 'JP'], now: 'HK' },
      HK: { name: 'HK', type: 'Selector', all: ['HK-1', 'HK-2'], now: 'HK-1' },
      JP: { name: 'JP', type: 'Selector', all: ['JP-1'], now: 'JP-1' },
      'HK-1': { name: 'HK-1', type: 'Shadowsocks' },
      'HK-2': { name: 'HK-2', type: 'Shadowsocks' },
      'JP-1': { name: 'JP-1', type: 'Shadowsocks' },
    };
    const ordered = orderProxyGroups(proxies, [{ type: 'MATCH', payload: '', proxy: 'Entry' }]);

    const ruleDisplay = filterDisplayProxyGroups(ordered, proxies, 'rule');
    expect(ruleDisplay.map((g) => g.name)).toEqual(['HK', 'JP']);

    const globalDisplay = filterDisplayProxyGroups(ordered, proxies, 'global');
    expect(globalDisplay.map((g) => g.name)).toEqual(['HK', 'JP', 'GLOBAL']);

    // Fallback: if all groups were pure wrappers, never return an empty array
    const wrapperOnlyProxies: Record<string, IMihomoProxy> = {
      GroupA: { name: 'GroupA', type: 'Selector', all: ['GroupB'], now: 'GroupB' },
      GroupB: { name: 'GroupB', type: 'Selector', all: ['GroupA'], now: 'GroupA' },
    };
    const wrapperOrdered = orderProxyGroups(wrapperOnlyProxies, []);
    expect(filterDisplayProxyGroups(wrapperOrdered, wrapperOnlyProxies, 'rule')).toHaveLength(2);
  });

  it('resolves bottom-up cascade steps across nested Selector groups, global, and direct modes', () => {
    const proxies: Record<string, IMihomoProxy> = {
      GLOBAL: { name: 'GLOBAL', type: 'Selector', all: ['Entry', 'HK', 'JP', 'JP-1'], now: 'Entry' },
      Entry: { name: 'Entry', type: 'Selector', all: ['HK', 'JP'], now: 'HK' },
      HK: { name: 'HK', type: 'Selector', all: ['HK-1'], now: 'HK-1' },
      JP: { name: 'JP', type: 'Selector', all: ['JP-1', 'JP-2'], now: 'JP-1' },
      'HK-1': { name: 'HK-1', type: 'Shadowsocks' },
      'JP-1': { name: 'JP-1', type: 'Shadowsocks' },
      'JP-2': { name: 'JP-2', type: 'Shadowsocks' },
    };
    const rules: IMihomoRule[] = [{ type: 'MATCH', payload: '', proxy: 'Entry' }];
    const groups = orderProxyGroups(proxies, rules);

    // Selecting JP-2 inside inactive group JP cascades JP -> JP-2 first, then Entry -> JP
    expect(resolveSelectionCascade(proxies, groups, 'rule', rules, 'JP', 'JP-2')).toEqual([
      { group: 'JP', node: 'JP-2' },
      { group: 'Entry', node: 'JP' },
    ]);

    // Even if JP already had now === 'JP-1', clicking JP-1 still switches Entry -> JP
    expect(resolveSelectionCascade(proxies, groups, 'rule', rules, 'JP', 'JP-1')).toEqual([
      { group: 'JP', node: 'JP-1' },
      { group: 'Entry', node: 'JP' },
    ]);

    // Selecting inside already-active HK does not emit redundant Entry -> HK step
    expect(resolveSelectionCascade(proxies, groups, 'rule', rules, 'HK', 'HK-1')).toEqual([
      { group: 'HK', node: 'HK-1' },
    ]);

    // Global mode cascades directly when GLOBAL contains target, or through Entry when nested
    expect(resolveSelectionCascade(proxies, groups, 'global', rules, 'JP', 'JP-2')).toEqual([
      { group: 'JP', node: 'JP-2' },
      { group: 'GLOBAL', node: 'JP' },
    ]);

    const nestedGlobalProxies: Record<string, IMihomoProxy> = {
      ...proxies,
      GLOBAL: { name: 'GLOBAL', type: 'Selector', all: ['Entry'], now: 'HK' },
    };
    const nestedGroups = orderProxyGroups(nestedGlobalProxies, rules);
    expect(
      resolveSelectionCascade(nestedGlobalProxies, nestedGroups, 'global', rules, 'JP', 'JP-2'),
    ).toEqual([
      { group: 'JP', node: 'JP-2' },
      { group: 'Entry', node: 'JP' },
      { group: 'GLOBAL', node: 'Entry' },
    ]);

    // Direct mode never cascades ancestors
    expect(resolveSelectionCascade(proxies, groups, 'direct', rules, 'JP', 'JP-2')).toEqual([
      { group: 'JP', node: 'JP-2' },
    ]);
  });
});
