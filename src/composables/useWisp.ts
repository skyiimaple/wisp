import { computed, ref } from 'vue';
import { formatBackendUrl, useBackends } from '@/composables/useBackends';
import { usePreferences } from '@/composables/usePreferences';
import { MihomoClient } from '@/core/mihomo-client';
import {
  buildRuntimeYaml,
  compareVersions,
  createProfileId,
  deriveProfileName,
  orderProxyGroups,
  resolvePrimaryEntryGroup,
  resolveProxyChain,
} from '@/core/profile-utils';
import { tauriBridge } from '@/core/tauri-bridge';
import type {
  ActiveNodeSummary,
  AppPaths,
  ConnectivityReport,
  ConnectivityTarget,
  CoreStatus,
  CoreUpdateInfo,
  MihomoProxy,
  MihomoProxyProvider,
  MihomoRule,
  MihomoRuleProvider,
  MihomoRuntimeConfig,
  NavTab,
  ProfileMeta,
  ProxyMode,
  RuntimeInfo,
  TunPrivilegeStatus,
  WispSettings,
} from '@/types';

const DEFAULT_CONNECTIVITY_TARGETS: ConnectivityTarget[] = [
  { name: 'Google', url: 'https://www.google.com/generate_204' },
  { name: 'GitHub', url: 'https://github.com' },
  { name: 'YouTube', url: 'https://www.youtube.com/generate_204' },
  { name: 'Cloudflare', url: 'https://cp.cloudflare.com/generate_204' },
];

const activeTab = ref<NavTab>('overview');
const focusedProxyGroup = ref<string | null>(null);
const commandPaletteOpen = ref(false);
const coreStatus = ref<CoreStatus>({
  running: false,
  port: 0,
  secret: '',
  binaryPath: null,
  version: null,
  lastError: null,
});
const settings = ref<WispSettings>({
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
});
const tunPrivilege = ref<TunPrivilegeStatus>({
  supported: true,
  authorized: false,
  binaryPath: null,
  message: '',
});
const profiles = ref<ProfileMeta[]>([]);
const proxies = ref<Record<string, MihomoProxy>>({});
const proxyProviders = ref<Record<string, MihomoProxyProvider>>({});
const ruleProviders = ref<Record<string, MihomoRuleProvider>>({});
const providersLoading = ref(false);
const rules = ref<MihomoRule[]>([]);
const rulesLoading = ref(false);
const nodeTimeouts = ref<Record<string, boolean>>({});
const appPaths = ref<AppPaths | null>(null);
const loading = ref(false);
const connectivityLoading = ref(false);
const connectivityReport = ref<ConnectivityReport | null>(null);
const coreUpdate = ref<CoreUpdateInfo | null>(null);
const runtimeInfo = ref<RuntimeInfo | null>(null);
const checkingUpdate = ref(false);
const upgradingCore = ref(false);
const upgradingGeo = ref(false);
const toastMessage = ref<{ text: string; tone: 'info' | 'error' } | null>(null);

const { preferences } = usePreferences();
const {
  activeBackend,
  activeBackendId,
  isRemoteMode,
  setActiveBackend,
  removeBackend,
} = useBackends();

let toastTimer: ReturnType<typeof setTimeout> | null = null;
let autoUpdateTimer: ReturnType<typeof setInterval> | null = null;
let initialized = false;
let refreshGeneration = 0;
let tunToggling = false;
let autoUpdateRunning = false;

function showToast(text: string, tone: 'info' | 'error' = 'info') {
  toastMessage.value = { text, tone };
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    toastMessage.value = null;
  }, 3200);
}

function getClient(): MihomoClient | null {
  if (isRemoteMode.value) {
    if (!activeBackend.value || !coreStatus.value.running) return null;
    return MihomoClient.fromBackend(activeBackend.value);
  }
  if (!coreStatus.value.running || !coreStatus.value.port) return null;
  return new MihomoClient(coreStatus.value.port, coreStatus.value.secret);
}

const activeProfile = computed(
  () => profiles.value.find((p) => p.id === settings.value.activeProfileId) ?? null,
);

const proxyGroups = computed(() => orderProxyGroups(proxies.value, rules.value));

const currentActiveNode = computed<ActiveNodeSummary>(() => {
  const mode = settings.value.mode;
  if (mode === 'direct') {
    return {
      mode,
      groupName: null,
      leafName: '直连 (DIRECT)',
      chain: ['DIRECT'],
      protocol: 'Direct',
      delay: undefined,
    };
  }

  const entryGroup = resolvePrimaryEntryGroup(proxyGroups.value, mode, rules.value);

  if (!entryGroup) {
    return {
      mode,
      groupName: null,
      leafName: coreStatus.value.running ? '未选择节点' : '内核未运行',
      chain: [],
      protocol: null,
      delay: undefined,
    };
  }

  const chain = resolveProxyChain(proxies.value, entryGroup.name);
  const leafName = chain[chain.length - 1] ?? entryGroup.now ?? '未选择节点';
  const leafProxy = proxies.value[leafName];
  const hist = leafProxy?.history;
  const rawDelay = hist && hist.length > 0 ? hist[hist.length - 1].delay : undefined;
  const delay = nodeTimeouts.value[leafName] ? -1 : rawDelay;

  return {
    mode,
    groupName: entryGroup.name,
    leafName,
    chain,
    protocol: leafProxy?.type ?? null,
    delay,
  };
});

function parseRuntimeInfo(cfg: MihomoRuntimeConfig): RuntimeInfo {
  return {
    tunEnable: Boolean(cfg.tun?.enable),
    tunDevice: typeof cfg.tun?.device === 'string' ? cfg.tun.device : '',
    tunStack: typeof cfg.tun?.stack === 'string' ? cfg.tun.stack : '',
    tunMtu: typeof cfg.tun?.mtu === 'number' ? cfg.tun.mtu : 0,
    mixedPort: typeof cfg['mixed-port'] === 'number' ? cfg['mixed-port'] : (cfg.port ?? 0),
    sniffing: Boolean(cfg.sniffing),
  };
}

async function refreshRuntimeInfo(expectedGen = refreshGeneration) {
  const client = getClient();
  if (!client) {
    if (expectedGen === refreshGeneration) {
      runtimeInfo.value = null;
    }
    return;
  }
  try {
    const cfg = await client.getConfigs();
    if (expectedGen !== refreshGeneration) return;
    runtimeInfo.value = parseRuntimeInfo(cfg);
  } catch {
    if (expectedGen === refreshGeneration) {
      runtimeInfo.value = null;
    }
  }
}

function navigateToProxyGroup(groupName: string) {
  focusedProxyGroup.value = groupName;
  activeTab.value = 'proxies';
}

async function refreshProxies(expectedGen = refreshGeneration) {
  const client = getClient();
  if (!client) {
    if (expectedGen === refreshGeneration) {
      proxies.value = {};
    }
    return;
  }
  try {
    const res = await client.getProxies();
    if (expectedGen !== refreshGeneration) return;
    proxies.value = res.proxies ?? {};
  } catch {
    if (expectedGen === refreshGeneration) {
      proxies.value = {};
    }
  }
}

async function refreshRules(expectedGen = refreshGeneration) {
  const client = getClient();
  if (!client) {
    if (expectedGen === refreshGeneration) {
      rules.value = [];
    }
    return;
  }
  rulesLoading.value = true;
  try {
    const res = await client.getRules();
    if (expectedGen !== refreshGeneration) return;
    rules.value = res.rules ?? [];
  } catch {
    if (expectedGen === refreshGeneration) {
      rules.value = [];
    }
  } finally {
    rulesLoading.value = false;
  }
}

async function refreshProxyProviders() {
  const client = getClient();
  if (!client) {
    proxyProviders.value = {};
    return;
  }
  providersLoading.value = true;
  try {
    const res = await client.getProxyProviders();
    proxyProviders.value = res.providers ?? {};
  } catch {
    proxyProviders.value = {};
  } finally {
    providersLoading.value = false;
  }
}

async function updateProxyProvider(name: string) {
  const client = getClient();
  if (!client) return;
  try {
    await client.updateProxyProvider(name);
    await Promise.all([refreshProxyProviders(), refreshProxies()]);
    showToast(`已更新代理集合「${name}」`);
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function updateAllProxyProviders() {
  const client = getClient();
  if (!client) return;
  const targets = Object.values(proxyProviders.value).filter((p) => p.vehicleType !== 'Compatible');
  if (targets.length === 0) return;
  providersLoading.value = true;
  try {
    for (const provider of targets) {
      await client.updateProxyProvider(provider.name);
    }
    await Promise.all([refreshProxyProviders(), refreshProxies()]);
    showToast(`已更新 ${targets.length} 个代理集合`);
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  } finally {
    providersLoading.value = false;
  }
}

async function healthcheckProxyProvider(name: string) {
  const client = getClient();
  if (!client) return;
  try {
    await client.healthcheckProxyProvider(
      name,
      preferences.value.delayTestUrl,
      preferences.value.delayTestTimeout,
    );
    await Promise.all([refreshProxyProviders(), refreshProxies()]);
    showToast(`已完成「${name}」测速`);
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function refreshRuleProviders() {
  const client = getClient();
  if (!client) {
    ruleProviders.value = {};
    return;
  }
  providersLoading.value = true;
  try {
    const res = await client.getRuleProviders();
    ruleProviders.value = res.providers ?? {};
  } catch {
    ruleProviders.value = {};
  } finally {
    providersLoading.value = false;
  }
}

async function updateRuleProvider(name: string) {
  const client = getClient();
  if (!client) return;
  try {
    await client.updateRuleProvider(name);
    await Promise.all([refreshRuleProviders(), refreshRules()]);
    showToast(`已更新规则集合「${name}」`);
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function updateAllRuleProviders() {
  const client = getClient();
  if (!client) return;
  const targets = Object.values(ruleProviders.value);
  if (targets.length === 0) return;
  providersLoading.value = true;
  try {
    for (const provider of targets) {
      await client.updateRuleProvider(provider.name);
    }
    await Promise.all([refreshRuleProviders(), refreshRules()]);
    showToast(`已更新 ${targets.length} 个规则集合`);
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  } finally {
    providersLoading.value = false;
  }
}

async function flushDnsCache() {
  const client = getClient();
  if (!client) return;
  try {
    await client.flushDnsCache();
    showToast('已清除 DNS 缓存');
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function flushFakeIpCache() {
  const client = getClient();
  if (!client) return;
  try {
    await client.flushFakeIpCache();
    showToast('已清除 FakeIP 缓存');
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function reloadCoreConfig() {
  if (isRemoteMode.value) {
    await refreshAll();
    showToast('已同步远端配置状态');
    return;
  }
  loading.value = true;
  try {
    await tauriBridge.reloadCore();
    await Promise.all([refreshProxies(), refreshRules()]);
    showToast('已重载核心配置');
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  } finally {
    loading.value = false;
  }
}

async function refreshTunPrivilege() {
  try {
    tunPrivilege.value = await tauriBridge.checkTunPrivilege();
  } catch {
    // Ignore privilege check failure
  }
}

async function refreshRemoteBackend(gen: number) {
  const backend = activeBackend.value;
  if (!backend) {
    if (gen !== refreshGeneration) return;
    coreStatus.value = {
      running: false,
      port: 0,
      secret: '',
      binaryPath: null,
      version: null,
      lastError: '请先添加并选择一个 Mihomo 后端地址',
    };
    proxies.value = {};
    rules.value = [];
    proxyProviders.value = {};
    ruleProviders.value = {};
    return;
  }

  const client = MihomoClient.fromBackend(backend);
  try {
    const [ver, cfg] = await Promise.all([client.getVersion(), client.getConfigs()]);
    if (gen !== refreshGeneration) return;
    coreStatus.value = {
      running: true,
      port: backend.port,
      secret: backend.secret,
      binaryPath: formatBackendUrl(backend),
      version: ver.version,
      lastError: null,
    };
    settings.value = {
      ...settings.value,
      mixedPort: cfg['mixed-port'] ?? cfg.port ?? settings.value.mixedPort,
      allowLan: cfg['allow-lan'] ?? settings.value.allowLan,
      mode: cfg.mode ?? settings.value.mode,
      logLevel: cfg['log-level'] ?? settings.value.logLevel,
      ipv6: cfg.ipv6 ?? settings.value.ipv6,
      tunEnabled: cfg.tun?.enable ?? settings.value.tunEnabled,
      tunStack: cfg.tun?.stack ?? settings.value.tunStack,
      tunAutoRoute: cfg.tun?.['auto-route'] ?? settings.value.tunAutoRoute,
      tunAutoDetectInterface:
        cfg.tun?.['auto-detect-interface'] ?? settings.value.tunAutoDetectInterface,
      tunStrictRoute: cfg.tun?.['strict-route'] ?? settings.value.tunStrictRoute,
      tunMtu: cfg.tun?.mtu ?? settings.value.tunMtu,
    };
    runtimeInfo.value = parseRuntimeInfo(cfg);
    await Promise.all([refreshProxies(gen), refreshRules(gen)]);
  } catch (err) {
    if (gen !== refreshGeneration) return;
    coreStatus.value = {
      running: false,
      port: backend.port,
      secret: '',
      binaryPath: formatBackendUrl(backend),
      version: null,
      lastError: err instanceof Error ? err.message : String(err),
    };
    proxies.value = {};
    runtimeInfo.value = null;
  }
}

async function refreshAll() {
  const gen = ++refreshGeneration;
  if (isRemoteMode.value) {
    await refreshRemoteBackend(gen);
    return;
  }
  const [status, loadedSettings, loadedProfiles, paths, priv] = await Promise.all([
    tauriBridge.getCoreStatus(),
    tauriBridge.getSettings(),
    tauriBridge.listProfiles(),
    tauriBridge.getAppPaths(),
    tauriBridge.checkTunPrivilege(),
  ]);
  if (gen !== refreshGeneration) return;
  coreStatus.value = status;
  settings.value = loadedSettings;
  profiles.value = loadedProfiles;
  appPaths.value = paths;
  tunPrivilege.value = priv;
  await Promise.all([refreshProxies(gen), refreshRules(gen), refreshRuntimeInfo(gen)]);
}

async function switchBackend(id: string) {
  setActiveBackend(id);
  proxies.value = {};
  nodeTimeouts.value = {};
  rules.value = [];
  proxyProviders.value = {};
  ruleProviders.value = {};
  connectivityReport.value = null;
  coreUpdate.value = null;
  runtimeInfo.value = null;
  await refreshAll();
  if (coreStatus.value.running) {
    showToast(isRemoteMode.value && activeBackend.value
      ? `已切换到「${activeBackend.value.name}」`
      : '已切换回本机内核');
  }
}

async function deleteBackend(id: string) {
  const wasActive = activeBackendId.value === id;
  removeBackend(id);
  if (wasActive) {
    proxies.value = {};
    nodeTimeouts.value = {};
    rules.value = [];
    proxyProviders.value = {};
    ruleProviders.value = {};
    connectivityReport.value = null;
    coreUpdate.value = null;
    await refreshAll();
  }
  showToast('已删除远端后端');
}

async function checkAutoUpdateProfiles() {
  if (isRemoteMode.value || autoUpdateRunning) return;
  const mins = settings.value.autoUpdateIntervalMins;
  if (!mins || mins <= 0) return;
  autoUpdateRunning = true;
  try {
    const threshold = mins * 60_000;
    const now = Date.now();
    const stale = profiles.value.filter((p) => p.url && now - p.updatedAt >= threshold);
    for (const profile of stale) {
      try {
        await refreshProfile(profile, true);
      } catch {
        // Silently ignore background auto-update failures
      }
    }
  } finally {
    autoUpdateRunning = false;
  }
}

async function updateAllRemoteProfiles() {
  if (isRemoteMode.value) return;
  const remoteProfiles = profiles.value.filter((p) => Boolean(p.url));
  if (remoteProfiles.length === 0) return;
  loading.value = true;
  let updatedCount = 0;
  try {
    for (const profile of remoteProfiles) {
      try {
        await refreshProfile(profile, true);
        updatedCount += 1;
      } catch {
        // Keep going for remaining profiles
      }
    }
    showToast(`已更新 ${updatedCount} / ${remoteProfiles.length} 份远端订阅`);
  } finally {
    loading.value = false;
  }
}

async function initWisp() {
  if (!initialized) {
    initialized = true;
    await tauriBridge.onStateChanged(() => {
      void refreshAll();
    });
    if (!autoUpdateTimer) {
      autoUpdateTimer = setInterval(() => {
        void checkAutoUpdateProfiles();
      }, 5 * 60_000);
    }
  }
  await refreshAll();
  if (
    !isRemoteMode.value
    && coreStatus.value.running
    && settings.value.activeProfileId
    && settings.value.tunEnabled
    && (
      !runtimeInfo.value?.tunEnable
      || !runtimeInfo.value?.tunDevice
      || runtimeInfo.value.tunStack.toLowerCase() !== settings.value.tunStack.toLowerCase()
      || runtimeInfo.value.sniffing
    )
  ) {
    try {
      await syncActiveProfileRuntime(settings.value);
      coreStatus.value = await tauriBridge.getCoreStatus();
      await refreshRuntimeInfo();
    } catch {
      // Non-fatal startup runtime sync failure is surfaced via coreStatus.lastError
    }
  }
  void checkAutoUpdateProfiles();
  void checkCoreUpdate(false);
}

async function toggleSystemProxy() {
  if (isRemoteMode.value) {
    showToast('远端后端模式下不支持修改本机系统代理', 'error');
    return;
  }
  try {
    const updated = await tauriBridge.setSystemProxy(!settings.value.systemProxy);
    settings.value = updated;
    showToast(updated.systemProxy ? '已开启系统代理' : '已关闭系统代理');
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function grantTunPrivilege(): Promise<TunPrivilegeStatus | null> {
  loading.value = true;
  try {
    const status = await tauriBridge.grantTunPrivilege();
    tunPrivilege.value = status;
    await refreshAll();
    if (status.authorized) {
      showToast('已完成 TUN 权限授权');
    }
    return status;
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
    return null;
  } finally {
    loading.value = false;
  }
}

async function revokeTunPrivilege(): Promise<TunPrivilegeStatus | null> {
  loading.value = true;
  try {
    const status = await tauriBridge.revokeTunPrivilege();
    tunPrivilege.value = status;
    await refreshAll();
    showToast('已撤销 TUN 权限授权');
    return status;
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
    return null;
  } finally {
    loading.value = false;
  }
}

async function syncActiveProfileRuntime(updated: WispSettings) {
  if (!updated.activeProfileId) return;
  const raw = await tauriBridge.readProfileRaw(updated.activeProfileId);
  const compiled = buildRuntimeYaml(raw, updated);
  await tauriBridge.writeRuntimeConfig(compiled);
}

async function toggleTunMode() {
  if (tunToggling) return;
  tunToggling = true;
  try {
    const next = !settings.value.tunEnabled;
    if (isRemoteMode.value) {
      const client = getClient();
      if (!client) {
        showToast('请先连接远端 Mihomo 后端', 'error');
        return;
      }
      try {
        await client.patchConfigs({ tun: { enable: next } });
        settings.value = { ...settings.value, tunEnabled: next };
        showToast(next ? '已开启远端 TUN 模式' : '已关闭远端 TUN 模式');
      } catch (err) {
        showToast(err instanceof Error ? err.message : String(err), 'error');
      }
      return;
    }

    try {
      const updated = await tauriBridge.setTunEnabled(next);
      settings.value = updated;
      await syncActiveProfileRuntime(updated);
      coreStatus.value = await tauriBridge.getCoreStatus();
      await refreshRuntimeInfo();
      showToast(updated.tunEnabled ? '已开启 TUN 虚拟网卡' : '已关闭 TUN 虚拟网卡');
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      if (msg.includes('TUN_PERMISSION_REQUIRED')) {
        showToast('开启 TUN 需要一次管理员授权，请在系统弹窗中确认');
        const priv = await grantTunPrivilege();
        if (priv?.authorized) {
          try {
            const updated = await tauriBridge.setTunEnabled(true);
            settings.value = updated;
            await syncActiveProfileRuntime(updated);
            coreStatus.value = await tauriBridge.getCoreStatus();
            await refreshRuntimeInfo();
            showToast('已授权并开启 TUN 虚拟网卡');
          } catch (retryErr) {
            showToast(
              retryErr instanceof Error ? retryErr.message : String(retryErr),
              'error',
            );
          }
        }
        return;
      }
      showToast(msg, 'error');
    }
  } finally {
    tunToggling = false;
  }
}

async function hotPatchConfig(patch: Record<string, unknown>) {
  if (isRemoteMode.value) {
    const client = getClient();
    if (!client) {
      showToast('请先连接远端 Mihomo 后端', 'error');
      return;
    }
    try {
      await client.patchConfigs(patch);
      const next = { ...settings.value };
      if (typeof patch.ipv6 === 'boolean') next.ipv6 = patch.ipv6;
      if (typeof patch['allow-lan'] === 'boolean') next.allowLan = patch['allow-lan'];
      if (typeof patch['log-level'] === 'string') {
        next.logLevel = patch['log-level'] as WispSettings['logLevel'];
      }
      if (typeof patch.mode === 'string') next.mode = patch.mode as ProxyMode;
      settings.value = next;
      showToast('运行配置已即时生效');
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), 'error');
    }
    return;
  }

  try {
    settings.value = await tauriBridge.patchRuntimeConfig(patch);
    showToast('配置已即时生效');
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function changeMode(mode: ProxyMode) {
  if (settings.value.mode === mode) return;
  if (isRemoteMode.value) {
    const client = getClient();
    if (!client) {
      showToast('请先连接远端 Mihomo 后端', 'error');
      return;
    }
    try {
      await client.patchConfigs({ mode });
      settings.value = { ...settings.value, mode };
      await refreshProxies();
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), 'error');
    }
    return;
  }
  try {
    const updated = await tauriBridge.setMode(mode);
    settings.value = updated;
    await refreshProxies();
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function applyProfileYaml(rawYaml: string, targetSettings = settings.value) {
  const compiled = buildRuntimeYaml(rawYaml, targetSettings);
  await tauriBridge.writeRuntimeConfig(compiled);
  coreStatus.value = await tauriBridge.getCoreStatus();
  nodeTimeouts.value = {};
  await refreshProxies();
}

async function importSubscriptionUrl(url: string, customName?: string) {
  loading.value = true;
  try {
    const fetched = await tauriBridge.fetchSubscription(url);
    const compiled = buildRuntimeYaml(fetched.body, settings.value);

    const meta: ProfileMeta = {
      id: createProfileId(),
      name: customName?.trim() || deriveProfileName(url, fetched.filename),
      url: url.trim(),
      homeUrl: fetched.homeUrl,
      updatedAt: Date.now(),
      userinfo: fetched.userinfo,
    };

    profiles.value = await tauriBridge.saveProfileRaw(meta, fetched.body);
    const nextSettings: WispSettings = {
      ...settings.value,
      activeProfileId: meta.id,
    };
    settings.value = await tauriBridge.updateSettings(nextSettings);
    await tauriBridge.writeRuntimeConfig(compiled);
    coreStatus.value = await tauriBridge.getCoreStatus();
    nodeTimeouts.value = {};
    await refreshProxies();
    showToast(`已导入并启用「${meta.name}」`);
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    showToast(msg, 'error');
    throw err;
  } finally {
    loading.value = false;
  }
}

async function importRawYamlProfile(name: string, rawYaml: string) {
  loading.value = true;
  try {
    const compiled = buildRuntimeYaml(rawYaml, settings.value);
    const meta: ProfileMeta = {
      id: createProfileId(),
      name: name.trim() || '本地配置',
      url: null,
      homeUrl: null,
      updatedAt: Date.now(),
      userinfo: null,
    };
    profiles.value = await tauriBridge.saveProfileRaw(meta, rawYaml);
    const nextSettings: WispSettings = {
      ...settings.value,
      activeProfileId: meta.id,
    };
    settings.value = await tauriBridge.updateSettings(nextSettings);
    await tauriBridge.writeRuntimeConfig(compiled);
    coreStatus.value = await tauriBridge.getCoreStatus();
    nodeTimeouts.value = {};
    await refreshProxies();
    showToast(`已保存并启用「${meta.name}」`);
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    showToast(msg, 'error');
    throw err;
  } finally {
    loading.value = false;
  }
}

async function updateExistingProfileYaml(
  profile: ProfileMeta,
  newName: string,
  rawYaml: string,
  newHomeUrl?: string | null,
) {
  loading.value = true;
  try {
    const compiled = buildRuntimeYaml(rawYaml, settings.value);
    const updatedMeta: ProfileMeta = {
      ...profile,
      name: newName.trim() || profile.name,
      homeUrl: newHomeUrl !== undefined ? newHomeUrl : (profile.homeUrl ?? null),
      updatedAt: Date.now(),
    };
    profiles.value = await tauriBridge.saveProfileRaw(updatedMeta, rawYaml);
    if (settings.value.activeProfileId === profile.id) {
      await tauriBridge.writeRuntimeConfig(compiled);
      coreStatus.value = await tauriBridge.getCoreStatus();
      nodeTimeouts.value = {};
      await refreshProxies();
    }
    showToast(`已保存「${updatedMeta.name}」`);
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    showToast(msg, 'error');
    throw err;
  } finally {
    loading.value = false;
  }
}

async function activateProfile(id: string) {
  loading.value = true;
  try {
    const raw = await tauriBridge.readProfileRaw(id);
    const nextSettings: WispSettings = {
      ...settings.value,
      activeProfileId: id,
    };
    await applyProfileYaml(raw, nextSettings);
    settings.value = await tauriBridge.updateSettings(nextSettings);
    showToast('已切换配置');
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  } finally {
    loading.value = false;
  }
}

async function refreshProfile(profile: ProfileMeta, silent = false) {
  if (!profile.url) return;
  if (!silent) loading.value = true;
  try {
    const fetched = await tauriBridge.fetchSubscription(profile.url);
    const compiled = buildRuntimeYaml(fetched.body, settings.value);
    const updatedMeta: ProfileMeta = {
      ...profile,
      homeUrl: fetched.homeUrl ?? profile.homeUrl ?? null,
      updatedAt: Date.now(),
      userinfo: fetched.userinfo ?? profile.userinfo,
    };
    profiles.value = await tauriBridge.saveProfileRaw(updatedMeta, fetched.body);
    if (settings.value.activeProfileId === profile.id) {
      await tauriBridge.writeRuntimeConfig(compiled);
      coreStatus.value = await tauriBridge.getCoreStatus();
      nodeTimeouts.value = {};
      await refreshProxies();
    }
    if (!silent) {
      showToast(`已更新「${profile.name}」`);
    }
  } catch (err) {
    if (!silent) {
      showToast(err instanceof Error ? err.message : String(err), 'error');
    }
  } finally {
    if (!silent) loading.value = false;
  }
}

async function removeProfile(id: string) {
  try {
    profiles.value = await tauriBridge.deleteProfile(id);
    settings.value = await tauriBridge.getSettings();
    showToast('已删除配置');
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function selectNode(group: string, nodeName: string) {
  const client = getClient();
  if (!client) return;
  try {
    await client.selectProxy(group, nodeName);
    await refreshProxies();
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function testGroupLatency(group: string) {
  const client = getClient();
  if (!client) return;
  try {
    const delays = await client.testGroupDelay(
      group,
      preferences.value.delayTestUrl,
      preferences.value.delayTestTimeout,
    );
    const groupNodes = proxies.value[group]?.all ?? [];
    const nextTimeouts = { ...nodeTimeouts.value };
    for (const nodeName of groupNodes) {
      const val = delays?.[nodeName];
      nextTimeouts[nodeName] = !val || val <= 0;
    }
    nodeTimeouts.value = nextTimeouts;
    await refreshProxies();
    showToast(`已完成「${group}」测速`);
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function testNodeLatency(name: string) {
  const client = getClient();
  if (!client) return;
  try {
    const res = await client.testProxyDelay(
      name,
      preferences.value.delayTestUrl,
      preferences.value.delayTestTimeout,
    );
    nodeTimeouts.value = {
      ...nodeTimeouts.value,
      [name]: !res?.delay || res.delay <= 0,
    };
    await refreshProxies();
  } catch {
    nodeTimeouts.value = {
      ...nodeTimeouts.value,
      [name]: true,
    };
  }
}

async function saveSettings(next: WispSettings, rebuildConfig = false) {
  if (isRemoteMode.value) {
    await hotPatchConfig({
      'mixed-port': next.mixedPort,
      'allow-lan': next.allowLan,
      'log-level': next.logLevel,
      ipv6: next.ipv6,
      tun: {
        enable: next.tunEnabled,
        stack: next.tunStack,
        'auto-route': next.tunAutoRoute,
        'auto-detect-interface': next.tunAutoDetectInterface,
        'strict-route': next.tunStrictRoute,
        mtu: next.tunMtu,
      },
    });
    return;
  }

  loading.value = true;
  try {
    settings.value = await tauriBridge.updateSettings(next);
    if (rebuildConfig && next.activeProfileId) {
      const raw = await tauriBridge.readProfileRaw(next.activeProfileId);
      await applyProfileYaml(raw, settings.value);
    } else if (rebuildConfig) {
      coreStatus.value = await tauriBridge.restartCore();
    }
    await refreshTunPrivilege();
    showToast('设置已保存');
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  } finally {
    loading.value = false;
  }
}

async function startCore() {
  if (isRemoteMode.value) {
    await refreshAll();
    return;
  }
  loading.value = true;
  try {
    coreStatus.value = await tauriBridge.startCore();
    await Promise.all([refreshProxies(), refreshRuntimeInfo()]);
    showToast('内核已启动');
  } catch (err) {
    coreStatus.value = await tauriBridge.getCoreStatus();
    showToast(err instanceof Error ? err.message : String(err), 'error');
  } finally {
    loading.value = false;
  }
}

async function stopCore() {
  if (isRemoteMode.value) return;
  loading.value = true;
  try {
    coreStatus.value = await tauriBridge.stopCore();
    proxies.value = {};
    nodeTimeouts.value = {};
    proxyProviders.value = {};
    ruleProviders.value = {};
    rules.value = [];
    runtimeInfo.value = null;
    showToast('内核已停止');
  } finally {
    loading.value = false;
  }
}

async function restartCore() {
  if (isRemoteMode.value) {
    await refreshAll();
    showToast('已刷新远端后端连接');
    return;
  }
  loading.value = true;
  try {
    coreStatus.value = await tauriBridge.restartCore();
    await Promise.all([refreshProxies(), refreshRuntimeInfo()]);
    showToast('内核已重启');
  } catch (err) {
    coreStatus.value = await tauriBridge.getCoreStatus();
    showToast(err instanceof Error ? err.message : String(err), 'error');
  } finally {
    loading.value = false;
  }
}

async function openUrl(url: string) {
  const trimmed = url.trim();
  if (!trimmed) return;
  try {
    await tauriBridge.openExternalUrl(trimmed);
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function runConnectivityCheck() {
  if (connectivityLoading.value) return;
  connectivityLoading.value = true;
  try {
    if (!isRemoteMode.value) {
      connectivityReport.value = await tauriBridge.checkConnectivity(DEFAULT_CONNECTIVITY_TARGETS);
      return;
    }
    const client = getClient();
    if (!client) {
      showToast('请先连接 Mihomo 后端', 'error');
      return;
    }
    const probeNode = proxyGroups.value[0]?.now || proxyGroups.value[0]?.name || 'DIRECT';
    const results = await Promise.all(
      DEFAULT_CONNECTIVITY_TARGETS.map(async (target) => {
        try {
          const res = await client.testProxyDelay(probeNode, target.url, 4500);
          return {
            name: target.name,
            url: target.url,
            ok: res.delay > 0,
            latencyMs: res.delay > 0 ? res.delay : null,
            status: res.delay > 0 ? 204 : null,
            error: res.delay > 0 ? null : '超时',
          };
        } catch (err) {
          return {
            name: target.name,
            url: target.url,
            ok: false,
            latencyMs: null,
            status: null,
            error: err instanceof Error ? err.message : String(err),
          };
        }
      }),
    );
    connectivityReport.value = {
      exitIp: null,
      viaProxy: true,
      results,
    };
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  } finally {
    connectivityLoading.value = false;
  }
}

const CORE_UPDATE_CHECK_KEY = 'wisp:last-core-check';
const CORE_UPDATE_COOLDOWN_MS = 12 * 60 * 60 * 1000;

async function checkCoreUpdate(manual = false) {
  if (checkingUpdate.value) return;
  if (!manual) {
    if (!preferences.value.autoCheckCoreUpdate) return;
    try {
      const lastStr = typeof localStorage !== 'undefined'
        ? localStorage.getItem(CORE_UPDATE_CHECK_KEY)
        : null;
      if (lastStr && Date.now() - Number(lastStr) < CORE_UPDATE_COOLDOWN_MS) {
        return;
      }
    } catch {
      // Ignore storage errors
    }
  }

  checkingUpdate.value = true;
  try {
    const info = await tauriBridge.checkCoreRelease();
    const latestVersion = info.latestVersion;
    const releaseUrl = info.releaseUrl || 'https://github.com/MetaCubeX/mihomo/releases/latest';
    const publishedAt = info.publishedAt ?? null;

    const currentVersion = coreStatus.value.version;
    const hasUpdate = Boolean(
      currentVersion && latestVersion && compareVersions(currentVersion, latestVersion) < 0,
    );

    coreUpdate.value = {
      currentVersion,
      latestVersion,
      hasUpdate,
      releaseUrl,
      publishedAt,
      checkedAt: Date.now(),
    };

    try {
      if (typeof localStorage !== 'undefined') {
        localStorage.setItem(CORE_UPDATE_CHECK_KEY, String(Date.now()));
      }
    } catch {
      // Ignore storage errors
    }

    if (manual) {
      if (hasUpdate) {
        showToast(`发现 Mihomo 新版本 ${latestVersion}`);
      } else {
        showToast(`当前内核已是最新 (${latestVersion})`);
      }
    }
  } catch (err) {
    if (manual) {
      showToast(err instanceof Error ? err.message : String(err), 'error');
    }
  } finally {
    checkingUpdate.value = false;
  }
}

async function triggerCoreUpgrade() {
  const client = getClient();
  if (!client || upgradingCore.value) return;
  upgradingCore.value = true;
  try {
    await client.upgradeCore();
    await refreshAll();
    showToast('已向 Mihomo 内核发送升级指令');
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  } finally {
    upgradingCore.value = false;
  }
}

async function triggerGeoUpgrade() {
  const client = getClient();
  if (!client || upgradingGeo.value) return;
  upgradingGeo.value = true;
  try {
    await client.upgradeGeo();
    showToast('Geo 数据库更新完成');
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  } finally {
    upgradingGeo.value = false;
  }
}

async function toggleAutoLaunch() {
  try {
    settings.value = await tauriBridge.setAutoLaunch(!settings.value.autoLaunch);
    showToast(settings.value.autoLaunch ? '已开启开机自启' : '已关闭开机自启');
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function toggleSilentStart() {
  try {
    settings.value = await tauriBridge.setSilentStart(!settings.value.silentStart);
    showToast(settings.value.silentStart ? '已开启静默启动到托盘' : '已关闭静默启动');
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function enterLightweightMode() {
  try {
    await tauriBridge.enterLightweightMode();
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function toggleAutoLightweight() {
  if (isRemoteMode.value) {
    showToast('远端后端模式下不支持修改桌面轻量模式设置', 'error');
    return;
  }
  try {
    settings.value = await tauriBridge.setAutoLightweight(!settings.value.autoLightweightMode);
    showToast(
      settings.value.autoLightweightMode
        ? `已开启自动轻量模式（无操作 ${settings.value.autoLightweightDelayMins} 分钟后释放界面）`
        : '已关闭自动进入轻量模式',
    );
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function updateAutoLightweightDelay(delayMins: number) {
  if (isRemoteMode.value) {
    showToast('远端后端模式下不支持修改桌面轻量模式设置', 'error');
    return;
  }
  const mins = Number(delayMins);
  if (!Number.isInteger(mins) || mins < 1 || mins > 1440) {
    showToast('自动进入轻量模式延迟必须在 1 到 1440 分钟之间', 'error');
    return;
  }
  try {
    settings.value = await tauriBridge.setAutoLightweight(settings.value.autoLightweightMode, mins);
    showToast(`已将自动进入轻量模式延迟设为 ${mins} 分钟`);
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

export function useWisp() {
  return {
    activeTab,
    focusedProxyGroup,
    commandPaletteOpen,
    coreStatus,
    coreUpdate,
    runtimeInfo,
    checkingUpdate,
    upgradingCore,
    upgradingGeo,
    settings,
    tunPrivilege,
    profiles,
    activeProfile,
    proxies,
    proxyGroups,
    currentActiveNode,
    proxyProviders,
    ruleProviders,
    providersLoading,
    rules,
    rulesLoading,
    nodeTimeouts,
    appPaths,
    loading,
    connectivityLoading,
    connectivityReport,
    toastMessage,
    isRemoteMode,
    activeBackend,
    getClient,
    initWisp,
    refreshAll,
    switchBackend,
    deleteBackend,
    navigateToProxyGroup,
    refreshProxies,
    refreshProxyProviders,
    updateProxyProvider,
    updateAllProxyProviders,
    healthcheckProxyProvider,
    refreshRules,
    refreshRuleProviders,
    updateRuleProvider,
    updateAllRuleProviders,
    flushDnsCache,
    flushFakeIpCache,
    reloadCoreConfig,
    refreshTunPrivilege,
    grantTunPrivilege,
    revokeTunPrivilege,
    toggleSystemProxy,
    toggleTunMode,
    hotPatchConfig,
    changeMode,
    importSubscriptionUrl,
    importRawYamlProfile,
    updateExistingProfileYaml,
    activateProfile,
    refreshProfile,
    updateAllRemoteProfiles,
    removeProfile,
    selectNode,
    testGroupLatency,
    testNodeLatency,
    saveSettings,
    startCore,
    stopCore,
    restartCore,
    openUrl,
    runConnectivityCheck,
    checkCoreUpdate,
    triggerCoreUpgrade,
    triggerGeoUpgrade,
    toggleAutoLaunch,
    toggleSilentStart,
    enterLightweightMode,
    toggleAutoLightweight,
    updateAutoLightweightDelay,
    showToast,
  };
}
