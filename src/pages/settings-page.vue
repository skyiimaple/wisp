<script setup lang="ts">
import { computed, onUnmounted, reactive, ref, watch } from 'vue';
import {
  ArrowUpCircle,
  Check,
  Copy,
  Database,
  Eraser,
  ExternalLink,
  Feather,
  FileText,
  Gauge,
  Laptop,
  Monitor,
  Moon,
  Network,
  Palette,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  RotateCw,
  Search,
  Server,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Square,
  Sun,
  Trash2,
} from 'lucide-vue-next';
import {
  LOCAL_BACKEND_ID,
  formatBackendUrl,
  testBackendConnection,
  useBackends,
} from '@/store/useBackends';
import { DELAY_TEST_PRESETS, usePreferences } from '@/store/usePreferences';
import { THEME_COLORS, THEME_MODES, useTheme } from '@/store/useTheme';
import { useWisp } from '@/store/useWisp';
import { buildShellProxyCommand } from '@/utils/profile-utils';
import { tauriBridge } from '@/api/tauri-bridge';
import type { IBackendEndpoint, LogLevel, TunStack } from '@/types';

const {
  coreStatus,
  coreUpdate,
  runtimeInfo,
  isCheckingUpdate,
  isUpgradingCore,
  isUpgradingGeo,
  settings,
  tunPrivilege,
  appPaths,
  isLoading,
  isRemoteMode,
  switchBackend,
  deleteBackend,
  saveSettings,
  startCore,
  stopCore,
  restartCore,
  grantTunPrivilege,
  revokeTunPrivilege,
  toggleTunMode,
  hotPatchConfig,
  flushDnsCache,
  flushFakeIpCache,
  reloadCoreConfig,
  checkCoreUpdate,
  triggerCoreUpgrade,
  triggerGeoUpgrade,
  toggleAutoLaunch,
  toggleSilentStart,
  enterLightweightMode,
  toggleAutoLightweight,
  updateAutoLightweightDelay,
  openUrl,
  showToast,
} = useWisp();

const { backends, activeBackendId, upsertBackend } = useBackends();

const { themeColor, themeMode, resolvedMode, setThemeColor, setThemeMode } = useTheme();

const { preferences, updatePreferences, resetPreferences } = usePreferences();

const form = reactive({
  mixedPort: settings.value.mixedPort,
  allowLan: settings.value.allowLan,
  ipv6: settings.value.ipv6,
  logLevel: settings.value.logLevel as LogLevel,
  corePath: settings.value.corePath ?? '',
  tunStack: settings.value.tunStack as TunStack,
  tunAutoRoute: settings.value.tunAutoRoute,
  tunAutoDetectInterface: settings.value.tunAutoDetectInterface,
  tunStrictRoute: settings.value.tunStrictRoute,
  tunMtu: settings.value.tunMtu,
  autoLightweightDelayMins: settings.value.autoLightweightDelayMins,
});

const AUTO_LIGHTWEIGHT_PRESETS = [5, 10, 15, 30, 60] as const;

const prefForm = reactive({
  delayTestUrl: preferences.value.delayTestUrl,
  delayTestTimeout: preferences.value.delayTestTimeout,
});

const newBackend = reactive({
  name: '',
  host: '127.0.0.1',
  port: 9090,
  secret: '',
  useHttps: false,
});

const testingBackendId = ref<string | null>(null);
const shouldConfirmReset = ref(false);
let resetTimer: ReturnType<typeof setTimeout> | null = null;

const shouldShowLogs = ref(false);
const logContent = ref('');
const isLoadingLogs = ref(false);

const shellCommand = computed(() => buildShellProxyCommand(settings.value.mixedPort));

onUnmounted(() => {
  if (resetTimer) clearTimeout(resetTimer);
});

watch(
  settings,
  (s) => {
    form.mixedPort = s.mixedPort;
    form.allowLan = s.allowLan;
    form.ipv6 = s.ipv6;
    form.logLevel = s.logLevel;
    form.corePath = s.corePath ?? '';
    form.tunStack = s.tunStack;
    form.tunAutoRoute = s.tunAutoRoute;
    form.tunAutoDetectInterface = s.tunAutoDetectInterface;
    form.tunStrictRoute = s.tunStrictRoute;
    form.tunMtu = s.tunMtu;
    form.autoLightweightDelayMins = s.autoLightweightDelayMins;
  },
  { immediate: true },
);

watch(
  preferences,
  (p) => {
    prefForm.delayTestUrl = p.delayTestUrl;
    prefForm.delayTestTimeout = p.delayTestTimeout;
  },
  { immediate: true },
);

async function handleDetectCore() {
  const detected = await tauriBridge.detectCorePath();
  if (detected) {
    form.corePath = detected;
    showToast('已探测到本机 Mihomo 内核');
  } else {
    showToast('未在常见路径或 PATH 中找到 Mihomo 内核', 'error');
  }
}

async function handleSave() {
  const port = Number(form.mixedPort);
  if (!Number.isInteger(port) || port < 1024 || port > 65535) {
    showToast('混合端口范围必须在 1024 到 65535 之间', 'error');
    return;
  }
  const mtu = Number(form.tunMtu);
  if (!Number.isInteger(mtu) || mtu < 1280 || mtu > 65535) {
    showToast('TUN MTU 范围必须在 1280 到 65535 之间', 'error');
    return;
  }
  const lightweightDelay = Number(form.autoLightweightDelayMins);
  if (!Number.isInteger(lightweightDelay) || lightweightDelay < 1 || lightweightDelay > 1440) {
    showToast('自动进入轻量模式延迟必须在 1 到 1440 分钟之间', 'error');
    return;
  }

  updatePreferences({
    delayTestUrl: prefForm.delayTestUrl,
    delayTestTimeout: Number(prefForm.delayTestTimeout),
  });
  await saveSettings(
    {
      ...settings.value,
      mixedPort: port,
      allowLan: form.allowLan,
      ipv6: form.ipv6,
      logLevel: form.logLevel,
      corePath: form.corePath.trim() || null,
      tunStack: form.tunStack,
      tunAutoRoute: form.tunAutoRoute,
      tunAutoDetectInterface: form.tunAutoDetectInterface,
      tunStrictRoute: form.tunStrictRoute,
      tunMtu: mtu,
      autoLightweightDelayMins: lightweightDelay,
    },
    true,
  );
}

function handleSavePreferencesOnly() {
  const updated = updatePreferences({
    delayTestUrl: prefForm.delayTestUrl,
    delayTestTimeout: Number(prefForm.delayTestTimeout),
  });
  prefForm.delayTestUrl = updated.delayTestUrl;
  prefForm.delayTestTimeout = updated.delayTestTimeout;
  showToast('测速偏好已保存');
}

function handleResetAppearanceAndPrefs() {
  if (!shouldConfirmReset.value) {
    shouldConfirmReset.value = true;
    if (resetTimer) clearTimeout(resetTimer);
    resetTimer = setTimeout(() => {
      shouldConfirmReset.value = false;
    }, 3000);
    return;
  }
  shouldConfirmReset.value = false;
  if (resetTimer) clearTimeout(resetTimer);
  setThemeColor('blue');
  setThemeMode('light');
  resetPreferences();
  showToast('已恢复默认主题与测速偏好');
}

async function handleAddBackend() {
  const created = upsertBackend({
    name: newBackend.name,
    host: newBackend.host,
    port: Number(newBackend.port),
    secret: newBackend.secret,
    useHttps: newBackend.useHttps,
  });
  if (!created) {
    showToast('请输入合法的主机地址和端口 (1-65535)', 'error');
    return;
  }
  newBackend.name = '';
  newBackend.secret = '';
  await switchBackend(created.id);
}

async function handleTestBackend(backend: IBackendEndpoint) {
  testingBackendId.value = backend.id;
  try {
    const res = await testBackendConnection(backend);
    showToast(`「${backend.name}」连通正常 (${res.version})`);
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  } finally {
    testingBackendId.value = null;
  }
}

async function handleCopyShellProxy() {
  try {
    await navigator.clipboard.writeText(shellCommand.value);
    showToast('已复制终端代理命令');
  } catch {
    showToast('复制失败，请手动复制', 'error');
  }
}

async function loadCoreLog() {
  isLoadingLogs.value = true;
  try {
    logContent.value = await tauriBridge.readCoreLog(80);
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  } finally {
    isLoadingLogs.value = false;
  }
}

async function toggleLogs() {
  shouldShowLogs.value = !shouldShowLogs.value;
  if (shouldShowLogs.value) {
    await loadCoreLog();
  }
}
</script>

<template>
  <div class="h-full min-w-0 flex flex-col">
    <!-- Translucent Sticky Header -->
    <header
      class="h-[54px] shrink-0 px-3.5 md:px-5 border-b border-border bg-surface/85 backdrop-blur-md flex items-center justify-between gap-3"
    >
      <h1 class="text-[15px] font-semibold text-ink tracking-tight whitespace-nowrap">设置</h1>

      <button
        type="button"
        :disabled="isLoading || (isRemoteMode && !coreStatus.running)"
        class="h-8 px-3.5 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover disabled:opacity-50 cursor-pointer whitespace-nowrap shrink-0"
        @click="handleSave"
      >
        {{ isLoading ? '保存中...' : isRemoteMode ? '应用配置' : '保存更改' }}
      </button>
    </header>

    <div class="flex-1 min-h-0 overflow-y-auto p-3.5 md:p-5">
      <div class="max-w-4xl mx-auto space-y-4">
        <!-- Appearance & Theme Card -->
        <section class="bg-surface border border-border rounded-2xl p-4 space-y-4">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <Palette class="w-4 h-4 text-accent" />
              <h2 class="text-[14px] font-semibold text-ink">外观与主题</h2>
            </div>
            <span class="text-[11px] text-muted">实时生效并自动保存</span>
          </div>

          <div class="space-y-2">
            <div class="text-[12px] font-medium text-ink">主题颜色</div>
            <div class="grid grid-cols-2 sm:grid-cols-3 gap-2.5">
              <button
                v-for="color in THEME_COLORS"
                :key="color.id"
                type="button"
                class="flex items-center justify-between gap-2.5 px-3 py-2.5 rounded-xl border text-left transition-all cursor-pointer"
                :class="
                  themeColor === color.id
                    ? 'bg-accent-soft border-accent shadow-[0_0_0_1px_var(--wisp-accent)]'
                    : 'bg-canvas border-border hover:border-border-strong'
                "
                @click="setThemeColor(color.id)"
              >
                <div class="flex items-center gap-2.5 min-w-0">
                  <span
                    class="w-5 h-5 rounded-full shrink-0 shadow-xs"
                    :style="{
                      backgroundColor: resolvedMode === 'dark' ? color.darkSwatch : color.swatch,
                    }"
                  />
                  <div class="min-w-0">
                    <div class="text-[12px] font-medium text-ink truncate">
                      {{ color.label }}{{ color.id === 'blue' ? ' · 默认' : '' }}
                    </div>
                    <div
                      class="w-10 h-1 rounded-full mt-1 opacity-75"
                      :style="{
                        backgroundColor: resolvedMode === 'dark' ? color.darkSwatch : color.swatch,
                      }"
                    />
                  </div>
                </div>
                <Check v-if="themeColor === color.id" class="w-4 h-4 text-accent shrink-0" />
              </button>
            </div>
          </div>

          <div class="space-y-2 pt-2.5 border-t border-border/70">
            <div class="text-[12px] font-medium text-ink">外观模式</div>
            <div class="bg-subtle p-1 rounded-xl grid grid-cols-3 gap-1 max-w-sm">
              <button
                v-for="mode in THEME_MODES"
                :key="mode.id"
                type="button"
                class="h-8 inline-flex items-center justify-center gap-1.5 rounded-lg text-[12px] transition-all cursor-pointer whitespace-nowrap"
                :class="
                  themeMode === mode.id
                    ? 'bg-surface text-accent font-medium shadow-xs'
                    : 'text-muted hover:text-ink'
                "
                @click="setThemeMode(mode.id)"
              >
                <Sun v-if="mode.id === 'light'" class="w-3.5 h-3.5" />
                <Moon v-else-if="mode.id === 'dark'" class="w-3.5 h-3.5" />
                <Monitor v-else class="w-3.5 h-3.5" />
                <span>{{ mode.label }}</span>
              </button>
            </div>
          </div>
        </section>

        <!-- Multi-Backend Connection Manager -->
        <section class="bg-surface border border-border rounded-2xl p-4 space-y-3.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <Server class="w-4 h-4 text-accent" />
              <h2 class="text-[14px] font-semibold text-ink">多后端管理</h2>
            </div>
            <span class="text-[11px] text-muted">支持直连电脑或软路由 Mihomo</span>
          </div>

          <div class="space-y-2">
            <!-- Local Tauri Backend -->
            <div
              class="flex items-center justify-between gap-3 px-3 py-2.5 rounded-xl border transition-colors"
              :class="
                activeBackendId === LOCAL_BACKEND_ID
                  ? 'bg-accent-soft/50 border-accent/60'
                  : 'bg-canvas border-border'
              "
            >
              <div class="min-w-0">
                <div class="flex items-center gap-2">
                  <span class="text-[13px] font-medium text-ink">本机内置内核 (Tauri)</span>
                  <span
                    v-if="activeBackendId === LOCAL_BACKEND_ID"
                    class="px-2 py-0.5 rounded-full bg-accent text-on-accent text-[10px] font-medium"
                  >
                    当前使用
                  </span>
                </div>
                <div class="text-[11px] text-muted">直接管理本机订阅与系统代理</div>
              </div>
              <button
                v-if="activeBackendId !== LOCAL_BACKEND_ID"
                type="button"
                class="h-7 px-3 rounded-lg bg-accent text-on-accent text-[11px] font-medium cursor-pointer shrink-0"
                @click="switchBackend(LOCAL_BACKEND_ID)"
              >
                切换
              </button>
            </div>

            <!-- Remote Backends -->
            <div
              v-for="backend in backends"
              :key="backend.id"
              class="flex flex-col sm:flex-row sm:items-center justify-between gap-2.5 px-3 py-2.5 rounded-xl border transition-colors"
              :class="
                activeBackendId === backend.id
                  ? 'bg-accent-soft/50 border-accent/60'
                  : 'bg-canvas border-border'
              "
            >
              <div class="min-w-0">
                <div class="flex items-center gap-2">
                  <span class="text-[13px] font-medium text-ink truncate">{{ backend.name }}</span>
                  <span
                    v-if="activeBackendId === backend.id"
                    class="px-2 py-0.5 rounded-full bg-accent text-on-accent text-[10px] font-medium shrink-0"
                  >
                    当前使用
                  </span>
                </div>
                <div class="text-[11px] font-mono text-muted truncate">
                  {{ formatBackendUrl(backend) }}
                </div>
              </div>
              <div class="flex items-center gap-1.5 shrink-0">
                <button
                  v-if="activeBackendId !== backend.id"
                  type="button"
                  class="h-7 px-2.5 rounded-lg bg-accent text-on-accent text-[11px] font-medium cursor-pointer"
                  @click="switchBackend(backend.id)"
                >
                  切换
                </button>
                <button
                  type="button"
                  :disabled="testingBackendId === backend.id"
                  class="h-7 px-2.5 rounded-lg border border-border bg-surface text-[11px] font-medium text-ink hover:bg-subtle disabled:opacity-50 cursor-pointer"
                  @click="handleTestBackend(backend)"
                >
                  {{ testingBackendId === backend.id ? '检测中...' : '测通' }}
                </button>
                <button
                  type="button"
                  class="w-7 h-7 rounded-lg border border-border bg-surface inline-flex items-center justify-center text-muted hover:text-danger cursor-pointer"
                  title="删除后端"
                  @click="deleteBackend(backend.id)"
                >
                  <Trash2 class="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          </div>

          <!-- Add Remote Backend Form -->
          <form
            class="pt-2.5 border-t border-border/70 grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-[minmax(0,1.1fr)_minmax(0,1.2fr)_84px_minmax(0,1fr)_auto] gap-2 items-center"
            @submit.prevent="handleAddBackend"
          >
            <input
              v-model="newBackend.name"
              type="text"
              placeholder="名称（如 软路由）"
              class="w-full min-w-0 h-8 px-2.5 text-[12px] bg-canvas border border-border rounded-xl text-ink focus:outline-none focus:border-accent"
            />
            <input
              v-model="newBackend.host"
              type="text"
              placeholder="主机 IP / 域名"
              class="w-full min-w-0 h-8 px-2.5 text-[12px] font-mono bg-canvas border border-border rounded-xl text-ink focus:outline-none focus:border-accent"
            />
            <input
              v-model.number="newBackend.port"
              type="number"
              placeholder="9090"
              class="w-full min-w-0 h-8 px-2.5 text-[12px] font-mono bg-canvas border border-border rounded-xl text-ink focus:outline-none focus:border-accent"
            />
            <input
              v-model="newBackend.secret"
              type="password"
              placeholder="Secret（可选）"
              class="w-full min-w-0 h-8 px-2.5 text-[12px] font-mono bg-canvas border border-border rounded-xl text-ink focus:outline-none focus:border-accent"
            />
            <div
              class="flex items-center justify-end lg:justify-start gap-2 sm:col-span-2 lg:col-span-1 shrink-0"
            >
              <label
                class="inline-flex items-center gap-1 text-[11px] text-muted cursor-pointer shrink-0"
              >
                <input v-model="newBackend.useHttps" type="checkbox" class="accent-accent" />
                <span>HTTPS</span>
              </label>
              <button
                type="submit"
                class="h-8 inline-flex items-center gap-1 px-3 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover cursor-pointer whitespace-nowrap shrink-0"
              >
                <Plus class="w-3.5 h-3.5" />
                <span>添加</span>
              </button>
            </div>
          </form>
        </section>

        <!-- TUN Mode Card -->
        <section class="bg-surface border border-border rounded-2xl p-4 space-y-4">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <Network class="w-4 h-4 text-accent" />
              <h2 class="text-[14px] font-semibold text-ink">TUN 虚拟网卡模式</h2>
              <span
                v-if="!isRemoteMode"
                class="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] font-medium"
                :class="
                  tunPrivilege.authorized ? 'bg-fast/15 text-fast' : 'bg-warning/15 text-warning'
                "
              >
                <ShieldCheck v-if="tunPrivilege.authorized" class="w-3 h-3" />
                <ShieldAlert v-else class="w-3 h-3" />
                {{ tunPrivilege.authorized ? '已授权' : '未授权' }}
              </span>
              <span
                v-if="coreStatus.running && runtimeInfo?.tunEnable && runtimeInfo?.tunDevice"
                class="inline-flex items-center px-2 py-0.5 rounded-full bg-fast/15 text-fast text-[11px] font-mono tabular-nums"
              >
                虚拟网卡 {{ runtimeInfo.tunDevice }} · MTU
                {{ runtimeInfo.tunMtu || settings.tunMtu }}
              </span>
            </div>

            <button
              type="button"
              role="switch"
              :aria-checked="settings.tunEnabled"
              class="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors cursor-pointer"
              :class="settings.tunEnabled ? 'bg-accent' : 'bg-border-strong'"
              @click="toggleTunMode"
            >
              <span
                class="inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-xs transition-transform"
                :class="settings.tunEnabled ? 'translate-x-4.5' : 'translate-x-1'"
              />
            </button>
          </div>

          <p class="text-[12px] text-muted leading-relaxed">
            接管全局流量，macOS 下开启 TUN 会自动接管主网卡系统 DNS 以防 IPv6/UDP
            泄漏，关闭或退出时自动恢复原 DNS。
          </p>

          <!-- Scheme A Privilege Bar (local Tauri mode) -->
          <div
            v-if="!isRemoteMode"
            class="p-3 rounded-xl bg-canvas border border-border/80 flex flex-col sm:flex-row sm:items-center justify-between gap-2.5"
          >
            <p class="text-[12px] text-muted leading-relaxed">
              {{
                tunPrivilege.message ||
                '方案 A：通过一次系统管理员弹窗为内置 Mihomo 副本授权创建虚拟网卡。'
              }}
            </p>
            <div class="flex items-center gap-2 shrink-0">
              <button
                v-if="!tunPrivilege.authorized"
                type="button"
                :disabled="isLoading"
                class="h-8 px-3 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover disabled:opacity-50 cursor-pointer whitespace-nowrap"
                @click="grantTunPrivilege"
              >
                一键授权 TUN
              </button>
              <button
                v-else
                type="button"
                :disabled="isLoading"
                class="h-8 px-3 rounded-xl border border-border bg-surface text-[12px] font-medium text-muted hover:text-danger disabled:opacity-50 cursor-pointer whitespace-nowrap"
                @click="revokeTunPrivilege"
              >
                撤销授权
              </button>
            </div>
          </div>

          <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div class="min-w-0">
              <label class="block text-[12px] font-medium text-ink mb-1">协议栈（Stack）</label>
              <select
                v-model="form.tunStack"
                class="w-full h-9 px-3 text-[13px] bg-canvas border border-border rounded-xl text-ink focus:outline-none focus:border-accent"
              >
                <option value="gvisor">gvisor（推荐：macOS 纯用户态协议栈更稳定）</option>
                <option value="mixed">mixed（TCP 系统 + UDP gVisor）</option>
                <option value="system">system（原生内核栈）</option>
              </select>
            </div>
            <div class="min-w-0">
              <label class="block text-[12px] font-medium text-ink mb-1"
                >MTU（macOS 推荐 1500）</label
              >
              <input
                v-model.number="form.tunMtu"
                type="number"
                min="1280"
                max="65535"
                class="w-full h-9 px-3 text-[13px] font-mono tabular-nums bg-canvas border border-border rounded-xl text-ink focus:outline-none focus:border-accent"
              />
            </div>
          </div>

          <div class="grid grid-cols-1 sm:grid-cols-3 gap-2.5 pt-1">
            <label
              class="min-w-0 flex items-center justify-between gap-2 px-3 py-2 rounded-xl bg-canvas border border-border/80 cursor-pointer"
            >
              <span class="text-[12px] text-ink">自动路由 (auto-route)</span>
              <input v-model="form.tunAutoRoute" type="checkbox" class="accent-accent shrink-0" />
            </label>
            <label
              class="min-w-0 flex items-center justify-between gap-2 px-3 py-2 rounded-xl bg-canvas border border-border/80 cursor-pointer"
            >
              <span class="text-[12px] text-ink">自动识别出口网卡</span>
              <input
                v-model="form.tunAutoDetectInterface"
                type="checkbox"
                class="accent-accent shrink-0"
              />
            </label>
            <label
              class="min-w-0 flex items-center justify-between gap-2 px-3 py-2 rounded-xl bg-canvas border border-border/80 cursor-pointer"
            >
              <span class="text-[12px] text-ink">严格路由 (strict)</span>
              <input v-model="form.tunStrictRoute" type="checkbox" class="accent-accent shrink-0" />
            </label>
          </div>
        </section>

        <!-- Latency Test & Dashboard Preferences Card -->
        <section class="bg-surface border border-border rounded-2xl p-4 space-y-4">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <Gauge class="w-4 h-4 text-accent" />
              <h2 class="text-[14px] font-semibold text-ink">测速与面板偏好</h2>
            </div>
            <button
              type="button"
              class="h-7 px-2.5 rounded-lg border border-border text-[11px] font-medium text-ink hover:bg-subtle cursor-pointer whitespace-nowrap"
              @click="handleSavePreferencesOnly"
            >
              应用测速设置
            </button>
          </div>

          <div class="grid grid-cols-1 sm:grid-cols-[minmax(0,1fr)_140px] gap-3">
            <div class="min-w-0">
              <label class="block text-[12px] font-medium text-ink mb-1">延迟测试 URL</label>
              <input
                v-model="prefForm.delayTestUrl"
                type="url"
                placeholder="https://www.gstatic.com/generate_204"
                class="w-full h-9 px-3 text-[12px] font-mono bg-canvas border border-border rounded-xl text-ink focus:outline-none focus:border-accent"
              />
            </div>
            <div class="min-w-0">
              <label class="block text-[12px] font-medium text-ink mb-1">超时时间 (ms)</label>
              <input
                v-model.number="prefForm.delayTestTimeout"
                type="number"
                min="1000"
                max="15000"
                step="500"
                class="w-full h-9 px-3 text-[13px] font-mono tabular-nums bg-canvas border border-border rounded-xl text-ink focus:outline-none focus:border-accent"
              />
            </div>
          </div>

          <div class="flex flex-wrap items-center justify-between gap-2 pt-1">
            <div class="flex flex-wrap items-center gap-1.5">
              <span class="text-[11px] text-muted">预设：</span>
              <button
                v-for="preset in DELAY_TEST_PRESETS"
                :key="preset.url"
                type="button"
                class="px-2 py-0.5 rounded-md border text-[11px] cursor-pointer transition-colors"
                :class="
                  prefForm.delayTestUrl === preset.url
                    ? 'border-accent/50 bg-accent-soft text-accent'
                    : 'border-border bg-canvas text-muted hover:text-ink'
                "
                @click="prefForm.delayTestUrl = preset.url"
              >
                {{ preset.label }}
              </button>
            </div>

            <button
              type="button"
              class="h-7 inline-flex items-center gap-1 px-2.5 rounded-lg border text-[11px] font-medium cursor-pointer transition-colors whitespace-nowrap"
              :class="
                shouldConfirmReset
                  ? 'border-danger bg-danger text-white'
                  : 'border-border bg-canvas text-muted hover:text-danger'
              "
              @click="handleResetAppearanceAndPrefs"
            >
              <RotateCcw class="w-3 h-3" />
              <span>{{ shouldConfirmReset ? '再次点击确认重置' : '重置界面偏好' }}</span>
            </button>
          </div>

          <div class="flex items-center justify-between gap-3 pt-2.5 border-t border-border/70">
            <div>
              <div class="text-[12px] font-medium text-ink">启动时自动检查 Mihomo 内核更新</div>
              <div class="text-[11px] text-muted">每 12 小时至多后台检查一次 GitHub 最新版本。</div>
            </div>
            <button
              type="button"
              role="switch"
              :aria-checked="preferences.autoCheckCoreUpdate"
              class="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors cursor-pointer"
              :class="preferences.autoCheckCoreUpdate ? 'bg-accent' : 'bg-border-strong'"
              @click="updatePreferences({ autoCheckCoreUpdate: !preferences.autoCheckCoreUpdate })"
            >
              <span
                class="inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-xs transition-transform"
                :class="preferences.autoCheckCoreUpdate ? 'translate-x-4.5' : 'translate-x-1'"
              />
            </button>
          </div>
        </section>

        <!-- Startup & Desktop Integration Card (local Tauri mode) -->
        <section
          v-if="!isRemoteMode"
          class="bg-surface border border-border rounded-2xl p-4 space-y-3.5"
        >
          <div class="flex items-center gap-2">
            <Laptop class="w-4 h-4 text-accent" />
            <h2 class="text-[14px] font-semibold text-ink">启动与桌面集成</h2>
          </div>

          <div class="flex items-center justify-between gap-3">
            <div>
              <div class="text-[13px] font-medium text-ink">开机自动启动</div>
              <div class="text-[12px] text-muted">
                登录系统时自动在后台启动 Wisp（macOS LaunchAgent / Windows Run / Linux Desktop）。
              </div>
            </div>
            <button
              type="button"
              role="switch"
              :aria-checked="settings.autoLaunch"
              class="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors cursor-pointer"
              :class="settings.autoLaunch ? 'bg-accent' : 'bg-border-strong'"
              @click="toggleAutoLaunch"
            >
              <span
                class="inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-xs transition-transform"
                :class="settings.autoLaunch ? 'translate-x-4.5' : 'translate-x-1'"
              />
            </button>
          </div>

          <div class="flex items-center justify-between gap-3 pt-2.5 border-t border-border/70">
            <div>
              <div class="text-[13px] font-medium text-ink">静默启动到托盘</div>
              <div class="text-[12px] text-muted">
                启动时不弹出主窗口，直接以轻量模式驻留状态栏，Mihomo 核心在后台运行。
              </div>
            </div>
            <button
              type="button"
              role="switch"
              :aria-checked="settings.silentStart"
              class="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors cursor-pointer"
              :class="settings.silentStart ? 'bg-accent' : 'bg-border-strong'"
              @click="toggleSilentStart"
            >
              <span
                class="inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-xs transition-transform"
                :class="settings.silentStart ? 'translate-x-4.5' : 'translate-x-1'"
              />
            </button>
          </div>

          <div
            class="flex flex-col sm:flex-row sm:items-center justify-between gap-3 pt-2.5 border-t border-border/70"
          >
            <div>
              <div class="text-[13px] font-medium text-ink">轻量模式</div>
              <div class="text-[12px] text-muted">
                立即关闭主界面与 WebView 渲染进程释放内存，仅保留状态栏图标。
              </div>
            </div>
            <button
              type="button"
              class="h-8 inline-flex items-center gap-1.5 px-3 rounded-xl border border-border bg-canvas text-[12px] font-medium text-ink hover:border-accent/50 hover:text-accent cursor-pointer whitespace-nowrap self-start sm:self-center shrink-0"
              @click="enterLightweightMode"
            >
              <Feather class="w-3.5 h-3.5 text-accent" />
              <span>进入轻量模式</span>
            </button>
          </div>

          <div class="space-y-2.5 pt-2.5 border-t border-border/70">
            <div class="flex items-center justify-between gap-3">
              <div>
                <div class="text-[13px] font-medium text-ink">空闲自动进入轻量模式</div>
                <div class="text-[12px] text-muted">
                  主窗口失去焦点超过指定时间后自动释放界面，再次从状态栏打开即可恢复。
                </div>
              </div>
              <button
                type="button"
                role="switch"
                :aria-checked="settings.autoLightweightMode"
                class="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors cursor-pointer"
                :class="settings.autoLightweightMode ? 'bg-accent' : 'bg-border-strong'"
                @click="toggleAutoLightweight"
              >
                <span
                  class="inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-xs transition-transform"
                  :class="settings.autoLightweightMode ? 'translate-x-4.5' : 'translate-x-1'"
                />
              </button>
            </div>

            <div class="flex flex-wrap items-center justify-between gap-2 pl-0.5">
              <div class="flex flex-wrap items-center gap-1.5">
                <span class="text-[11px] text-muted">延迟：</span>
                <button
                  v-for="mins in AUTO_LIGHTWEIGHT_PRESETS"
                  :key="mins"
                  type="button"
                  class="px-2 py-0.5 rounded-md border text-[11px] cursor-pointer transition-colors"
                  :class="
                    form.autoLightweightDelayMins === mins
                      ? 'border-accent/50 bg-accent-soft text-accent'
                      : 'border-border bg-canvas text-muted hover:text-ink'
                  "
                  @click="
                    form.autoLightweightDelayMins = mins;
                    updateAutoLightweightDelay(mins);
                  "
                >
                  {{ mins }} 分钟
                </button>
              </div>

              <div class="flex items-center gap-1.5">
                <input
                  v-model.number="form.autoLightweightDelayMins"
                  type="number"
                  min="1"
                  max="1440"
                  aria-label="自动进入轻量模式延迟（分钟）"
                  class="w-20 h-7 px-2 text-[12px] font-mono tabular-nums bg-canvas border border-border rounded-lg text-ink focus:outline-none focus:border-accent"
                />
                <span class="text-[11px] text-muted">分钟</span>
                <button
                  type="button"
                  class="h-7 px-2.5 rounded-lg border border-border bg-canvas text-[11px] font-medium text-ink hover:border-accent/50 hover:text-accent cursor-pointer whitespace-nowrap"
                  @click="updateAutoLightweightDelay(form.autoLightweightDelayMins)"
                >
                  应用
                </button>
              </div>
            </div>
          </div>
        </section>

        <!-- Core Runtime Card (local Tauri mode) -->
        <section
          v-if="!isRemoteMode"
          class="bg-surface border border-border rounded-2xl p-4 space-y-3"
        >
          <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
            <div class="min-w-0">
              <div class="flex flex-wrap items-center gap-2">
                <h2 class="text-[14px] font-semibold text-ink">Mihomo 内核</h2>
                <span
                  v-if="coreUpdate"
                  class="px-2 py-0.5 rounded-full text-[10px] font-medium"
                  :class="
                    coreUpdate.hasUpdate ? 'bg-accent-soft text-accent' : 'bg-fast/15 text-fast'
                  "
                >
                  {{
                    coreUpdate.hasUpdate
                      ? `有新版本 ${coreUpdate.latestVersion}`
                      : `已是最新 (${coreUpdate.latestVersion})`
                  }}
                </span>
              </div>
              <p class="text-[12px] text-muted mt-0.5 break-words">
                <template v-if="coreStatus.running">
                  运行中 {{ coreStatus.version || '' }} · 控制端口 127.0.0.1:{{ coreStatus.port }}
                </template>
                <template v-else>
                  {{ coreStatus.lastError || '内核已停止' }}
                </template>
              </p>
            </div>
            <div class="flex items-center gap-1.5 shrink-0">
              <button
                v-if="!coreStatus.running"
                type="button"
                :disabled="isLoading"
                class="h-8 inline-flex items-center gap-1.5 px-3 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover disabled:opacity-50 cursor-pointer whitespace-nowrap"
                @click="startCore"
              >
                <Play class="w-3.5 h-3.5" />
                <span>启动</span>
              </button>
              <button
                v-else
                type="button"
                :disabled="isLoading"
                class="h-8 inline-flex items-center gap-1.5 px-3 rounded-xl border border-border text-[12px] font-medium text-danger hover:bg-danger/10 disabled:opacity-50 cursor-pointer whitespace-nowrap"
                @click="stopCore"
              >
                <Square class="w-3.5 h-3.5" />
                <span>停止</span>
              </button>
              <button
                type="button"
                :disabled="isLoading"
                class="h-8 inline-flex items-center gap-1.5 px-3 rounded-xl border border-border text-[12px] font-medium text-ink hover:bg-subtle disabled:opacity-50 cursor-pointer whitespace-nowrap"
                @click="restartCore"
              >
                <RotateCw class="w-3.5 h-3.5" />
                <span>重启内核</span>
              </button>
            </div>
          </div>

          <div class="flex flex-wrap items-center gap-2 pt-2 border-t border-border/70">
            <button
              type="button"
              :disabled="isCheckingUpdate"
              class="h-7 inline-flex items-center gap-1 px-2.5 rounded-lg border border-border bg-canvas text-[11px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-40 cursor-pointer"
              @click="checkCoreUpdate(true)"
            >
              <ArrowUpCircle class="w-3 h-3 text-accent" />
              <span>{{ isCheckingUpdate ? '检查中...' : '检查内核更新' }}</span>
            </button>
            <button
              v-if="coreUpdate?.hasUpdate"
              type="button"
              :disabled="!coreStatus.running || isUpgradingCore"
              class="h-7 inline-flex items-center gap-1 px-2.5 rounded-lg bg-accent text-on-accent text-[11px] font-medium hover:bg-accent-hover disabled:opacity-40 cursor-pointer"
              @click="triggerCoreUpgrade"
            >
              <RefreshCw class="w-3 h-3" :class="{ 'animate-spin': isUpgradingCore }" />
              <span>{{ isUpgradingCore ? '升级中...' : '内核热升级' }}</span>
            </button>
            <button
              v-if="coreUpdate?.releaseUrl"
              type="button"
              class="h-7 inline-flex items-center gap-1 px-2.5 rounded-lg border border-border bg-canvas text-[11px] font-medium text-muted hover:text-ink cursor-pointer"
              @click="openUrl(coreUpdate.releaseUrl)"
            >
              <ExternalLink class="w-3 h-3" />
              <span>发布页</span>
            </button>
            <button
              type="button"
              :disabled="!coreStatus.running || isUpgradingGeo"
              class="h-7 inline-flex items-center gap-1 px-2.5 rounded-lg border border-border bg-canvas text-[11px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-40 cursor-pointer"
              @click="triggerGeoUpgrade"
            >
              <Database class="w-3 h-3" />
              <span>{{ isUpgradingGeo ? '更新 Geo...' : '更新 Geo 数据库' }}</span>
            </button>
            <button
              type="button"
              :disabled="!coreStatus.running"
              class="h-7 inline-flex items-center gap-1 px-2.5 rounded-lg border border-border bg-canvas text-[11px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-40 cursor-pointer"
              @click="flushDnsCache"
            >
              <Eraser class="w-3 h-3" />
              <span>清除 DNS 缓存</span>
            </button>
            <button
              type="button"
              :disabled="!coreStatus.running"
              class="h-7 inline-flex items-center gap-1 px-2.5 rounded-lg border border-border bg-canvas text-[11px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-40 cursor-pointer"
              @click="flushFakeIpCache"
            >
              <Sparkles class="w-3 h-3" />
              <span>清除 FakeIP 缓存</span>
            </button>
            <button
              type="button"
              :disabled="!coreStatus.running || isLoading"
              class="h-7 inline-flex items-center gap-1 px-2.5 rounded-lg border border-border bg-canvas text-[11px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-40 cursor-pointer"
              @click="reloadCoreConfig"
            >
              <RefreshCw class="w-3 h-3" />
              <span>重载配置</span>
            </button>
          </div>

          <div class="space-y-1.5 pt-2.5 border-t border-border/70">
            <label class="block text-[12px] font-medium text-ink">内核路径覆写</label>
            <div class="flex gap-2">
              <input
                v-model="form.corePath"
                type="text"
                placeholder="留空则自动探测 PATH 或本机已安装的内核"
                class="flex-1 min-w-0 h-8 px-3 text-[12px] font-mono bg-canvas border border-border rounded-xl text-ink placeholder:text-muted focus:outline-none focus:border-accent"
              />
              <button
                type="button"
                class="h-8 inline-flex items-center gap-1.5 px-3 rounded-xl border border-border text-[12px] font-medium text-ink hover:bg-subtle cursor-pointer whitespace-nowrap shrink-0"
                @click="handleDetectCore"
              >
                <Search class="w-3.5 h-3.5" />
                <span>自动探测</span>
              </button>
            </div>
            <p v-if="coreStatus.binaryPath" class="text-[11px] font-mono text-muted break-all">
              当前生效内核：{{ coreStatus.binaryPath }}
            </p>
          </div>
        </section>

        <!-- Network Settings Card (with live hot toggles) -->
        <section class="bg-surface border border-border rounded-2xl p-4 space-y-4">
          <h2 class="text-[14px] font-semibold text-ink">代理与网络</h2>

          <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <div class="min-w-0">
              <label class="block text-[12px] font-medium text-ink mb-1"
                >混合端口（HTTP + SOCKS5）</label
              >
              <input
                v-model.number="form.mixedPort"
                type="number"
                min="1024"
                max="65535"
                :disabled="isRemoteMode"
                class="w-full h-9 px-3 text-[13px] font-mono tabular-nums bg-canvas border border-border rounded-xl text-ink focus:outline-none focus:border-accent disabled:opacity-60"
              />
            </div>

            <div class="min-w-0">
              <label class="block text-[12px] font-medium text-ink mb-1"
                >日志级别（即时生效）</label
              >
              <select
                v-model="form.logLevel"
                class="w-full h-9 px-3 text-[13px] bg-canvas border border-border rounded-xl text-ink focus:outline-none focus:border-accent"
                @change="
                  coreStatus.running ? hotPatchConfig({ 'log-level': form.logLevel }) : undefined
                "
              >
                <option value="silent">静默（silent）</option>
                <option value="error">错误（error）</option>
                <option value="warning">警告（warning）</option>
                <option value="info">信息（info）</option>
                <option value="debug">调试（debug）</option>
              </select>
            </div>
          </div>

          <div class="flex items-center justify-between gap-3 pt-2.5 border-t border-border/70">
            <div>
              <div class="text-[13px] font-medium text-ink">允许局域网连接</div>
              <div class="text-[12px] text-muted">
                允许同一局域网下的其他设备通过混合端口使用代理（即时生效）。
              </div>
            </div>
            <button
              type="button"
              role="switch"
              :aria-checked="settings.allowLan"
              :disabled="isRemoteMode && !coreStatus.running"
              class="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors cursor-pointer disabled:opacity-40"
              :class="settings.allowLan ? 'bg-accent' : 'bg-border-strong'"
              @click="hotPatchConfig({ 'allow-lan': !settings.allowLan })"
            >
              <span
                class="inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-xs transition-transform"
                :class="settings.allowLan ? 'translate-x-4.5' : 'translate-x-1'"
              />
            </button>
          </div>

          <div class="flex items-center justify-between gap-3 pt-2.5 border-t border-border/70">
            <div>
              <div class="text-[13px] font-medium text-ink">启用 IPv6 流量</div>
              <div class="text-[12px] text-muted">
                开启或关闭 Mihomo IPv6 解析与转发（即时生效）。
              </div>
            </div>
            <button
              type="button"
              role="switch"
              :aria-checked="settings.ipv6"
              :disabled="isRemoteMode && !coreStatus.running"
              class="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors cursor-pointer disabled:opacity-40"
              :class="settings.ipv6 ? 'bg-accent' : 'bg-border-strong'"
              @click="hotPatchConfig({ ipv6: !settings.ipv6 })"
            >
              <span
                class="inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-xs transition-transform"
                :class="settings.ipv6 ? 'translate-x-4.5' : 'translate-x-1'"
              />
            </button>
          </div>
        </section>

        <!-- Terminal Proxy Helper (local Tauri mode) -->
        <section
          v-if="!isRemoteMode"
          class="bg-surface border border-border rounded-2xl p-4 space-y-2.5"
        >
          <div class="flex items-center justify-between gap-2">
            <div>
              <h2 class="text-[14px] font-semibold text-ink">终端代理命令</h2>
              <p class="text-[12px] text-muted mt-0.5">
                在命令行窗口临时开启代理时可直接复制执行。
              </p>
            </div>
            <button
              type="button"
              class="h-8 inline-flex items-center gap-1.5 px-3 rounded-xl border border-border text-[12px] font-medium text-ink hover:bg-subtle cursor-pointer whitespace-nowrap shrink-0"
              @click="handleCopyShellProxy"
            >
              <Copy class="w-3.5 h-3.5" />
              <span>复制命令</span>
            </button>
          </div>
          <pre
            class="p-3 rounded-xl bg-canvas border border-border text-[11px] font-mono text-ink overflow-x-auto select-all"
            >{{ shellCommand }}</pre>
        </section>

        <!-- Core Log Viewer (local Tauri mode) -->
        <section
          v-if="!isRemoteMode"
          class="bg-surface border border-border rounded-2xl p-4 space-y-3"
        >
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <FileText class="w-4 h-4 text-muted" />
              <h2 class="text-[14px] font-semibold text-ink">内核进程文件日志</h2>
            </div>
            <div class="flex items-center gap-1.5 shrink-0">
              <button
                v-if="shouldShowLogs"
                type="button"
                :disabled="isLoadingLogs"
                class="h-7 px-2.5 rounded-lg border border-border text-[12px] font-medium text-muted hover:text-ink hover:bg-subtle cursor-pointer whitespace-nowrap"
                @click="loadCoreLog"
              >
                {{ isLoadingLogs ? '读取中...' : '刷新日志' }}
              </button>
              <button
                type="button"
                class="h-7 px-2.5 rounded-lg border border-border text-[12px] font-medium text-ink hover:bg-subtle cursor-pointer whitespace-nowrap"
                @click="toggleLogs"
              >
                {{ shouldShowLogs ? '收起日志' : '查看日志' }}
              </button>
            </div>
          </div>
          <pre
            v-if="shouldShowLogs"
            class="p-3 rounded-xl bg-canvas border border-border text-[11px] font-mono text-ink max-h-56 overflow-y-auto whitespace-pre-wrap break-all"
            >{{ logContent || '暂无日志输出' }}</pre>
        </section>

        <!-- Architecture Note, License & Paths -->
        <section
          class="bg-surface border border-border rounded-2xl p-4 space-y-2 text-[12px] text-muted"
        >
          <div class="font-medium text-ink">轻量化运行机制与开源声明</div>
          <p class="leading-relaxed">
            关闭主窗口或进入轻量模式后将彻底销毁 WebView
            渲染进程以释放内存，后台仅保留系统托盘与内置 Mihomo
            单核运行。轻量模式下左键点击状态栏图标可直接打开菜单，支持切换代理节点、开关系统代理或
            TUN 模式。
          </p>
          <p class="leading-relaxed">
            内置代理核心基于
            <button
              type="button"
              class="text-accent hover:underline cursor-pointer font-medium"
              @click="openUrl('https://github.com/MetaCubeX/mihomo')"
            >
              MetaCubeX / Mihomo
            </button>
            （GPL-3.0 开源许可证），GeoIP 数据库来源于 MetaCubeX / meta-rules-dat。
          </p>
          <div
            v-if="appPaths && !isRemoteMode"
            class="pt-2 border-t border-border/70 font-mono text-[11px] space-y-1 break-all"
          >
            <div>数据目录：{{ appPaths.appDataDir }}</div>
            <div>运行时配置：{{ appPaths.runtimeConfigPath }}</div>
          </div>
        </section>
      </div>
    </div>
  </div>
</template>
