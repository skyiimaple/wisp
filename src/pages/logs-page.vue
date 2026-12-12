<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { Copy, Pause, Play, RefreshCw, ScrollText, Search, Trash2 } from 'lucide-vue-next';
import { LOG_ROW_HEIGHT_PX, SEARCH_DEBOUNCE_MS } from '@/constants/storage';
import { useDebouncedRef } from '@/hooks/useDebouncedRef';
import { useVirtualWindow } from '@/hooks/useVirtualWindow';
import { useWisp } from '@/store/useWisp';
import type { IMihomoLogEntry, MihomoLogLevel } from '@/types';

const MAX_LOGS = 500;

const { activeBackend, activeTab, coreStatus, getClient, showToast } = useWisp();

const logs = ref<IMihomoLogEntry[]>([]);
const captureLevel = ref<MihomoLogLevel>('info');
const filterLevel = ref<'all' | MihomoLogLevel>('all');
const searchQuery = ref('');
const debouncedSearchQuery = useDebouncedRef(searchQuery, SEARCH_DEBOUNCE_MS);
const isPaused = ref(false);

let nextId = 1;
let stopLogs: (() => void) | null = null;

function disconnectLogs() {
  stopLogs?.();
  stopLogs = null;
}

function normalizeLevel(raw: string): MihomoLogLevel {
  const lower = raw.toLowerCase();
  if (lower === 'debug' || lower === 'info' || lower === 'warning' || lower === 'error') {
    return lower;
  }
  return 'info';
}

function connectLogStream() {
  disconnectLogs();
  const client = getClient();
  if (!client) return;

  stopLogs = client.connectLogs(captureLevel.value, (incoming) => {
    if (isPaused.value) return;
    const entry: IMihomoLogEntry = {
      id: nextId++,
      time: new Date().toLocaleTimeString('zh-CN', { hour12: false }),
      type: normalizeLevel(incoming.type),
      payload: incoming.payload,
    };
    const next = [entry, ...logs.value];
    if (next.length > MAX_LOGS) {
      next.length = MAX_LOGS;
    }
    logs.value = next;
  });
}

onMounted(() => {
  connectLogStream();
});

watch(
  () =>
    [
      coreStatus.value.running,
      coreStatus.value.port,
      activeBackend.value?.id,
      captureLevel.value,
    ] as const,
  ([, , nextBackendId], [, , prevBackendId]) => {
    if (nextBackendId !== prevBackendId) {
      logs.value = [];
    }
    connectLogStream();
  },
);

onUnmounted(() => {
  disconnectLogs();
});

const filteredLogs = computed(() => {
  const q = debouncedSearchQuery.value.trim().toLowerCase();
  return logs.value.filter((entry) => {
    if (filterLevel.value !== 'all' && entry.type !== filterLevel.value) {
      return false;
    }
    if (!q) return true;
    return entry.payload.toLowerCase().includes(q) || entry.type.includes(q);
  });
});

const {
  onScroll: onLogScroll,
  start: logStart,
  end: logEnd,
  topSpacer: logTopSpacer,
  bottomSpacer: logBottomSpacer,
} = useVirtualWindow(
  computed(() => filteredLogs.value.length),
  LOG_ROW_HEIGHT_PX,
);

function levelBadgeClass(level: MihomoLogLevel): string {
  if (level === 'error') return 'bg-danger/12 text-danger border-danger/30';
  if (level === 'warning') return 'bg-warning/15 text-warning border-warning/30';
  if (level === 'info') return 'bg-accent-soft text-accent border-accent/25';
  return 'bg-subtle text-muted border-border';
}

function clearLogs() {
  logs.value = [];
}

async function copyLogs() {
  if (filteredLogs.value.length === 0) return;
  const text = filteredLogs.value
    .map((entry) => `[${entry.time}] [${entry.type.toUpperCase()}] ${entry.payload}`)
    .join('\n');
  try {
    await navigator.clipboard.writeText(text);
    showToast('已复制当前日志');
  } catch {
    showToast('复制失败，请检查剪贴板权限', 'error');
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
        <h1 class="text-[15px] font-semibold text-ink tracking-tight whitespace-nowrap">日志</h1>
        <span
          class="px-2 py-0.5 rounded-full bg-subtle border border-border text-[11px] text-muted tabular-nums whitespace-nowrap shrink-0"
        >
          {{ filteredLogs.length }} 条
        </span>
      </div>

      <div class="flex items-center gap-1.5 shrink-0">
        <button
          type="button"
          :disabled="!coreStatus.running"
          class="h-8 inline-flex items-center gap-1 px-2.5 rounded-xl border border-border bg-surface text-[12px] font-medium text-ink hover:bg-subtle disabled:opacity-40 cursor-pointer whitespace-nowrap"
          @click="isPaused = !isPaused"
        >
          <component :is="isPaused ? Play : Pause" class="w-3.5 h-3.5 shrink-0" />
          <span>{{ isPaused ? '继续' : '暂停' }}</span>
        </button>

        <button
          type="button"
          :disabled="filteredLogs.length === 0"
          title="复制当前日志"
          class="w-8 h-8 inline-flex items-center justify-center rounded-xl border border-border bg-surface text-muted hover:text-ink hover:bg-subtle disabled:opacity-40 cursor-pointer shrink-0"
          @click="copyLogs"
        >
          <Copy class="w-3.5 h-3.5" />
        </button>

        <button
          type="button"
          :disabled="logs.length === 0"
          title="清空日志"
          class="w-8 h-8 inline-flex items-center justify-center rounded-xl border border-border bg-surface text-muted hover:text-danger hover:bg-danger/10 disabled:opacity-40 cursor-pointer shrink-0"
          @click="clearLogs"
        >
          <Trash2 class="w-3.5 h-3.5" />
        </button>
      </div>
    </header>

    <!-- Subbar: Level Filters & Search -->
    <div
      class="px-3.5 md:px-5 py-2.5 border-b border-border bg-canvas/80 flex flex-wrap items-center justify-between gap-2"
    >
      <div class="flex items-center gap-2 overflow-x-auto max-w-full">
        <div class="bg-subtle p-0.5 rounded-lg inline-flex items-center gap-0.5 shrink-0">
          <button
            v-for="lvl in ['all', 'error', 'warning', 'info', 'debug'] as const"
            :key="lvl"
            type="button"
            class="px-2 py-0.5 rounded-md text-[11px] font-medium uppercase cursor-pointer transition-colors"
            :class="
              filterLevel === lvl ? 'bg-surface text-accent shadow-xs' : 'text-muted hover:text-ink'
            "
            @click="filterLevel = lvl"
          >
            {{ lvl === 'all' ? '全部' : lvl }}
          </button>
        </div>

        <label class="inline-flex items-center gap-1.5 text-[11px] text-muted shrink-0">
          <span class="hidden sm:inline">采集级别</span>
          <select
            v-model="captureLevel"
            class="h-7 px-2 rounded-lg border border-border bg-surface text-[11px] font-medium text-ink focus:outline-none focus:border-accent"
          >
            <option value="debug">debug</option>
            <option value="info">info</option>
            <option value="warning">warning</option>
            <option value="error">error</option>
          </select>
        </label>
      </div>

      <div class="flex items-center gap-1.5 w-full sm:w-auto">
        <div class="relative flex-1 sm:flex-initial">
          <Search
            class="w-3.5 h-3.5 text-muted absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none"
          />
          <input
            v-model="searchQuery"
            type="text"
            placeholder="搜索日志内容..."
            class="h-7 pl-7 pr-2.5 w-full sm:w-52 text-[12px] bg-surface border border-border rounded-lg text-ink placeholder:text-muted focus:outline-none focus:border-accent"
          />
        </div>
        <button
          type="button"
          :disabled="!coreStatus.running"
          title="重新连接日志流"
          class="w-7 h-7 inline-flex items-center justify-center rounded-lg border border-border bg-surface text-muted hover:text-ink hover:bg-subtle disabled:opacity-40 cursor-pointer shrink-0"
          @click="connectLogStream"
        >
          <RefreshCw class="w-3.5 h-3.5" />
        </button>
      </div>
    </div>

    <!-- Log List -->
    <div class="flex-1 overflow-y-auto p-3.5 md:p-5" @scroll="onLogScroll">
      <div
        v-if="!coreStatus.running"
        class="max-w-sm mx-auto mt-8 text-center bg-surface border border-border rounded-2xl p-6 space-y-3"
      >
        <ScrollText class="w-8 h-8 text-muted mx-auto" />
        <h2 class="text-[15px] font-semibold text-ink">Mihomo 内核未启动</h2>
        <p class="text-[12px] text-muted leading-relaxed">
          启动内核后即可实时查看分流匹配、节点握手与系统诊断日志。
        </p>
        <button
          type="button"
          class="h-8 px-4 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover cursor-pointer"
          @click="activeTab = 'settings'"
        >
          前往设置
        </button>
      </div>

      <div
        v-else-if="filteredLogs.length === 0"
        class="bg-surface border border-border rounded-2xl p-10 text-center text-[13px] text-muted"
      >
        {{ logs.length === 0 ? '正在等待实时日志输出...' : '当前筛选条件下暂无日志' }}
      </div>

      <div
        v-else
        class="bg-surface border border-border rounded-2xl overflow-hidden divide-y divide-border/70"
      >
        <div v-if="logTopSpacer > 0" :style="{ height: `${logTopSpacer}px` }" />
        <div
          v-for="entry in filteredLogs.slice(logStart, logEnd)"
          :key="entry.id"
          class="h-[52px] overflow-hidden px-3.5 py-2.5 flex flex-col sm:flex-row sm:items-start gap-1.5 sm:gap-3 hover:bg-canvas/60 transition-colors"
        >
          <div class="flex items-center gap-2 shrink-0">
            <span class="text-[11px] font-mono tabular-nums text-muted">{{ entry.time }}</span>
            <span
              class="px-1.5 py-0.5 rounded border text-[10px] font-mono uppercase font-medium leading-none"
              :class="levelBadgeClass(entry.type)"
            >
              {{ entry.type }}
            </span>
          </div>
          <p
            class="text-[12px] font-mono text-ink break-all leading-relaxed select-text line-clamp-2"
          >
            {{ entry.payload }}
          </p>
        </div>
        <div v-if="logBottomSpacer > 0" :style="{ height: `${logBottomSpacer}px` }" />
      </div>
    </div>
  </div>
</template>
