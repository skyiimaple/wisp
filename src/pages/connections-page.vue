<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import {
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  Copy,
  Pause,
  Play,
  Search,
  Trash2,
  X,
} from 'lucide-vue-next';
import { CONNECTION_ROW_HEIGHT_PX, SEARCH_DEBOUNCE_MS } from '@/constants/storage';
import { useDebouncedRef } from '@/hooks/useDebouncedRef';
import { useVirtualWindow } from '@/hooks/useVirtualWindow';
import { useWisp } from '@/store/useWisp';
import {
  formatBytes,
  formatSafeDateTime,
  formatSafeTime,
  formatSpeed,
} from '@/utils/profile-utils';
import type { IClosedConnection, IMihomoConnection, ITrafficTick } from '@/types';

type NetworkFilter = 'ALL' | 'tcp' | 'udp';
type StatusTab = 'active' | 'closed' | 'all';
type SortField = 'time' | 'total' | 'download' | 'upload' | 'host';

type DisplayConnection = (IMihomoConnection | IClosedConnection) & {
  isClosed: boolean;
  closedAt?: number;
};

const MAX_CLOSED_HISTORY = 300;

const { activeBackend, isCommandPaletteOpen, coreStatus, getClient, showToast } = useWisp();

const tick = ref<ITrafficTick>({ up: 0, down: 0 });
const connections = ref<IMihomoConnection[]>([]);
const closedConnections = ref<IClosedConnection[]>([]);
const downloadTotal = ref(0);
const uploadTotal = ref(0);
const statusTab = ref<StatusTab>('active');
const searchQuery = ref('');
const debouncedSearchQuery = useDebouncedRef(searchQuery, SEARCH_DEBOUNCE_MS);
const networkFilter = ref<NetworkFilter>('ALL');
const isPaused = ref(false);
const sortField = ref<SortField>('time');
const isSortDesc = ref(true);
const inspectedConn = ref<DisplayConnection | null>(null);

let previousActiveMap = new Map<string, IMihomoConnection>();
let stopTraffic: (() => void) | null = null;
let stopConnections: (() => void) | null = null;

function connectStreams() {
  disconnectStreams();
  const client = getClient();
  if (!client) {
    tick.value = { up: 0, down: 0 };
    connections.value = [];
    previousActiveMap.clear();
    return;
  }

  stopTraffic = client.connectTraffic((nextTick) => {
    if (!isPaused.value) {
      tick.value = nextTick;
    }
  });
  stopConnections = client.connectConnections((snapshot) => {
    if (isPaused.value) return;
    downloadTotal.value = snapshot.downloadTotal ?? 0;
    uploadTotal.value = snapshot.uploadTotal ?? 0;

    const incoming = snapshot.connections ?? [];
    const incomingIds = new Set(incoming.map((c) => c.id));
    const newlyClosed: IClosedConnection[] = [];
    const now = Date.now();

    for (const [id, prevConn] of previousActiveMap.entries()) {
      if (!incomingIds.has(id)) {
        newlyClosed.push({ ...prevConn, closedAt: now });
      }
    }

    if (newlyClosed.length > 0) {
      closedConnections.value = [...newlyClosed, ...closedConnections.value].slice(
        0,
        MAX_CLOSED_HISTORY,
      );
    }

    previousActiveMap = new Map(incoming.map((c) => [c.id, c]));
    connections.value = incoming;
  });
}

function disconnectStreams() {
  stopTraffic?.();
  stopTraffic = null;
  stopConnections?.();
  stopConnections = null;
}

onMounted(() => {
  connectStreams();
  window.addEventListener('keydown', handleModalEscape);
});

watch(
  () => [coreStatus.value.running, coreStatus.value.port, activeBackend.value?.id] as const,
  ([, , nextBackendId], [, , prevBackendId]) => {
    if (nextBackendId !== prevBackendId) {
      connections.value = [];
      closedConnections.value = [];
      downloadTotal.value = 0;
      uploadTotal.value = 0;
      inspectedConn.value = null;
      previousActiveMap.clear();
    }
    connectStreams();
  },
);

onUnmounted(() => {
  // 离开连接页或关闭窗口时立即断开 WebSocket，确保后台零轮询开销
  disconnectStreams();
  window.removeEventListener('keydown', handleModalEscape);
});

function handleModalEscape(event: KeyboardEvent) {
  if (isCommandPaletteOpen.value) return;
  if (event.key === 'Escape' && inspectedConn.value) {
    inspectedConn.value = null;
  }
}

function connectionTarget(conn: IMihomoConnection): string {
  const host = conn.metadata?.host || conn.metadata?.destinationIP || '未知目标';
  const port = conn.metadata?.destinationPort ? `:${conn.metadata.destinationPort}` : '';
  return `${host}${port}`;
}

function safeChains(conn: IMihomoConnection): string[] {
  return Array.isArray(conn.chains) ? conn.chains : [];
}

function processName(path?: string): string | null {
  if (!path) return null;
  const parts = path.split(/[/\\]/);
  return parts[parts.length - 1] || null;
}

const combinedList = computed<DisplayConnection[]>(() => {
  const active: DisplayConnection[] = connections.value.map((c) => ({
    ...c,
    isClosed: false,
  }));
  const closed: DisplayConnection[] = closedConnections.value.map((c) => ({
    ...c,
    isClosed: true,
  }));

  if (statusTab.value === 'active') return active;
  if (statusTab.value === 'closed') return closed;
  return [...active, ...closed];
});

const filteredConnections = computed(() => {
  const q = debouncedSearchQuery.value.trim().toLowerCase();
  const list = combinedList.value.filter((conn) => {
    if (networkFilter.value !== 'ALL') {
      const net = (conn.metadata?.network || '').toLowerCase();
      if (net !== networkFilter.value) return false;
    }
    if (!q) return true;
    const host = (conn.metadata?.host || conn.metadata?.destinationIP || '').toLowerCase();
    const chain = safeChains(conn).join(' ').toLowerCase();
    const rule = `${conn.rule || ''} ${conn.rulePayload || ''}`.toLowerCase();
    const proc = (conn.metadata?.processPath || '').toLowerCase();
    return host.includes(q) || chain.includes(q) || rule.includes(q) || proc.includes(q);
  });

  const factor = isSortDesc.value ? -1 : 1;
  return [...list].sort((a, b) => {
    if (sortField.value === 'total') {
      return (a.download + a.upload - (b.download + b.upload)) * factor;
    }
    if (sortField.value === 'download') {
      return (a.download - b.download) * factor;
    }
    if (sortField.value === 'upload') {
      return (a.upload - b.upload) * factor;
    }
    if (sortField.value === 'host') {
      return connectionTarget(a).localeCompare(connectionTarget(b)) * (isSortDesc.value ? 1 : -1);
    }
    const ta = new Date(a.start).getTime() || 0;
    const tb = new Date(b.start).getTime() || 0;
    return (ta - tb) * factor;
  });
});

const isDesktopList = ref(true);
const connectionRowHeight = computed(() => (isDesktopList.value ? CONNECTION_ROW_HEIGHT_PX : 168));
const {
  onScroll: onConnectionScroll,
  start: connectionStart,
  end: connectionEnd,
  topSpacer: connectionTopSpacer,
  bottomSpacer: connectionBottomSpacer,
} = useVirtualWindow(
  computed(() => filteredConnections.value.length),
  connectionRowHeight,
);

const desktopMedia = window.matchMedia('(min-width: 768px)');
function syncDesktopList(): void {
  isDesktopList.value = desktopMedia.matches;
}
onMounted(() => {
  syncDesktopList();
  desktopMedia.addEventListener('change', syncDesktopList);
});
onUnmounted(() => {
  desktopMedia.removeEventListener('change', syncDesktopList);
});

async function handleCloseOne(id: string) {
  const client = getClient();
  if (!client) return;
  try {
    await client.closeConnection(id);
    const target = connections.value.find((c) => c.id === id);
    if (target) {
      previousActiveMap.delete(id);
      closedConnections.value = [
        { ...target, closedAt: Date.now() },
        ...closedConnections.value,
      ].slice(0, MAX_CLOSED_HISTORY);
    }
    connections.value = connections.value.filter((c) => c.id !== id);
    if (inspectedConn.value?.id === id) {
      inspectedConn.value = null;
    }
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function handleCloseAll() {
  const client = getClient();
  if (!client) return;
  try {
    await client.closeAllConnections();
    const now = Date.now();
    const archived = connections.value.map((c) => ({ ...c, closedAt: now }));
    if (archived.length > 0) {
      closedConnections.value = [...archived, ...closedConnections.value].slice(
        0,
        MAX_CLOSED_HISTORY,
      );
    }
    previousActiveMap.clear();
    connections.value = [];
    inspectedConn.value = null;
    showToast('已断开全部连接');
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

function clearClosed() {
  closedConnections.value = [];
  if (inspectedConn.value?.isClosed) {
    inspectedConn.value = null;
  }
}

async function copyInspectedJson() {
  if (!inspectedConn.value) return;
  try {
    await navigator.clipboard.writeText(JSON.stringify(inspectedConn.value, null, 2));
    showToast('已复制连接详情 JSON');
  } catch {
    showToast('复制失败', 'error');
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
        <h1 class="text-[15px] font-semibold text-ink tracking-tight whitespace-nowrap">连接</h1>
        <div class="bg-subtle p-0.5 rounded-xl inline-flex items-center gap-0.5 shrink-0">
          <button
            type="button"
            class="h-7 px-2 rounded-lg text-[11px] font-medium transition-colors cursor-pointer whitespace-nowrap"
            :class="
              statusTab === 'active'
                ? 'bg-surface text-accent shadow-xs'
                : 'text-muted hover:text-ink'
            "
            @click="statusTab = 'active'"
          >
            活跃 ({{ connections.length }})
          </button>
          <button
            type="button"
            class="h-7 px-2 rounded-lg text-[11px] font-medium transition-colors cursor-pointer whitespace-nowrap"
            :class="
              statusTab === 'closed'
                ? 'bg-surface text-accent shadow-xs'
                : 'text-muted hover:text-ink'
            "
            @click="statusTab = 'closed'"
          >
            已关闭 ({{ closedConnections.length }})
          </button>
          <button
            type="button"
            class="hidden sm:inline-flex items-center h-7 px-2 rounded-lg text-[11px] font-medium transition-colors cursor-pointer whitespace-nowrap"
            :class="
              statusTab === 'all' ? 'bg-surface text-accent shadow-xs' : 'text-muted hover:text-ink'
            "
            @click="statusTab = 'all'"
          >
            全部 ({{ connections.length + closedConnections.length }})
          </button>
        </div>
      </div>

      <div class="flex items-center gap-1.5 shrink-0">
        <div
          class="hidden lg:flex h-8 items-center gap-2.5 px-3 rounded-xl bg-canvas border border-border text-[12px] font-mono tabular-nums whitespace-nowrap"
        >
          <span class="inline-flex items-center gap-1 text-accent">
            <ArrowDown class="w-3.5 h-3.5" />
            {{ formatSpeed(tick.down) }}
          </span>
          <span class="inline-flex items-center gap-1 text-muted">
            <ArrowUp class="w-3.5 h-3.5" />
            {{ formatSpeed(tick.up) }}
          </span>
        </div>

        <button
          type="button"
          :disabled="!coreStatus.running"
          class="h-8 inline-flex items-center gap-1 px-2.5 rounded-xl border border-border bg-surface text-[12px] font-medium text-ink hover:bg-subtle disabled:opacity-40 cursor-pointer whitespace-nowrap shrink-0"
          @click="isPaused = !isPaused"
        >
          <component :is="isPaused ? Play : Pause" class="w-3.5 h-3.5 shrink-0" />
          <span class="hidden sm:inline">{{ isPaused ? '继续' : '暂停' }}</span>
        </button>

        <button
          v-if="statusTab === 'closed' && closedConnections.length > 0"
          type="button"
          class="h-8 inline-flex items-center gap-1 px-2.5 rounded-xl border border-border bg-surface text-[12px] font-medium text-muted hover:text-ink hover:bg-subtle cursor-pointer whitespace-nowrap shrink-0"
          @click="clearClosed"
        >
          <Trash2 class="w-3.5 h-3.5" />
          <span>清空</span>
        </button>

        <button
          v-else
          type="button"
          :disabled="!coreStatus.running || connections.length === 0"
          class="h-8 px-2.5 md:px-3 rounded-xl border border-border bg-surface text-[12px] font-medium text-danger hover:bg-danger/10 disabled:opacity-40 cursor-pointer whitespace-nowrap shrink-0"
          @click="handleCloseAll"
        >
          断开全部
        </button>
      </div>
    </header>

    <!-- Subbar: Cumulative Traffic + Protocol Filter + Sort + Search -->
    <div
      class="px-3.5 md:px-5 py-2.5 border-b border-border bg-canvas/80 flex flex-wrap items-center justify-between gap-2"
    >
      <div class="flex items-center gap-2.5">
        <div class="text-[12px] text-muted tabular-nums whitespace-nowrap">
          <span class="hidden sm:inline">累计 </span>
          <span class="font-mono text-ink font-medium">↓{{ formatBytes(downloadTotal) }}</span>
          <span class="mx-1">·</span>
          <span class="font-mono text-ink font-medium">↑{{ formatBytes(uploadTotal) }}</span>
        </div>

        <div class="bg-subtle p-0.5 rounded-lg inline-flex items-center gap-0.5">
          <button
            v-for="item in ['ALL', 'tcp', 'udp'] as const"
            :key="item"
            type="button"
            class="px-2 py-0.5 rounded-md text-[11px] font-medium uppercase cursor-pointer transition-colors"
            :class="
              networkFilter === item
                ? 'bg-surface text-accent shadow-xs'
                : 'text-muted hover:text-ink'
            "
            @click="networkFilter = item"
          >
            {{ item === 'ALL' ? '全部' : item }}
          </button>
        </div>
      </div>

      <div class="flex items-center gap-1.5 w-full sm:w-auto">
        <select
          v-model="sortField"
          class="h-7 px-2 rounded-lg border border-border bg-surface text-[11px] font-medium text-ink focus:outline-none focus:border-accent"
        >
          <option value="time">按时间</option>
          <option value="total">按总流量</option>
          <option value="download">按下载</option>
          <option value="upload">按上传</option>
          <option value="host">按主机</option>
        </select>

        <button
          type="button"
          :title="isSortDesc ? '降序' : '升序'"
          class="w-7 h-7 inline-flex items-center justify-center rounded-lg border border-border bg-surface text-muted hover:text-ink cursor-pointer shrink-0"
          @click="isSortDesc = !isSortDesc"
        >
          <ArrowUpDown class="w-3.5 h-3.5" />
        </button>

        <div class="relative flex-1 sm:flex-initial">
          <Search
            class="w-3.5 h-3.5 text-muted absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none"
          />
          <input
            v-model="searchQuery"
            type="text"
            placeholder="筛选域名、规则或节点..."
            class="h-7 pl-7 pr-2.5 w-full sm:w-48 text-[12px] bg-surface border border-border rounded-lg text-ink placeholder:text-muted focus:outline-none focus:border-accent"
          />
        </div>
      </div>
    </div>

    <div class="flex-1 overflow-y-auto p-3.5 md:p-5" @scroll="onConnectionScroll">
      <div
        v-if="!coreStatus.running && closedConnections.length === 0"
        class="bg-surface border border-border rounded-2xl p-10 text-center text-[13px] text-muted"
      >
        请先启动 Mihomo 内核以查看实时连接。
      </div>
      <div
        v-else-if="filteredConnections.length === 0"
        class="bg-surface border border-border rounded-2xl p-10 text-center text-[13px] text-muted"
      >
        暂无符合条件的连接记录。
      </div>

      <template v-else>
        <!-- Desktop Table -->
        <div class="hidden md:block bg-surface border border-border rounded-2xl overflow-hidden">
          <div class="overflow-x-auto">
            <table class="w-full text-left border-collapse">
              <thead
                class="sticky top-0 bg-subtle/85 backdrop-blur-xs border-b border-border text-[11px] font-medium text-muted"
              >
                <tr>
                  <th class="py-2.5 pl-4 pr-3">目标地址</th>
                  <th class="py-2.5 px-3">规则</th>
                  <th class="py-2.5 px-3">代理链</th>
                  <th class="py-2.5 px-3 text-right">流量 (↓ / ↑)</th>
                  <th class="py-2.5 pl-2 pr-3 w-12"></th>
                </tr>
              </thead>
              <tbody class="divide-y divide-border/70 text-[12px]">
                <tr v-if="connectionTopSpacer > 0">
                  <td colspan="5" :style="{ height: `${connectionTopSpacer}px` }" />
                </tr>
                <tr
                  v-for="conn in filteredConnections.slice(connectionStart, connectionEnd)"
                  :key="`${conn.id}-${conn.isClosed ? 'closed' : 'active'}`"
                  class="h-[44px] hover:bg-canvas/70 transition-colors cursor-pointer"
                  :class="{ 'opacity-70': conn.isClosed }"
                  @click="inspectedConn = conn"
                >
                  <td class="py-2.5 pl-4 pr-3 max-w-[260px]">
                    <div class="flex items-center gap-2 min-w-0">
                      <span
                        v-if="conn.metadata?.network"
                        class="px-1.5 py-0.5 rounded bg-subtle text-[10px] font-mono uppercase text-muted shrink-0"
                      >
                        {{ conn.metadata.network }}
                      </span>
                      <span class="font-mono text-ink truncate" :title="connectionTarget(conn)">
                        {{ connectionTarget(conn) }}
                      </span>
                    </div>
                    <div
                      v-if="processName(conn.metadata?.processPath)"
                      class="text-[11px] text-muted truncate mt-0.5"
                    >
                      {{ processName(conn.metadata?.processPath) }}
                    </div>
                  </td>
                  <td class="py-2.5 px-3 max-w-[170px]">
                    <span
                      class="inline-block max-w-full truncate px-2 py-0.5 rounded-md bg-subtle text-muted text-[11px]"
                    >
                      {{ conn.rule }}{{ conn.rulePayload ? `(${conn.rulePayload})` : '' }}
                    </span>
                  </td>
                  <td class="py-2.5 px-3 max-w-[200px]">
                    <span
                      class="inline-block max-w-full truncate px-2 py-0.5 rounded-full bg-accent-soft text-accent text-[11px] font-medium"
                      :title="safeChains(conn).slice().reverse().join(' → ')"
                    >
                      {{ safeChains(conn).slice().reverse().join(' → ') }}
                    </span>
                  </td>
                  <td
                    class="py-2.5 px-3 text-right font-mono tabular-nums text-muted whitespace-nowrap"
                  >
                    {{ formatBytes(conn.download) }} / {{ formatBytes(conn.upload) }}
                  </td>
                  <td class="py-2.5 pl-2 pr-3 text-right">
                    <span
                      v-if="conn.isClosed"
                      class="px-1.5 py-0.5 rounded bg-subtle text-[10px] text-muted"
                    >
                      已断
                    </span>
                    <button
                      v-else
                      type="button"
                      title="断开此连接"
                      class="p-1.5 rounded-lg text-muted hover:text-danger hover:bg-danger/10 cursor-pointer transition-colors"
                      @click.stop="handleCloseOne(conn.id)"
                    >
                      <X class="w-3.5 h-3.5" />
                    </button>
                  </td>
                </tr>
                <tr v-if="connectionBottomSpacer > 0">
                  <td colspan="5" :style="{ height: `${connectionBottomSpacer}px` }" />
                </tr>
              </tbody>
            </table>
          </div>
        </div>

        <!-- Mobile Stacked Connection Cards -->
        <div class="md:hidden space-y-2.5">
          <div v-if="connectionTopSpacer > 0" :style="{ height: `${connectionTopSpacer}px` }" />
          <div
            v-for="conn in filteredConnections.slice(connectionStart, connectionEnd)"
            :key="`${conn.id}-${conn.isClosed ? 'm-closed' : 'm-active'}`"
            class="h-[168px] overflow-hidden bg-surface border border-border rounded-2xl p-3.5 space-y-2 cursor-pointer"
            :class="{ 'opacity-75': conn.isClosed }"
            @click="inspectedConn = conn"
          >
            <div class="flex items-start justify-between gap-2">
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-1.5">
                  <span
                    v-if="conn.metadata?.network"
                    class="px-1.5 py-0.5 rounded bg-subtle text-[10px] font-mono uppercase text-muted shrink-0"
                  >
                    {{ conn.metadata.network }}
                  </span>
                  <span class="text-[13px] font-mono font-medium text-ink truncate">
                    {{ connectionTarget(conn) }}
                  </span>
                </div>
                <div
                  v-if="processName(conn.metadata?.processPath)"
                  class="text-[11px] text-muted mt-0.5 truncate"
                >
                  {{ processName(conn.metadata?.processPath) }}
                </div>
              </div>

              <span
                v-if="conn.isClosed"
                class="px-2 py-0.5 rounded-full bg-subtle text-[10px] text-muted shrink-0"
              >
                已关闭
              </span>
              <button
                v-else
                type="button"
                class="w-7 h-7 rounded-lg border border-border bg-canvas inline-flex items-center justify-center text-muted hover:text-danger shrink-0 cursor-pointer"
                @click.stop="handleCloseOne(conn.id)"
              >
                <X class="w-3.5 h-3.5" />
              </button>
            </div>

            <div class="flex flex-wrap items-center gap-1.5 text-[11px]">
              <span class="px-2 py-0.5 rounded-md bg-subtle text-muted truncate max-w-full">
                {{ conn.rule }}{{ conn.rulePayload ? `(${conn.rulePayload})` : '' }}
              </span>
              <span
                class="px-2 py-0.5 rounded-full bg-accent-soft text-accent font-medium truncate max-w-full"
              >
                {{ safeChains(conn).slice().reverse().join(' → ') }}
              </span>
            </div>

            <div
              class="flex items-center justify-between text-[11px] font-mono tabular-nums text-muted pt-1 border-t border-border/60"
            >
              <span>↓ {{ formatBytes(conn.download) }} · ↑ {{ formatBytes(conn.upload) }}</span>
              <span>{{ formatSafeTime(conn.start) }}</span>
            </div>
          </div>
          <div
            v-if="connectionBottomSpacer > 0"
            :style="{ height: `${connectionBottomSpacer}px` }"
          />
        </div>
      </template>
    </div>

    <!-- Connection Detail Inspector Modal -->
    <Transition name="wisp-modal">
      <div
        v-if="inspectedConn"
        class="fixed inset-0 bg-black/45 backdrop-blur-xs flex items-center justify-center p-4 z-50"
        @click.self="inspectedConn = null"
      >
        <div
          class="wisp-modal-panel bg-surface border border-border rounded-2xl w-full max-w-lg p-5 space-y-3.5 shadow-xl max-h-[85dvh] overflow-y-auto"
        >
          <div class="flex items-center justify-between gap-2">
            <h3 class="text-[15px] font-semibold text-ink truncate">连接详情</h3>
            <button
              type="button"
              class="w-7 h-7 rounded-lg inline-flex items-center justify-center text-muted hover:text-ink hover:bg-subtle cursor-pointer shrink-0"
              @click="inspectedConn = null"
            >
              <X class="w-4 h-4" />
            </button>
          </div>

          <div
            class="rounded-xl bg-canvas border border-border divide-y divide-border/70 text-[12px]"
          >
            <div class="px-3 py-2 flex justify-between gap-3">
              <span class="text-muted shrink-0">目标主机</span>
              <span class="font-mono text-ink text-right break-all">{{
                connectionTarget(inspectedConn)
              }}</span>
            </div>
            <div
              v-if="inspectedConn.metadata?.destinationIP"
              class="px-3 py-2 flex justify-between gap-3"
            >
              <span class="text-muted shrink-0">目标 IP</span>
              <span class="font-mono text-ink text-right"
                >{{ inspectedConn.metadata.destinationIP }}:{{
                  inspectedConn.metadata.destinationPort || ''
                }}</span
              >
            </div>
            <div
              v-if="inspectedConn.metadata?.sourceIP"
              class="px-3 py-2 flex justify-between gap-3"
            >
              <span class="text-muted shrink-0">来源地址</span>
              <span class="font-mono text-ink text-right"
                >{{ inspectedConn.metadata.sourceIP }}:{{
                  inspectedConn.metadata.sourcePort || ''
                }}</span
              >
            </div>
            <div class="px-3 py-2 flex justify-between gap-3">
              <span class="text-muted shrink-0">传输协议</span>
              <span class="font-mono uppercase text-ink text-right">
                {{ inspectedConn.metadata?.network || '—' }} /
                {{ inspectedConn.metadata?.type || '—' }}
              </span>
            </div>
            <div
              v-if="inspectedConn.metadata?.dnsMode"
              class="px-3 py-2 flex justify-between gap-3"
            >
              <span class="text-muted shrink-0">DNS 模式</span>
              <span class="font-mono text-ink text-right">{{
                inspectedConn.metadata.dnsMode
              }}</span>
            </div>
            <div
              v-if="inspectedConn.metadata?.processPath"
              class="px-3 py-2 flex justify-between gap-3"
            >
              <span class="text-muted shrink-0">进程路径</span>
              <span class="font-mono text-ink text-right break-all">{{
                inspectedConn.metadata.processPath
              }}</span>
            </div>
            <div class="px-3 py-2 flex justify-between gap-3">
              <span class="text-muted shrink-0">匹配规则</span>
              <span class="font-mono text-ink text-right break-all">
                {{ inspectedConn.rule
                }}{{ inspectedConn.rulePayload ? `(${inspectedConn.rulePayload})` : '' }}
              </span>
            </div>
            <div class="px-3 py-2 flex justify-between gap-3">
              <span class="text-muted shrink-0">代理链</span>
              <span class="text-accent font-medium text-right break-all">
                {{ safeChains(inspectedConn).slice().reverse().join(' → ') }}
              </span>
            </div>
            <div class="px-3 py-2 flex justify-between gap-3">
              <span class="text-muted shrink-0">流量统计</span>
              <span class="font-mono tabular-nums text-ink text-right">
                ↓ {{ formatBytes(inspectedConn.download) }} / ↑
                {{ formatBytes(inspectedConn.upload) }}
              </span>
            </div>
            <div class="px-3 py-2 flex justify-between gap-3">
              <span class="text-muted shrink-0">建立时间</span>
              <span class="font-mono tabular-nums text-ink text-right">
                {{ formatSafeDateTime(inspectedConn.start) }}
              </span>
            </div>
          </div>

          <div class="flex justify-end gap-2 pt-1">
            <button
              type="button"
              class="h-8 inline-flex items-center gap-1.5 px-3 rounded-xl border border-border text-[12px] font-medium text-ink hover:bg-subtle cursor-pointer"
              @click="copyInspectedJson"
            >
              <Copy class="w-3.5 h-3.5" />
              <span>复制 JSON</span>
            </button>
            <button
              v-if="!inspectedConn.isClosed"
              type="button"
              class="h-8 px-3.5 rounded-xl bg-danger text-white text-[12px] font-medium hover:opacity-90 cursor-pointer"
              @click="handleCloseOne(inspectedConn.id)"
            >
              断开连接
            </button>
          </div>
        </div>
      </div>
    </Transition>
  </div>
</template>
