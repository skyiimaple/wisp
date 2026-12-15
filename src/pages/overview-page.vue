<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import {
  Activity,
  ArrowDown,
  ArrowRight,
  ArrowUp,
  BarChart3,
  Cpu,
  Eraser,
  FileCode2,
  Globe,
  Network,
  Play,
  RefreshCw,
  RotateCw,
  Search,
  Server,
  ShieldCheck,
  Sparkles,
  Wifi,
  X,
  Zap,
} from 'lucide-vue-next';
import TextWithFlags from '@/components/TextWithFlags.vue';
import { useWisp } from '@/store/useWisp';
import {
  aggregateTopChains,
  aggregateTopHosts,
  formatBytes,
  formatDelay,
  formatSpeed,
  getDelayTone,
} from '@/utils/profile-utils';
import type { IDnsQueryResponse, IMihomoConnection, ProxyMode, ITrafficTick } from '@/types';

const HISTORY_LIMIT = 40;

const {
  activeTab,
  isCommandPaletteOpen,
  coreStatus,
  coreUpdate,
  runtimeInfo,
  settings,
  activeProfile,
  displayProxyGroups,
  currentActiveNode,
  isLoading,
  isRemoteMode,
  activeBackend,
  isConnectivityLoading,
  connectivityReport,
  getClient,
  navigateToProxyGroup,
  testNodeLatency,
  toggleSystemProxy,
  toggleTunMode,
  hotPatchConfig,
  changeMode,
  startCore,
  restartCore,
  flushDnsCache,
  flushFakeIpCache,
  reloadCoreConfig,
  runConnectivityCheck,
  showToast,
} = useWisp();

const tick = ref<ITrafficTick>({ up: 0, down: 0 });
const downloadTotal = ref(0);
const uploadTotal = ref(0);
const activeConnCount = ref(0);
const activeConnections = ref<IMihomoConnection[]>([]);
const trafficRankTab = ref<'hosts' | 'chains'>('hosts');
const memoryInUse = ref(0);
const history = ref<ITrafficTick[]>(
  Array.from({ length: HISTORY_LIMIT }, () => ({ up: 0, down: 0 })),
);

const showDnsModal = ref(false);
const dnsDomain = ref('');
const dnsType = ref('A');
const dnsLoading = ref(false);
const dnsResult = ref<IDnsQueryResponse | null>(null);
const dnsError = ref('');
const testingActiveNode = ref(false);

let stopTraffic: (() => void) | null = null;
let stopConnections: (() => void) | null = null;
let stopMemory: (() => void) | null = null;

function disconnectStreams() {
  stopTraffic?.();
  stopTraffic = null;
  stopConnections?.();
  stopConnections = null;
  stopMemory?.();
  stopMemory = null;
}

function resetTelemetry() {
  tick.value = { up: 0, down: 0 };
  downloadTotal.value = 0;
  uploadTotal.value = 0;
  memoryInUse.value = 0;
  activeConnCount.value = 0;
  activeConnections.value = [];
  history.value = Array.from({ length: HISTORY_LIMIT }, () => ({ up: 0, down: 0 }));
}

function connectStreams() {
  disconnectStreams();
  const client = getClient();
  if (!client) {
    resetTelemetry();
    return;
  }

  stopTraffic = client.connectTraffic((nextTick) => {
    tick.value = nextTick;
    history.value = [...history.value.slice(1), nextTick];
  });

  stopConnections = client.connectConnections((snapshot) => {
    downloadTotal.value = snapshot.downloadTotal ?? 0;
    uploadTotal.value = snapshot.uploadTotal ?? 0;
    const list = snapshot.connections ?? [];
    activeConnections.value = list;
    activeConnCount.value = list.length;
  });

  stopMemory = client.connectMemory((mem) => {
    memoryInUse.value = mem.inuse ?? 0;
  });
}

function handleDnsEscape(event: KeyboardEvent) {
  if (isCommandPaletteOpen.value) return;
  if (event.key === 'Escape' && showDnsModal.value) {
    showDnsModal.value = false;
  }
}

onMounted(() => {
  connectStreams();
  window.addEventListener('keydown', handleDnsEscape);
});

watch(
  () => [coreStatus.value.running, coreStatus.value.port, activeBackend.value?.id] as const,
  ([, , nextBackendId], [, , prevBackendId]) => {
    if (nextBackendId !== prevBackendId) {
      resetTelemetry();
    }
    connectStreams();
  },
);

onUnmounted(() => {
  disconnectStreams();
  window.removeEventListener('keydown', handleDnsEscape);
});

const trafficRankItems = computed(() =>
  trafficRankTab.value === 'hosts'
    ? aggregateTopHosts(activeConnections.value, 5)
    : aggregateTopChains(activeConnections.value, 5),
);

const peakSpeed = computed(() => {
  let maxVal = 1024;
  for (const item of history.value) {
    if (item.down > maxVal) maxVal = item.down;
    if (item.up > maxVal) maxVal = item.up;
  }
  return maxVal;
});

function buildSeriesPath(
  key: 'down' | 'up',
  width: number,
  height: number,
): {
  line: string;
  area: string;
} {
  const pts = history.value;
  const max = peakSpeed.value;
  const stepX = pts.length > 1 ? width / (pts.length - 1) : width;
  const topPad = 8;
  const bottomPad = 4;
  const usableHeight = Math.max(10, height - topPad - bottomPad);

  const coords = pts.map((item, idx) => {
    const x = Number((idx * stepX).toFixed(2));
    const ratio = Math.min(1, Math.max(0, item[key] / max));
    const y = Number((topPad + usableHeight * (1 - ratio)).toFixed(2));
    return { x, y };
  });

  const line = coords.map((pt, idx) => `${idx === 0 ? 'M' : 'L'} ${pt.x} ${pt.y}`).join(' ');
  const area = `${line} L ${width} ${height} L 0 ${height} Z`;
  return { line, area };
}

const chartWidth = 600;
const chartHeight = 148;
const downChart = computed(() => buildSeriesPath('down', chartWidth, chartHeight));
const upChart = computed(() => buildSeriesPath('up', chartWidth, chartHeight));

const modes: { id: ProxyMode; label: string }[] = [
  { id: 'rule', label: '规则模式' },
  { id: 'global', label: '全局模式' },
  { id: 'direct', label: '直连模式' },
];

const usagePercent = computed(() => {
  const info = activeProfile.value?.userinfo;
  if (!info || info.total <= 0) return 0;
  return Math.min(100, Math.round(((info.upload + info.download) / info.total) * 100));
});

const previewGroups = computed(() => {
  const active = currentActiveNode.value;
  return displayProxyGroups.value.slice(0, 6).map((group) => {
    const isActive = active.mode !== 'direct' && active.leafGroupName === group.name;
    return {
      name: group.name,
      type: group.type,
      isActive,
      now: isActive ? active.leafName : '点击选择节点',
      delay: isActive ? active.delay : undefined,
      count: group.all?.length ?? 0,
    };
  });
});

async function handleTestActiveNode() {
  if (!currentActiveNode.value.groupName || testingActiveNode.value) return;
  testingActiveNode.value = true;
  try {
    await testNodeLatency(currentActiveNode.value.leafName);
  } finally {
    testingActiveNode.value = false;
  }
}

const DELAY_TEXT_CLASSES = {
  fast: 'text-fast',
  warning: 'text-warning',
  danger: 'text-danger',
  muted: 'text-muted',
} as const;

function delayClass(ms?: number): string {
  return DELAY_TEXT_CLASSES[getDelayTone(ms)];
}

async function handleDnsQuery() {
  const domain = dnsDomain.value.trim();
  if (!domain) {
    dnsError.value = '请输入要查询的域名';
    return;
  }
  const client = getClient();
  if (!client) {
    showToast('请先启动或连接 Mihomo 后端', 'error');
    return;
  }
  dnsError.value = '';
  dnsLoading.value = true;
  try {
    dnsResult.value = await client.queryDns(domain, dnsType.value);
  } catch (err) {
    dnsError.value = err instanceof Error ? err.message : String(err);
    dnsResult.value = null;
  } finally {
    dnsLoading.value = false;
  }
}
</script>

<template>
  <div class="h-full flex flex-col">
    <!-- Translucent Sticky Header -->
    <header
      class="h-[54px] shrink-0 px-3.5 md:px-5 border-b border-border bg-surface/85 backdrop-blur-md flex items-center justify-between gap-2"
    >
      <div class="flex items-center gap-2 min-w-0">
        <h1 class="text-[15px] font-semibold text-ink tracking-tight whitespace-nowrap">概览</h1>
        <span
          class="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full border text-[11px] font-medium whitespace-nowrap shrink-0"
          :class="
            coreStatus.running
              ? 'bg-accent-soft border-accent/30 text-accent'
              : 'bg-subtle border-border text-muted'
          "
        >
          <span
            class="w-1.5 h-1.5 rounded-full"
            :class="coreStatus.running ? 'bg-fast' : 'bg-danger'"
          />
          {{
            coreStatus.running
              ? `Mihomo ${coreStatus.version || '运行中'}`
              : isRemoteMode
                ? '未连接'
                : '内核未启动'
          }}
        </span>
        <button
          v-if="isRemoteMode && activeBackend"
          type="button"
          class="hidden sm:inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full bg-subtle border border-border text-[11px] text-muted hover:text-ink cursor-pointer truncate max-w-[180px]"
          @click="activeTab = 'settings'"
        >
          <Server class="w-3 h-3 text-accent shrink-0" />
          <span class="truncate">{{ activeBackend.name }}</span>
        </button>
        <span
          v-else-if="activeProfile"
          class="hidden sm:inline-flex px-2.5 py-0.5 rounded-full bg-subtle border border-border text-[11px] text-muted truncate max-w-[180px]"
        >
          {{ activeProfile.name }}
        </span>
        <span
          v-if="coreStatus.running && runtimeInfo?.tunEnable && runtimeInfo?.tunDevice"
          class="hidden md:inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-fast/15 text-fast text-[11px] font-mono tabular-nums shrink-0"
        >
          TUN · {{ runtimeInfo.tunDevice }}
        </span>
      </div>

      <div class="flex items-center gap-1.5 shrink-0">
        <button
          v-if="coreUpdate?.hasUpdate"
          type="button"
          class="hidden sm:inline-flex items-center gap-1 px-2.5 h-8 rounded-xl bg-accent-soft border border-accent/30 text-accent text-[11px] font-medium hover:bg-accent-soft-strong cursor-pointer whitespace-nowrap"
          @click="activeTab = 'settings'"
        >
          <span>新内核 {{ coreUpdate.latestVersion }}</span>
        </button>

        <button
          type="button"
          title="全局命令面板 (⌘/Ctrl + K)"
          class="h-8 inline-flex items-center gap-1 px-2.5 rounded-xl border border-border bg-surface text-[11px] text-muted hover:text-ink hover:bg-subtle cursor-pointer whitespace-nowrap"
          @click="isCommandPaletteOpen = true"
        >
          <Search class="w-3.5 h-3.5" />
          <span class="hidden sm:inline font-mono">⌘K</span>
        </button>

        <button
          v-if="!coreStatus.running && !isRemoteMode"
          type="button"
          :disabled="isLoading"
          class="h-8 inline-flex items-center gap-1.5 px-3 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover disabled:opacity-50 cursor-pointer whitespace-nowrap"
          @click="startCore"
        >
          <Play class="w-3.5 h-3.5" />
          <span>启动内核</span>
        </button>
        <button
          v-else
          type="button"
          :disabled="isLoading"
          class="h-8 inline-flex items-center gap-1.5 px-3 rounded-xl border border-border bg-surface text-ink text-[12px] font-medium hover:bg-subtle disabled:opacity-50 cursor-pointer whitespace-nowrap"
          @click="restartCore"
        >
          <RotateCw class="w-3.5 h-3.5" />
          <span>{{ isRemoteMode ? '重连' : '重启内核' }}</span>
        </button>
      </div>
    </header>

    <div class="flex-1 overflow-y-auto p-3.5 md:p-5 space-y-4">
      <!-- Core Runtime Diagnostic / Conflict Warning Banner -->
      <section
        v-if="!isRemoteMode && coreStatus.lastError"
        class="bg-danger/10 border border-danger/35 rounded-2xl px-4 py-3 flex flex-col sm:flex-row sm:items-center justify-between gap-2.5"
      >
        <p class="text-[12px] text-danger font-medium leading-relaxed break-words">
          {{ coreStatus.lastError }}
        </p>
        <button
          type="button"
          class="h-7 px-3 rounded-lg bg-surface border border-danger/30 text-[11px] font-medium text-danger hover:bg-danger/10 cursor-pointer whitespace-nowrap shrink-0 self-start sm:self-center"
          @click="activeTab = 'settings'"
        >
          前往设置排查
        </button>
      </section>

      <!-- Current Active Outbound Node Card -->
      <section
        class="bg-surface border border-border rounded-2xl p-3.5 md:p-4 flex flex-col sm:flex-row sm:items-center justify-between gap-3"
      >
        <div class="flex items-start sm:items-center gap-3 min-w-0">
          <div
            class="w-9 h-9 rounded-xl bg-accent-soft text-accent flex items-center justify-center shrink-0"
          >
            <Globe class="w-4.5 h-4.5" />
          </div>
          <div class="min-w-0 flex-1">
            <div class="flex flex-wrap items-center gap-2 min-w-0">
              <span class="text-[11px] font-medium text-muted">当前使用节点</span>
              <span class="px-1.5 py-0.5 rounded bg-subtle text-[10px] font-medium text-muted">
                {{ modes.find((m) => m.id === currentActiveNode.mode)?.label }}
              </span>
              <span
                v-if="currentActiveNode.protocol"
                class="px-1.5 py-0.5 rounded bg-accent-soft text-accent text-[10px] font-mono"
              >
                {{ currentActiveNode.protocol }}
              </span>
            </div>
            <TextWithFlags
              :text="currentActiveNode.leafName"
              class="text-[15px] font-semibold text-ink truncate mt-0.5"
            />
            <TextWithFlags
              v-if="currentActiveNode.groupName && currentActiveNode.chain.length > 0"
              :text="[currentActiveNode.groupName, ...currentActiveNode.chain].join(' → ')"
              class="text-[11px] text-muted truncate mt-0.5"
            />
          </div>
        </div>

        <div class="flex items-center gap-2 shrink-0 self-end sm:self-center">
          <span
            class="px-2.5 py-1 rounded-lg bg-canvas border border-border text-[12px] font-mono tabular-nums font-medium"
            :class="delayClass(currentActiveNode.delay)"
          >
            {{ formatDelay(currentActiveNode.delay) }}
          </span>
          <button
            v-if="coreStatus.running && currentActiveNode.groupName"
            type="button"
            :disabled="testingActiveNode"
            class="h-8 inline-flex items-center gap-1 px-2.5 rounded-xl border border-border bg-canvas text-[12px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-50 cursor-pointer whitespace-nowrap"
            @click="handleTestActiveNode"
          >
            <Zap class="w-3.5 h-3.5 text-accent" :class="{ 'animate-pulse': testingActiveNode }" />
            <span>{{ testingActiveNode ? '测速中' : '测速' }}</span>
          </button>
          <button
            type="button"
            class="h-8 inline-flex items-center gap-1 px-3 rounded-xl bg-accent-soft text-accent text-[12px] font-medium hover:bg-accent-soft-strong cursor-pointer whitespace-nowrap"
            @click="
              currentActiveNode.leafGroupName || currentActiveNode.groupName
                ? navigateToProxyGroup((currentActiveNode.leafGroupName || currentActiveNode.groupName)!)
                : (activeTab = 'proxies')
            "
          >
            <span>切换节点</span>
            <ArrowRight class="w-3.5 h-3.5" />
          </button>
        </div>
      </section>

      <!-- 4 Telemetry Stat Cards -->
      <section class="grid grid-cols-2 lg:grid-cols-4 gap-2.5 md:gap-3">
        <div
          class="bg-surface border border-border rounded-2xl p-3.5 md:p-4 flex items-start justify-between gap-2"
        >
          <div class="min-w-0">
            <div class="text-[12px] text-muted font-medium">下载速率</div>
            <div
              class="text-[18px] md:text-[20px] font-semibold font-mono tabular-nums text-ink mt-1 truncate"
            >
              {{ coreStatus.running ? formatSpeed(tick.down) : '0 B/s' }}
            </div>
            <div class="text-[11px] text-muted font-mono tabular-nums mt-1 truncate">
              累计 {{ formatBytes(downloadTotal) }}
            </div>
          </div>
          <div
            class="w-8 h-8 md:w-9 md:h-9 rounded-xl bg-accent-soft text-accent flex items-center justify-center shrink-0"
          >
            <ArrowDown class="w-4 h-4" />
          </div>
        </div>

        <div
          class="bg-surface border border-border rounded-2xl p-3.5 md:p-4 flex items-start justify-between gap-2"
        >
          <div class="min-w-0">
            <div class="text-[12px] text-muted font-medium">上传速率</div>
            <div
              class="text-[18px] md:text-[20px] font-semibold font-mono tabular-nums text-ink mt-1 truncate"
            >
              {{ coreStatus.running ? formatSpeed(tick.up) : '0 B/s' }}
            </div>
            <div class="text-[11px] text-muted font-mono tabular-nums mt-1 truncate">
              累计 {{ formatBytes(uploadTotal) }}
            </div>
          </div>
          <div
            class="w-8 h-8 md:w-9 md:h-9 rounded-xl bg-subtle text-muted flex items-center justify-center shrink-0"
          >
            <ArrowUp class="w-4 h-4" />
          </div>
        </div>

        <button
          type="button"
          class="text-left bg-surface border border-border hover:border-border-strong rounded-2xl p-3.5 md:p-4 flex items-start justify-between gap-2 transition-colors cursor-pointer"
          @click="activeTab = 'connections'"
        >
          <div class="min-w-0">
            <div class="text-[12px] text-muted font-medium">活跃连接</div>
            <div
              class="text-[18px] md:text-[20px] font-semibold font-mono tabular-nums text-ink mt-1"
            >
              {{ coreStatus.running ? activeConnCount : 0 }}
            </div>
            <div class="text-[11px] text-accent mt-1 inline-flex items-center gap-0.5">
              <span>连接明细</span>
              <ArrowRight class="w-3 h-3" />
            </div>
          </div>
          <div
            class="w-8 h-8 md:w-9 md:h-9 rounded-xl bg-accent-soft text-accent flex items-center justify-center shrink-0"
          >
            <Activity class="w-4 h-4" />
          </div>
        </button>

        <div
          class="bg-surface border border-border rounded-2xl p-3.5 md:p-4 flex items-start justify-between gap-2"
        >
          <div class="min-w-0">
            <div class="text-[12px] text-muted font-medium">内核内存</div>
            <div
              class="text-[18px] md:text-[20px] font-semibold font-mono tabular-nums text-ink mt-1 truncate"
            >
              {{ coreStatus.running && memoryInUse > 0 ? formatBytes(memoryInUse) : '—' }}
            </div>
            <div class="text-[11px] text-muted font-mono tabular-nums mt-1">
              端口 :{{ settings.mixedPort }}
            </div>
          </div>
          <div
            class="w-8 h-8 md:w-9 md:h-9 rounded-xl bg-subtle text-muted flex items-center justify-center shrink-0"
          >
            <Cpu class="w-4 h-4" />
          </div>
        </div>
      </section>

      <!-- Real-time Traffic Sparkline Chart -->
      <section class="bg-surface border border-border rounded-2xl p-4 space-y-3">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 class="text-[14px] font-semibold text-ink">实时流量监控</h2>
            <p class="text-[11px] text-muted mt-0.5">最近 40 秒下行与上行吞吐趋势</p>
          </div>
          <div class="flex items-center gap-3 md:gap-4 text-[12px] font-mono tabular-nums">
            <span class="inline-flex items-center gap-1.5 text-ink">
              <span class="w-2.5 h-2.5 rounded-full bg-accent" />
              下行 {{ formatSpeed(tick.down) }}
            </span>
            <span class="inline-flex items-center gap-1.5 text-muted">
              <span class="w-2.5 h-2.5 rounded-full bg-muted/60" />
              上行 {{ formatSpeed(tick.up) }}
            </span>
            <span class="hidden sm:inline text-[11px] text-muted">
              峰值 {{ formatSpeed(peakSpeed) }}
            </span>
          </div>
        </div>

        <div
          class="relative w-full h-[140px] md:h-[156px] rounded-xl bg-canvas/70 border border-border/70 overflow-hidden px-1 pt-2"
        >
          <svg
            :viewBox="`0 0 ${chartWidth} ${chartHeight}`"
            preserveAspectRatio="none"
            class="w-full h-full block"
          >
            <defs>
              <linearGradient id="wisp-down-fill" x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stop-color="var(--wisp-accent)" stop-opacity="0.28" />
                <stop offset="100%" stop-color="var(--wisp-accent)" stop-opacity="0.01" />
              </linearGradient>
            </defs>

            <line
              x1="0"
              :y1="chartHeight * 0.25"
              :x2="chartWidth"
              :y2="chartHeight * 0.25"
              stroke="var(--wisp-border)"
              stroke-dasharray="4 4"
              stroke-width="1"
            />
            <line
              x1="0"
              :y1="chartHeight * 0.55"
              :x2="chartWidth"
              :y2="chartHeight * 0.55"
              stroke="var(--wisp-border)"
              stroke-dasharray="4 4"
              stroke-width="1"
            />
            <line
              x1="0"
              :y1="chartHeight * 0.85"
              :x2="chartWidth"
              :y2="chartHeight * 0.85"
              stroke="var(--wisp-border)"
              stroke-dasharray="4 4"
              stroke-width="1"
            />

            <path
              :d="upChart.line"
              fill="none"
              stroke="var(--wisp-muted)"
              stroke-opacity="0.55"
              stroke-width="1.6"
              stroke-dasharray="4 3"
              vector-effect="non-scaling-stroke"
            />

            <path :d="downChart.area" fill="url(#wisp-down-fill)" />
            <path
              :d="downChart.line"
              fill="none"
              stroke="var(--wisp-accent)"
              stroke-width="2.2"
              stroke-linecap="round"
              stroke-linejoin="round"
              vector-effect="non-scaling-stroke"
            />
          </svg>
        </div>
      </section>

      <!-- Exit IP & Site Connectivity Card -->
      <section class="bg-surface border border-border rounded-2xl p-4 space-y-3">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex items-center gap-2 min-w-0">
            <Wifi class="w-4 h-4 text-accent shrink-0" />
            <h2 class="text-[14px] font-semibold text-ink">出口 IP 与连通性检测</h2>
            <span
              v-if="connectivityReport?.exitIp"
              class="px-2 py-0.5 rounded-full bg-accent-soft text-accent text-[11px] font-mono tabular-nums truncate"
            >
              出口 IP: {{ connectivityReport.exitIp }}
            </span>
          </div>

          <button
            type="button"
            :disabled="isConnectivityLoading"
            class="h-8 inline-flex items-center gap-1.5 px-3 rounded-xl border border-border bg-canvas text-[12px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-50 cursor-pointer whitespace-nowrap"
            @click="runConnectivityCheck"
          >
            <RefreshCw class="w-3.5 h-3.5" :class="{ 'animate-spin': isConnectivityLoading }" />
            <span>{{ isConnectivityLoading ? '检测中...' : '开始检测' }}</span>
          </button>
        </div>

        <div v-if="!connectivityReport" class="text-[12px] text-muted py-1">
          点击「开始检测」以测试当前代理链路下的出口 IP 及常见海外站点延迟。
        </div>
        <div v-else class="grid grid-cols-2 sm:grid-cols-4 gap-2.5">
          <div
            v-for="item in connectivityReport.results"
            :key="item.name"
            class="px-3 py-2.5 rounded-xl bg-canvas border border-border/80 flex items-center justify-between gap-2"
          >
            <span class="text-[12px] font-medium text-ink truncate">{{ item.name }}</span>
            <span
              class="text-[12px] font-mono tabular-nums font-medium shrink-0"
              :class="item.ok ? delayClass(item.latencyMs ?? undefined) : 'text-danger'"
            >
              {{ item.ok && item.latencyMs !== null ? `${item.latencyMs} ms` : '失败' }}
            </span>
          </div>
        </div>
      </section>

      <!-- Top Hosts / Top Proxy Chains Traffic Ranking Card -->
      <section class="bg-surface border border-border rounded-2xl p-4 space-y-3">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            <BarChart3 class="w-4 h-4 text-accent shrink-0" />
            <h2 class="text-[14px] font-semibold text-ink">实时流量占比排行</h2>
          </div>

          <div class="flex items-center gap-2">
            <div class="bg-subtle p-0.5 rounded-xl inline-flex items-center gap-0.5">
              <button
                type="button"
                class="h-7 px-2.5 rounded-lg text-[11px] font-medium transition-colors cursor-pointer whitespace-nowrap"
                :class="
                  trafficRankTab === 'hosts'
                    ? 'bg-surface text-accent shadow-xs'
                    : 'text-muted hover:text-ink'
                "
                @click="trafficRankTab = 'hosts'"
              >
                Top 域名
              </button>
              <button
                type="button"
                class="h-7 px-2.5 rounded-lg text-[11px] font-medium transition-colors cursor-pointer whitespace-nowrap"
                :class="
                  trafficRankTab === 'chains'
                    ? 'bg-surface text-accent shadow-xs'
                    : 'text-muted hover:text-ink'
                "
                @click="trafficRankTab = 'chains'"
              >
                Top 节点
              </button>
            </div>

            <button
              type="button"
              class="text-[12px] text-accent hover:underline cursor-pointer whitespace-nowrap"
              @click="activeTab = 'connections'"
            >
              详情
            </button>
          </div>
        </div>

        <div v-if="trafficRankItems.length === 0" class="text-[12px] text-muted py-2">
          {{
            coreStatus.running ? '当前暂无活跃连接流量样本' : '启动或连接内核后即可统计活跃流量排行'
          }}
        </div>
        <div v-else class="space-y-2.5">
          <button
            v-for="item in trafficRankItems"
            :key="item.label"
            type="button"
            class="w-full text-left space-y-1.5 group cursor-pointer"
            @click="activeTab = 'connections'"
          >
            <div class="flex items-center justify-between gap-2 text-[12px]">
              <div class="flex items-center gap-2 min-w-0">
                <TextWithFlags
                  :text="item.label"
                  class="font-mono text-ink truncate group-hover:text-accent transition-colors"
                />
                <span
                  class="px-1.5 py-0.5 rounded bg-subtle text-[10px] font-mono tabular-nums text-muted shrink-0"
                >
                  {{ item.count }} 连接
                </span>
              </div>
              <div class="flex items-center gap-2 font-mono tabular-nums text-[11px] shrink-0">
                <span class="text-ink font-medium">{{ formatBytes(item.total) }}</span>
                <span class="text-muted w-9 text-right">{{ item.percent }}%</span>
              </div>
            </div>
            <div class="h-1.5 bg-subtle rounded-full overflow-hidden">
              <div
                class="h-full bg-accent rounded-full transition-all duration-300"
                :style="{ width: `${Math.max(4, item.percent)}%` }"
              />
            </div>
          </button>
        </div>
      </section>

      <!-- Bottom 2-Column Grid -->
      <section class="grid grid-cols-1 lg:grid-cols-2 gap-3.5">
        <!-- Quick Controls, Tools & Subscription Card -->
        <div class="bg-surface border border-border rounded-2xl p-4 space-y-3.5">
          <div class="flex items-center justify-between gap-2">
            <h2 class="text-[14px] font-semibold text-ink">快捷控制与诊断</h2>
            <button
              v-if="!isRemoteMode"
              type="button"
              class="text-[12px] text-accent hover:underline cursor-pointer whitespace-nowrap"
              @click="activeTab = 'profiles'"
            >
              管理订阅
            </button>
          </div>

          <!-- Quick Mode Switcher -->
          <div class="space-y-2">
            <div class="text-[12px] text-muted font-medium">路由模式</div>
            <div class="bg-subtle p-1 rounded-xl grid grid-cols-3 gap-1">
              <button
                v-for="mode in modes"
                :key="mode.id"
                type="button"
                class="h-8 rounded-lg text-[12px] transition-all cursor-pointer whitespace-nowrap"
                :class="
                  settings.mode === mode.id
                    ? 'bg-surface text-accent font-medium shadow-xs'
                    : 'text-muted hover:text-ink'
                "
                @click="changeMode(mode.id)"
              >
                {{ mode.label }}
              </button>
            </div>
          </div>

          <!-- Quick Toggles: System Proxy / TUN / IPv6 -->
          <div class="grid grid-cols-1 sm:grid-cols-2 gap-2">
            <div
              v-if="!isRemoteMode"
              class="flex items-center justify-between gap-2 p-2.5 rounded-xl bg-canvas border border-border/80"
            >
              <div class="flex items-center gap-2 min-w-0">
                <ShieldCheck
                  class="w-4 h-4 shrink-0"
                  :class="settings.systemProxy ? 'text-accent' : 'text-muted'"
                />
                <div class="min-w-0">
                  <div class="text-[12px] font-medium text-ink">系统代理</div>
                  <div class="text-[10px] font-mono text-muted">:{{ settings.mixedPort }}</div>
                </div>
              </div>
              <button
                type="button"
                role="switch"
                :aria-checked="settings.systemProxy"
                class="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors cursor-pointer"
                :class="settings.systemProxy ? 'bg-accent' : 'bg-border-strong'"
                @click="toggleSystemProxy"
              >
                <span
                  class="inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-xs transition-transform"
                  :class="settings.systemProxy ? 'translate-x-4.5' : 'translate-x-1'"
                />
              </button>
            </div>

            <div
              class="flex items-center justify-between gap-2 p-2.5 rounded-xl bg-canvas border border-border/80"
            >
              <div class="flex items-center gap-2 min-w-0">
                <Network
                  class="w-4 h-4 shrink-0"
                  :class="settings.tunEnabled ? 'text-accent' : 'text-muted'"
                />
                <div class="min-w-0">
                  <div class="text-[12px] font-medium text-ink">TUN 模式</div>
                  <div class="text-[10px] text-muted">{{ settings.tunStack }}</div>
                </div>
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

            <div
              class="flex items-center justify-between gap-2 p-2.5 rounded-xl bg-canvas border border-border/80"
            >
              <div class="min-w-0">
                <div class="text-[12px] font-medium text-ink">IPv6 流量</div>
                <div class="text-[10px] text-muted">运行时热切换</div>
              </div>
              <button
                type="button"
                role="switch"
                :aria-checked="settings.ipv6"
                :disabled="!coreStatus.running"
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
          </div>

          <!-- Core Utilities Bar -->
          <div class="grid grid-cols-2 sm:grid-cols-4 gap-2">
            <button
              type="button"
              :disabled="!coreStatus.running"
              class="h-8 inline-flex items-center justify-center gap-1.5 px-2.5 rounded-xl border border-border bg-canvas text-[11px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-40 cursor-pointer whitespace-nowrap"
              @click="flushDnsCache"
            >
              <Eraser class="w-3.5 h-3.5 shrink-0" />
              <span>清 DNS</span>
            </button>
            <button
              type="button"
              :disabled="!coreStatus.running"
              class="h-8 inline-flex items-center justify-center gap-1.5 px-2.5 rounded-xl border border-border bg-canvas text-[11px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-40 cursor-pointer whitespace-nowrap"
              @click="flushFakeIpCache"
            >
              <Sparkles class="w-3.5 h-3.5 shrink-0" />
              <span>清 FakeIP</span>
            </button>
            <button
              type="button"
              :disabled="!coreStatus.running || isLoading"
              class="h-8 inline-flex items-center justify-center gap-1.5 px-2.5 rounded-xl border border-border bg-canvas text-[11px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-40 cursor-pointer whitespace-nowrap"
              @click="reloadCoreConfig"
            >
              <RefreshCw class="w-3.5 h-3.5 shrink-0" />
              <span>重载配置</span>
            </button>
            <button
              type="button"
              :disabled="!coreStatus.running"
              class="h-8 inline-flex items-center justify-center gap-1.5 px-2.5 rounded-xl border border-border bg-canvas text-[11px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-40 cursor-pointer whitespace-nowrap"
              @click="showDnsModal = true"
            >
              <Search class="w-3.5 h-3.5 shrink-0" />
              <span>DNS 查询</span>
            </button>
          </div>

          <!-- Active Profile Summary (local mode) -->
          <template v-if="!isRemoteMode">
            <div v-if="activeProfile" class="pt-2 border-t border-border/70 space-y-2">
              <div class="flex items-center justify-between gap-2 text-[12px]">
                <span class="font-medium text-ink truncate">{{ activeProfile.name }}</span>
                <span class="text-[11px] text-muted tabular-nums shrink-0">
                  {{ new Date(activeProfile.updatedAt).toLocaleDateString('zh-CN') }} 更新
                </span>
              </div>
              <template v-if="activeProfile.userinfo && activeProfile.userinfo.total > 0">
                <div class="flex items-center justify-between text-[11px] text-muted tabular-nums">
                  <span>
                    已用
                    {{
                      formatBytes(activeProfile.userinfo.upload + activeProfile.userinfo.download)
                    }}
                    / {{ formatBytes(activeProfile.userinfo.total) }}
                  </span>
                  <span>{{ usagePercent }}%</span>
                </div>
                <div class="h-1.5 bg-subtle rounded-full overflow-hidden">
                  <div
                    class="h-full bg-accent rounded-full transition-all"
                    :style="{ width: `${usagePercent}%` }"
                  />
                </div>
              </template>
            </div>
            <div
              v-else
              class="pt-2 border-t border-border/70 flex items-center justify-between gap-2"
            >
              <span class="text-[12px] text-muted">尚未启用任何订阅配置</span>
              <button
                type="button"
                class="h-7 inline-flex items-center gap-1 px-2.5 rounded-lg bg-accent-soft text-accent text-[12px] font-medium cursor-pointer whitespace-nowrap"
                @click="activeTab = 'profiles'"
              >
                <FileCode2 class="w-3.5 h-3.5" />
                <span>导入订阅</span>
              </button>
            </div>
          </template>
        </div>

        <!-- Proxy Groups Quick Overview -->
        <div class="bg-surface border border-border rounded-2xl p-4 space-y-3">
          <div class="flex items-center justify-between gap-2">
            <h2 class="text-[14px] font-semibold text-ink">策略组快览</h2>
            <button
              type="button"
              class="text-[12px] text-accent hover:underline cursor-pointer whitespace-nowrap"
              @click="activeTab = 'proxies'"
            >
              查看全部 ({{ displayProxyGroups.length }})
            </button>
          </div>

          <div
            v-if="!coreStatus.running || previewGroups.length === 0"
            class="py-8 text-center space-y-2.5"
          >
            <Globe class="w-7 h-7 text-muted/60 mx-auto" />
            <p class="text-[12px] text-muted">
              {{
                coreStatus.running
                  ? '暂无可用策略组，请先导入订阅配置'
                  : '启动或连接内核后即可快速查看策略组状态'
              }}
            </p>
            <button
              type="button"
              class="h-8 px-3 rounded-xl bg-accent-soft text-accent text-[12px] font-medium cursor-pointer"
              @click="activeTab = coreStatus.running && !isRemoteMode ? 'profiles' : 'settings'"
            >
              {{ coreStatus.running && !isRemoteMode ? '前往导入订阅' : '前往设置' }}
            </button>
          </div>

          <div v-else class="space-y-2">
            <button
              v-for="group in previewGroups"
              :key="group.name"
              type="button"
              class="w-full flex items-center justify-between gap-3 px-3 py-2.5 rounded-xl bg-canvas border border-border/80 hover:border-accent/50 transition-colors cursor-pointer text-left"
              @click="navigateToProxyGroup(group.name)"
            >
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <span class="text-[13px] font-medium text-ink truncate">{{ group.name }}</span>
                  <span class="px-1.5 py-0.5 rounded bg-subtle text-[10px] text-muted shrink-0">
                    {{ group.count }}
                  </span>
                  <span
                    v-if="group.isActive"
                    class="px-1.5 py-0.5 rounded-full bg-fast/15 text-fast text-[10px] font-medium shrink-0"
                  >
                    生效中
                  </span>
                </div>
                <TextWithFlags
                  :text="group.now"
                  class="text-[11px] truncate mt-0.5"
                  :class="group.isActive ? 'text-accent font-medium' : 'text-muted'"
                />
              </div>
              <span
                v-if="group.isActive"
                class="text-[12px] font-mono tabular-nums font-medium shrink-0"
                :class="delayClass(group.delay)"
              >
                {{ formatDelay(group.delay) }}
              </span>
            </button>
          </div>
        </div>
      </section>
    </div>

    <!-- DNS Lookup Modal -->
    <Transition name="wisp-modal">
      <div
        v-if="showDnsModal"
        class="fixed inset-0 bg-black/45 backdrop-blur-xs flex items-center justify-center p-4 z-50"
        @click.self="showDnsModal = false"
      >
        <div
          class="wisp-modal-panel bg-surface border border-border rounded-2xl w-full max-w-lg p-5 space-y-3.5 shadow-xl max-h-[85dvh] overflow-y-auto"
        >
          <div class="flex items-center justify-between gap-2">
            <h3 class="text-[15px] font-semibold text-ink">Mihomo DNS 解析查询</h3>
            <button
              type="button"
              class="w-7 h-7 rounded-lg inline-flex items-center justify-center text-muted hover:text-ink hover:bg-subtle cursor-pointer"
              @click="showDnsModal = false"
            >
              <X class="w-4 h-4" />
            </button>
          </div>

          <form class="flex flex-col sm:flex-row gap-2" @submit.prevent="handleDnsQuery">
            <input
              v-model="dnsDomain"
              type="text"
              placeholder="例如：www.google.com"
              class="flex-1 h-9 px-3 text-[13px] font-mono bg-canvas border border-border rounded-xl text-ink placeholder:text-muted focus:outline-none focus:border-accent"
            />
            <div class="flex gap-2">
              <select
                v-model="dnsType"
                class="h-9 px-2.5 text-[12px] font-mono bg-canvas border border-border rounded-xl text-ink focus:outline-none focus:border-accent"
              >
                <option value="A">A</option>
                <option value="AAAA">AAAA</option>
                <option value="CNAME">CNAME</option>
                <option value="TXT">TXT</option>
              </select>
              <button
                type="submit"
                :disabled="dnsLoading"
                class="h-9 px-4 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover disabled:opacity-50 cursor-pointer whitespace-nowrap"
              >
                {{ dnsLoading ? '查询中...' : '查询' }}
              </button>
            </div>
          </form>

          <p v-if="dnsError" class="text-[12px] text-danger">{{ dnsError }}</p>

          <div v-if="dnsResult" class="space-y-2 pt-1">
            <div class="flex items-center justify-between text-[11px] text-muted">
              <span>状态码：{{ dnsResult.Status }}</span>
              <span>{{ dnsResult.Answer?.length ?? 0 }} 条记录</span>
            </div>

            <div
              v-if="!dnsResult.Answer || dnsResult.Answer.length === 0"
              class="p-3 rounded-xl bg-canvas border border-border text-[12px] text-muted text-center"
            >
              无解析记录（{{ dnsResult.Comment || 'NOERROR' }}）
            </div>
            <div v-else class="rounded-xl border border-border bg-canvas divide-y divide-border/70">
              <div
                v-for="(ans, idx) in dnsResult.Answer"
                :key="idx"
                class="px-3 py-2 flex items-center justify-between gap-3 text-[12px]"
              >
                <div class="min-w-0 flex-1">
                  <div class="font-mono text-ink break-all">{{ ans.data }}</div>
                  <div class="text-[11px] text-muted truncate">{{ ans.name }}</div>
                </div>
                <span class="text-[11px] font-mono tabular-nums text-muted shrink-0">
                  TTL {{ ans.TTL }}s
                </span>
              </div>
            </div>
          </div>
        </div>
      </div>
    </Transition>
  </div>
</template>
