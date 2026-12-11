export type ProxyMode = 'rule' | 'global' | 'direct';
export type LogLevel = 'silent' | 'error' | 'warning' | 'info' | 'debug';
export type MihomoLogLevel = 'debug' | 'info' | 'warning' | 'error';
export type TunStack = 'mixed' | 'system' | 'gvisor';
export type NavTab =
  | 'overview'
  | 'proxies'
  | 'profiles'
  | 'rules'
  | 'connections'
  | 'logs'
  | 'settings';
export type ThemeColorId = 'blue' | 'cyan' | 'emerald' | 'violet' | 'rose' | 'orange';
export type ThemeMode = 'light' | 'dark' | 'system';

export interface CoreStatus {
  running: boolean;
  port: number;
  secret: string;
  binaryPath: string | null;
  version: string | null;
  lastError: string | null;
}

export interface TunPrivilegeStatus {
  supported: boolean;
  authorized: boolean;
  binaryPath: string | null;
  message: string;
}

export interface WispSettings {
  mixedPort: number;
  allowLan: boolean;
  mode: ProxyMode;
  logLevel: LogLevel;
  systemProxy: boolean;
  corePath: string | null;
  activeProfileId: string | null;
  tunEnabled: boolean;
  tunStack: TunStack;
  tunAutoRoute: boolean;
  tunAutoDetectInterface: boolean;
  tunStrictRoute: boolean;
  tunMtu: number;
  ipv6: boolean;
  autoUpdateIntervalMins: number;
  autoLaunch: boolean;
  silentStart: boolean;
  autoLightweightMode: boolean;
  autoLightweightDelayMins: number;
}

export interface SubscriptionUserInfo {
  upload: number;
  download: number;
  total: number;
  expire: number | null;
}

export interface ProfileMeta {
  id: string;
  name: string;
  url: string | null;
  homeUrl?: string | null;
  updatedAt: number;
  userinfo: SubscriptionUserInfo | null;
}

export interface FetchedSubscription {
  body: string;
  userinfo: SubscriptionUserInfo | null;
  filename: string | null;
  homeUrl: string | null;
}

export interface AppPaths {
  appDataDir: string;
  runtimeConfigPath: string;
}

export interface ProxyDelayEntry {
  time: string;
  delay: number;
}

export interface MihomoProxy {
  name: string;
  type: string;
  now?: string;
  all?: string[];
  history?: ProxyDelayEntry[];
  alive?: boolean;
  udp?: boolean;
}

export interface MihomoProxiesResponse {
  proxies: Record<string, MihomoProxy>;
}

export interface TrafficTick {
  up: number;
  down: number;
}

export interface MemoryTick {
  inuse: number;
  oslimit: number;
}

export interface MihomoRule {
  type: string;
  payload: string;
  proxy: string;
  size?: number;
}

export interface MihomoRulesResponse {
  rules: MihomoRule[];
}

export interface MihomoLogEntry {
  id: number;
  time: string;
  type: MihomoLogLevel;
  payload: string;
}

export interface MihomoProviderSubscriptionInfo {
  Upload?: number;
  Download?: number;
  Total?: number;
  Expire?: number;
  upload?: number;
  download?: number;
  total?: number;
  expire?: number;
}

export interface MihomoProxyProvider {
  name: string;
  type: string;
  vehicleType: string;
  proxies: MihomoProxy[];
  updatedAt?: string;
  subscriptionInfo?: MihomoProviderSubscriptionInfo;
}

export interface MihomoProxyProvidersResponse {
  providers: Record<string, MihomoProxyProvider>;
}

export interface MihomoRuleProvider {
  name: string;
  type: string;
  behavior: string;
  format?: string;
  vehicleType: string;
  ruleCount: number;
  updatedAt?: string;
}

export interface MihomoRuleProvidersResponse {
  providers: Record<string, MihomoRuleProvider>;
}

export interface DnsAnswer {
  name: string;
  type: number;
  TTL: number;
  data: string;
}

export interface DnsQueryResponse {
  Status: number;
  Answer?: DnsAnswer[];
  Comment?: string;
}

export interface ClosedConnection extends MihomoConnection {
  closedAt: number;
}

export interface BackendEndpoint {
  id: string;
  name: string;
  host: string;
  port: number;
  secret: string;
  useHttps: boolean;
}

export interface MihomoRuntimeConfig {
  port?: number;
  'socks-port'?: number;
  'mixed-port'?: number;
  'allow-lan'?: boolean;
  mode?: ProxyMode;
  'log-level'?: LogLevel;
  ipv6?: boolean;
  sniffing?: boolean;
  tun?: {
    enable?: boolean;
    device?: string;
    stack?: TunStack;
    'auto-route'?: boolean;
    'auto-detect-interface'?: boolean;
    'strict-route'?: boolean;
    mtu?: number;
  };
}

export interface RuntimeInfo {
  tunEnable: boolean;
  tunDevice: string;
  tunStack: string;
  tunMtu: number;
  mixedPort: number;
  sniffing: boolean;
}

export interface ActiveNodeSummary {
  mode: ProxyMode;
  groupName: string | null;
  leafName: string;
  chain: string[];
  protocol: string | null;
  delay: number | undefined;
}

export interface ConnectivityTarget {
  name: string;
  url: string;
}

export interface ConnectivityResult {
  name: string;
  url: string;
  ok: boolean;
  latencyMs: number | null;
  status: number | null;
  error: string | null;
}

export interface ConnectivityReport {
  exitIp: string | null;
  viaProxy: boolean;
  results: ConnectivityResult[];
}

export interface CoreReleaseInfo {
  latestVersion: string;
  releaseUrl: string;
  publishedAt: string | null;
}

export interface CoreUpdateInfo {
  currentVersion: string | null;
  latestVersion: string;
  hasUpdate: boolean;
  releaseUrl: string;
  publishedAt: string | null;
  checkedAt: number;
}

export interface TrafficRankItem {
  label: string;
  download: number;
  upload: number;
  total: number;
  count: number;
  percent: number;
}

export interface MihomoConnectionMetadata {
  network?: string;
  type?: string;
  sourceIP?: string;
  destinationIP?: string;
  sourcePort?: string;
  destinationPort?: string;
  host?: string;
  dnsMode?: string;
  processPath?: string;
}

export interface MihomoConnection {
  id: string;
  metadata: MihomoConnectionMetadata;
  upload: number;
  download: number;
  start: string;
  chains: string[];
  rule: string;
  rulePayload: string;
}

export interface MihomoConnectionsSnapshot {
  downloadTotal: number;
  uploadTotal: number;
  connections: MihomoConnection[] | null;
}
