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

export interface ICoreStatus {
  running: boolean;
  port: number;
  secret: string;
  binaryPath: string | null;
  version: string | null;
  lastError: string | null;
}

export interface ITunPrivilegeStatus {
  supported: boolean;
  authorized: boolean;
  binaryPath: string | null;
  message: string;
}

export interface IWispSettings {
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

export interface ISubscriptionUserInfo {
  upload: number;
  download: number;
  total: number;
  expire: number | null;
}

export interface IProfileMeta {
  id: string;
  name: string;
  url: string | null;
  homeUrl?: string | null;
  updatedAt: number;
  userinfo: ISubscriptionUserInfo | null;
}

export interface IFetchedSubscription {
  body: string;
  userinfo: ISubscriptionUserInfo | null;
  filename: string | null;
  homeUrl: string | null;
}

export interface IAppPaths {
  appDataDir: string;
  runtimeConfigPath: string;
}

export interface IProxyDelayEntry {
  time: string;
  delay: number;
}

export interface IMihomoProxy {
  name: string;
  type: string;
  now?: string;
  all?: string[];
  history?: IProxyDelayEntry[];
  alive?: boolean;
  udp?: boolean;
}

export interface IMihomoProxiesResponse {
  proxies: Record<string, IMihomoProxy>;
}

export interface ITrafficTick {
  up: number;
  down: number;
}

export interface IMemoryTick {
  inuse: number;
  oslimit: number;
}

export interface IMihomoRule {
  type: string;
  payload: string;
  proxy: string;
  size?: number;
}

export interface IMihomoRulesResponse {
  rules: IMihomoRule[];
}

export interface IMihomoLogEntry {
  id: number;
  time: string;
  type: MihomoLogLevel;
  payload: string;
}

export interface IMihomoProviderSubscriptionInfo {
  Upload?: number;
  Download?: number;
  Total?: number;
  Expire?: number;
  upload?: number;
  download?: number;
  total?: number;
  expire?: number;
}

export interface IMihomoProxyProvider {
  name: string;
  type: string;
  vehicleType: string;
  proxies: IMihomoProxy[];
  updatedAt?: string;
  subscriptionInfo?: IMihomoProviderSubscriptionInfo;
}

export interface IMihomoProxyProvidersResponse {
  providers: Record<string, IMihomoProxyProvider>;
}

export interface IMihomoRuleProvider {
  name: string;
  type: string;
  behavior: string;
  format?: string;
  vehicleType: string;
  ruleCount: number;
  updatedAt?: string;
}

export interface IMihomoRuleProvidersResponse {
  providers: Record<string, IMihomoRuleProvider>;
}

export interface IDnsAnswer {
  name: string;
  type: number;
  TTL: number;
  data: string;
}

export interface IDnsQueryResponse {
  Status: number;
  Answer?: IDnsAnswer[];
  Comment?: string;
}

export interface IClosedConnection extends IMihomoConnection {
  closedAt: number;
}

export interface IBackendEndpoint {
  id: string;
  name: string;
  host: string;
  port: number;
  secret: string;
  useHttps: boolean;
}

export interface IMihomoRuntimeConfig {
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

export interface IRuntimeInfo {
  tunEnable: boolean;
  tunDevice: string;
  tunStack: string;
  tunMtu: number;
  mixedPort: number;
  sniffing: boolean;
}

export interface IActiveNodeSummary {
  mode: ProxyMode;
  groupName: string | null;
  leafGroupName: string | null;
  leafName: string;
  chain: string[];
  protocol: string | null;
  delay: number | undefined;
}

export interface IConnectivityTarget {
  name: string;
  url: string;
}

export interface IConnectivityResult {
  name: string;
  url: string;
  ok: boolean;
  latencyMs: number | null;
  status: number | null;
  error: string | null;
}

export interface IConnectivityReport {
  exitIp: string | null;
  viaProxy: boolean;
  results: IConnectivityResult[];
}

export interface ICoreReleaseInfo {
  latestVersion: string;
  releaseUrl: string;
  publishedAt: string | null;
}

export interface ICoreUpdateInfo {
  currentVersion: string | null;
  latestVersion: string;
  hasUpdate: boolean;
  releaseUrl: string;
  publishedAt: string | null;
  checkedAt: number;
}

export interface ITrafficRankItem {
  label: string;
  download: number;
  upload: number;
  total: number;
  count: number;
  percent: number;
}

export interface IMihomoConnectionMetadata {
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

export interface IMihomoConnection {
  id: string;
  metadata: IMihomoConnectionMetadata;
  upload: number;
  download: number;
  start: string;
  chains: string[];
  rule: string;
  rulePayload: string;
}

export interface IMihomoConnectionsSnapshot {
  downloadTotal: number;
  uploadTotal: number;
  connections: IMihomoConnection[] | null;
}
