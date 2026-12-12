<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue';
import {
  ArrowUpDown,
  Check,
  ChevronDown,
  ChevronsUpDown,
  Eye,
  EyeOff,
  Gauge,
  LayoutGrid,
  Package,
  RefreshCw,
  RotateCw,
  Search,
  Zap,
} from 'lucide-vue-next';
import { SEARCH_DEBOUNCE_MS } from '@/constants/storage';
import { useDebouncedRef } from '@/hooks/useDebouncedRef';
import { useWisp } from '@/store/useWisp';
import {
  formatBytes,
  formatDelay,
  formatExpireDate,
  getDelayTone,
  normalizeProviderSubInfo,
  resolveProxyChain,
} from '@/utils/profile-utils';

type SortMode = 'default' | 'delay' | 'name';
type ProxySubView = 'groups' | 'providers';

const COMPACT_STORAGE_KEY = 'wisp:proxy-compact';

const REGION_MATCHERS = [
  { id: 'HK', label: '香港', regex: /香港|港|hk|hong\s*kong|🇭🇰/i },
  { id: 'TW', label: '台湾', regex: /台湾|台|tw|taiwan|🇹🇼/i },
  { id: 'JP', label: '日本', regex: /日本|日|jp|japan|tokyo|osaka|🇯🇵/i },
  { id: 'SG', label: '新加坡', regex: /新加坡|狮城|坡|sg|singapore|🇸🇬/i },
  { id: 'US', label: '美国', regex: /美国|美|us|united\s*states|america|🇺🇸/i },
  { id: 'EU', label: '欧洲', regex: /欧洲|英国|德国|法国|荷兰|uk|gb|de|fr|nl|europe|🇬🇧|🇩🇪|🇫🇷|🇳🇱/i },
] as const;

function loadCompactMode(): boolean {
  try {
    return typeof localStorage !== 'undefined' && localStorage.getItem(COMPACT_STORAGE_KEY) === '1';
  } catch {
    return false;
  }
}

const {
  activeBackend,
  activeTab,
  focusedProxyGroup,
  coreStatus,
  currentActiveNode,
  proxies,
  proxyGroups,
  proxyProviders,
  isProvidersLoading,
  nodeTimeouts,
  isLoading,
  refreshProxies,
  refreshProxyProviders,
  updateProxyProvider,
  updateAllProxyProviders,
  healthcheckProxyProvider,
  selectNode,
  testGroupLatency,
  testNodeLatency,
  restartCore,
  showToast,
} = useWisp();

const subView = ref<ProxySubView>('groups');
const searchQuery = ref('');
const debouncedSearchQuery = useDebouncedRef(searchQuery, SEARCH_DEBOUNCE_MS);
const selectedRegion = ref<string>('ALL');
const sortMode = ref<SortMode>('default');
const shouldHideTimeout = ref(false);
const isCompactMode = ref(loadCompactMode());
const expandedGroups = ref<Record<string, boolean>>({});
const expandedProviders = ref<Record<string, boolean>>({});
const highlightedGroup = ref<string | null>(null);
const testingGroups = ref<Record<string, boolean>>({});
const testingProviders = ref<Record<string, boolean>>({});
const updatingProviders = ref<Record<string, boolean>>({});
const isTestingAll = ref(false);
const testingNode = ref<string | null>(null);

const groupRefs = new Map<string, HTMLElement>();
let highlightTimer: ReturnType<typeof setTimeout> | null = null;

function setGroupRef(name: string, el: unknown) {
  if (el instanceof HTMLElement) {
    groupRefs.set(name, el);
  } else {
    groupRefs.delete(name);
  }
}

function toggleCompactMode() {
  isCompactMode.value = !isCompactMode.value;
  try {
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(COMPACT_STORAGE_KEY, isCompactMode.value ? '1' : '0');
    }
  } catch {
    // Ignore storage errors
  }
}

const PROTOCOL_LABELS: Record<string, string> = {
  Selector: '策略组',
  URLTest: '自动测速',
  Fallback: '故障转移',
  LoadBalance: '负载均衡',
  Direct: '直连',
  Reject: '拦截',
  Shadowsocks: 'SS',
  ShadowsocksR: 'SSR',
  Hysteria2: 'HY2',
  WireGuard: 'WG',
};

function formatProtocol(type: string): string {
  return PROTOCOL_LABELS[type] ?? type;
}

onMounted(() => {
  if (coreStatus.value.running) {
    void refreshProxyProviders();
  }
});

onUnmounted(() => {
  if (highlightTimer) clearTimeout(highlightTimer);
});

watch(
  () => [coreStatus.value.running, activeBackend.value?.id] as const,
  ([running], [, prevBackendId]) => {
    if (activeBackend.value?.id !== prevBackendId) {
      expandedGroups.value = {};
      selectedRegion.value = 'ALL';
    }
    if (running) {
      void refreshProxyProviders();
    }
  },
);

watch(subView, (view) => {
  if (view === 'providers' && coreStatus.value.running) {
    void refreshProxyProviders();
  }
});

watch(
  focusedProxyGroup,
  async (target) => {
    if (!target) return;
    subView.value = 'groups';
    expandedGroups.value = {
      ...expandedGroups.value,
      [target]: true,
    };
    highlightedGroup.value = target;
    focusedProxyGroup.value = null;
    await nextTick();
    groupRefs.get(target)?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    if (highlightTimer) clearTimeout(highlightTimer);
    highlightTimer = setTimeout(() => {
      highlightedGroup.value = null;
    }, 1800);
  },
  { immediate: true },
);

watch(
  proxyGroups,
  (groups) => {
    if (groups.length === 0) return;
    const next = { ...expandedGroups.value };
    let changed = false;
    const hasAnyExpanded = groups.some((g) => next[g.name] !== undefined);
    groups.forEach((group, idx) => {
      if (next[group.name] === undefined) {
        next[group.name] = !hasAnyExpanded && idx < 2;
        changed = true;
      }
    });
    if (changed) {
      expandedGroups.value = next;
    }
  },
  { immediate: true },
);

function getNodeDelay(name: string): number | undefined {
  if (nodeTimeouts.value[name]) return -1;
  const info = proxies.value[name];
  const history = info?.history;
  return history && history.length > 0 ? history[history.length - 1].delay : undefined;
}

const availableRegions = computed(() => {
  const allNodeNames = new Set<string>();
  for (const group of proxyGroups.value) {
    for (const name of group.all ?? []) {
      allNodeNames.add(name);
    }
  }
  return REGION_MATCHERS.filter((region) => {
    for (const name of allNodeNames) {
      if (region.regex.test(name)) return true;
    }
    return false;
  });
});

watch(availableRegions, (regions) => {
  if (selectedRegion.value !== 'ALL' && !regions.some((r) => r.id === selectedRegion.value)) {
    selectedRegion.value = 'ALL';
  }
});

const providerList = computed(() => {
  const q = debouncedSearchQuery.value.trim().toLowerCase();
  return Object.values(proxyProviders.value)
    .filter((provider) => {
      if (!q) return true;
      const inName = provider.name.toLowerCase().includes(q);
      const inNodes = provider.proxies?.some((n) => n.name.toLowerCase().includes(q));
      return inName || Boolean(inNodes);
    })
    .sort((a, b) => {
      const aExternal = a.vehicleType !== 'Compatible' ? 0 : 1;
      const bExternal = b.vehicleType !== 'Compatible' ? 0 : 1;
      if (aExternal !== bExternal) return aExternal - bExternal;
      return a.name.localeCompare(b.name, 'zh-CN');
    });
});

const externalProviderCount = computed(
  () => Object.values(proxyProviders.value).filter((p) => p.vehicleType !== 'Compatible').length,
);

const activeChainSet = computed(() => {
  const active = currentActiveNode.value;
  if (active.mode === 'direct' || !active.groupName) return new Set<string>();
  return new Set([active.groupName, ...active.chain]);
});

const groupCards = computed(() => {
  const q = debouncedSearchQuery.value.trim().toLowerCase();
  const activeRegionMatcher =
    selectedRegion.value === 'ALL'
      ? null
      : (REGION_MATCHERS.find((r) => r.id === selectedRegion.value) ?? null);

  return proxyGroups.value
    .map((group) => {
      const allNames = group.all ?? [];
      const allDots = allNames.slice(0, 24).map((name) => getNodeDelay(name));
      const chain = resolveProxyChain(proxies.value, group.name);
      const isActiveGroup = activeChainSet.value.has(group.name);

      let nodes = allNames.map((name) => {
        const info = proxies.value[name];
        const delay = getNodeDelay(name);
        const isSelected = group.now === name;
        return {
          name,
          type: formatProtocol(info?.type ?? '未知'),
          delay,
          isSelected,
          isActiveSelection: isActiveGroup && isSelected,
        };
      });

      if (q) {
        const groupMatches = group.name.toLowerCase().includes(q);
        if (!groupMatches) {
          nodes = nodes.filter((n) => n.name.toLowerCase().includes(q));
        }
      }

      if (activeRegionMatcher) {
        nodes = nodes.filter((n) => activeRegionMatcher.regex.test(n.name));
      }

      if (shouldHideTimeout.value) {
        nodes = nodes.filter((n) => n.delay !== -1 || n.isSelected);
      }

      if (sortMode.value === 'delay') {
        nodes = [...nodes].sort((a, b) => {
          const da = a.delay && a.delay > 0 ? a.delay : Number.MAX_SAFE_INTEGER;
          const db = b.delay && b.delay > 0 ? b.delay : Number.MAX_SAFE_INTEGER;
          return da - db;
        });
      } else if (sortMode.value === 'name') {
        nodes = [...nodes].sort((a, b) => a.name.localeCompare(b.name, 'zh-CN'));
      }

      return {
        group,
        isActiveGroup,
        chainLabel: chain.join(' → '),
        nodes,
        totalCount: allNames.length,
        dots: allDots,
      };
    })
    .filter((item) => {
      if (activeRegionMatcher && item.nodes.length === 0) return false;
      if (q && item.nodes.length === 0 && !item.group.name.toLowerCase().includes(q)) return false;
      return true;
    });
});

const allExpanded = computed(() => {
  if (groupCards.value.length === 0) return false;
  return groupCards.value.every((item) => Boolean(expandedGroups.value[item.group.name]));
});

function isGroupExpanded(name: string): boolean {
  if (debouncedSearchQuery.value.trim() || selectedRegion.value !== 'ALL') return true;
  return Boolean(expandedGroups.value[name]);
}

function toggleGroup(name: string) {
  expandedGroups.value = {
    ...expandedGroups.value,
    [name]: !expandedGroups.value[name],
  };
}

function toggleProvider(name: string) {
  expandedProviders.value = {
    ...expandedProviders.value,
    [name]: !expandedProviders.value[name],
  };
}

function toggleAllGroups() {
  const target = !allExpanded.value;
  const next: Record<string, boolean> = { ...expandedGroups.value };
  for (const item of groupCards.value) {
    next[item.group.name] = target;
  }
  expandedGroups.value = next;
}

function cycleSortMode() {
  const order: SortMode[] = ['default', 'delay', 'name'];
  const idx = order.indexOf(sortMode.value);
  sortMode.value = order[(idx + 1) % order.length];
}

const sortLabel = computed(() => {
  if (sortMode.value === 'delay') return '按延迟';
  if (sortMode.value === 'name') return '按名称';
  return '默认';
});

const DELAY_TEXT_CLASSES = {
  fast: 'text-fast',
  warning: 'text-warning',
  danger: 'text-danger',
  muted: 'text-muted/65',
} as const;

const DELAY_DOT_CLASSES = {
  fast: 'bg-fast',
  warning: 'bg-warning',
  danger: 'bg-danger',
  muted: 'bg-border-strong',
} as const;

function delayClass(ms?: number): string {
  return DELAY_TEXT_CLASSES[getDelayTone(ms)];
}

function dotClass(ms?: number): string {
  return DELAY_DOT_CLASSES[getDelayTone(ms)];
}

async function handleTestGroup(groupName: string) {
  if (testingGroups.value[groupName]) return;
  testingGroups.value = { ...testingGroups.value, [groupName]: true };
  try {
    await testGroupLatency(groupName);
  } finally {
    testingGroups.value = { ...testingGroups.value, [groupName]: false };
  }
}

async function handleTestAllGroups() {
  if (isTestingAll.value || proxyGroups.value.length === 0) return;
  isTestingAll.value = true;
  try {
    for (const group of proxyGroups.value) {
      if (group.name === 'GLOBAL') continue;
      testingGroups.value = { ...testingGroups.value, [group.name]: true };
      try {
        await testGroupLatency(group.name);
      } finally {
        testingGroups.value = { ...testingGroups.value, [group.name]: false };
      }
    }
  } finally {
    isTestingAll.value = false;
  }
}

async function handleTestNode(name: string) {
  if (testingNode.value) return;
  testingNode.value = name;
  try {
    await testNodeLatency(name);
  } finally {
    testingNode.value = null;
  }
}

async function handleSelectNode(groupName: string, groupType: string, nodeName: string) {
  if (groupType !== 'Selector') {
    showToast(`「${groupName}」为自动选点分组，无法手动切换节点`);
    return;
  }
  await selectNode(groupName, nodeName);
  const activeGroup = currentActiveNode.value.groupName;
  if (activeGroup && !activeChainSet.value.has(groupName) && groupName !== activeGroup) {
    showToast(`已记住「${groupName}」→「${nodeName}」（当前生效分组为「${activeGroup}」）`);
  }
}

async function handleUpdateProvider(name: string) {
  if (updatingProviders.value[name]) return;
  updatingProviders.value = { ...updatingProviders.value, [name]: true };
  try {
    await updateProxyProvider(name);
  } finally {
    updatingProviders.value = { ...updatingProviders.value, [name]: false };
  }
}

async function handleHealthcheckProvider(name: string) {
  if (testingProviders.value[name]) return;
  testingProviders.value = { ...testingProviders.value, [name]: true };
  try {
    await healthcheckProxyProvider(name);
  } finally {
    testingProviders.value = { ...testingProviders.value, [name]: false };
  }
}
</script>

<template>
  <div class="h-full flex flex-col">
    <!-- Translucent Sticky Header -->
    <header
      class="h-[54px] shrink-0 px-3.5 md:px-5 border-b border-border bg-surface/85 backdrop-blur-md flex items-center justify-between gap-2"
    >
      <div class="flex items-center gap-2.5 min-w-0">
        <h1 class="text-[15px] font-semibold text-ink tracking-tight whitespace-nowrap">节点</h1>
        <div
          v-if="coreStatus.running"
          class="bg-subtle p-0.5 rounded-xl inline-flex items-center gap-0.5 shrink-0"
        >
          <button
            type="button"
            class="h-7 px-2.5 rounded-lg text-[11px] font-medium transition-colors cursor-pointer whitespace-nowrap"
            :class="
              subView === 'groups'
                ? 'bg-surface text-accent shadow-xs'
                : 'text-muted hover:text-ink'
            "
            @click="subView = 'groups'"
          >
            策略组 ({{ proxyGroups.length }})
          </button>
          <button
            type="button"
            class="h-7 px-2.5 rounded-lg text-[11px] font-medium transition-colors cursor-pointer whitespace-nowrap"
            :class="
              subView === 'providers'
                ? 'bg-surface text-accent shadow-xs'
                : 'text-muted hover:text-ink'
            "
            @click="subView = 'providers'"
          >
            代理集合 ({{ externalProviderCount }})
          </button>
        </div>
      </div>

      <div v-if="coreStatus.running" class="flex items-center gap-1.5 shrink-0">
        <button
          v-if="subView === 'groups' && proxyGroups.length > 0"
          type="button"
          :disabled="isTestingAll"
          class="h-8 inline-flex items-center gap-1.5 px-3 rounded-xl text-[12px] font-medium bg-accent text-on-accent hover:bg-accent-hover disabled:opacity-50 cursor-pointer whitespace-nowrap shrink-0"
          @click="handleTestAllGroups"
        >
          <Zap class="w-3.5 h-3.5 shrink-0" />
          <span>{{ isTestingAll ? '测速中...' : '全部测速' }}</span>
        </button>

        <button
          v-if="subView === 'providers'"
          type="button"
          :disabled="isProvidersLoading || externalProviderCount === 0"
          class="h-8 inline-flex items-center gap-1.5 px-3 rounded-xl text-[12px] font-medium bg-accent text-on-accent hover:bg-accent-hover disabled:opacity-50 cursor-pointer whitespace-nowrap shrink-0"
          @click="updateAllProxyProviders"
        >
          <RefreshCw class="w-3.5 h-3.5 shrink-0" :class="{ 'animate-spin': isProvidersLoading }" />
          <span>全部更新</span>
        </button>
      </div>
    </header>

    <!-- Core Offline State -->
    <div v-if="!coreStatus.running" class="flex-1 flex items-center justify-center p-6">
      <div class="max-w-md text-center bg-surface border border-border rounded-2xl p-6">
        <Gauge class="w-8 h-8 text-muted mx-auto mb-3" />
        <h2 class="text-[15px] font-semibold text-ink">Mihomo 内核未启动</h2>
        <p class="text-[12px] text-muted mt-1.5 leading-relaxed break-words">
          {{ coreStatus.lastError || '请检查设置中的 Mihomo 内核路径或尝试重启内核。' }}
        </p>
        <div class="mt-4 flex items-center justify-center gap-2">
          <button
            type="button"
            :disabled="isLoading"
            class="h-8 inline-flex items-center gap-1.5 px-3.5 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover disabled:opacity-50 cursor-pointer whitespace-nowrap"
            @click="restartCore"
          >
            <RotateCw class="w-3.5 h-3.5" />
            <span>重启内核</span>
          </button>
          <button
            type="button"
            class="h-8 px-3.5 rounded-xl border border-border bg-surface text-[12px] font-medium text-ink hover:bg-subtle cursor-pointer whitespace-nowrap"
            @click="activeTab = 'settings'"
          >
            前往设置
          </button>
        </div>
      </div>
    </div>

    <!-- Responsive Filter Toolbar -->
    <template v-else>
      <div class="px-3.5 md:px-5 py-2 border-b border-border bg-canvas/80 space-y-2">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="relative flex-1 min-w-[160px] max-w-xs">
            <Search
              class="w-3.5 h-3.5 text-muted absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none"
            />
            <input
              v-model="searchQuery"
              type="text"
              :placeholder="subView === 'groups' ? '搜索分组或节点...' : '搜索代理集合或节点...'"
              class="h-8 pl-7 pr-2.5 w-full text-[12px] bg-surface border border-border rounded-xl text-ink placeholder:text-muted focus:outline-none focus:border-accent"
            />
          </div>

          <div class="flex flex-wrap items-center gap-1.5">
            <template v-if="subView === 'groups'">
              <button
                type="button"
                :title="`当前排序：${sortLabel}（点击切换）`"
                class="h-8 inline-flex items-center gap-1 px-2.5 rounded-xl border text-[12px] font-medium cursor-pointer whitespace-nowrap transition-colors"
                :class="
                  sortMode !== 'default'
                    ? 'border-accent/50 bg-accent-soft text-accent'
                    : 'border-border bg-surface text-muted hover:text-ink hover:bg-subtle'
                "
                @click="cycleSortMode"
              >
                <ArrowUpDown class="w-3.5 h-3.5 shrink-0" />
                <span>{{ sortLabel }}</span>
              </button>

              <button
                type="button"
                :aria-pressed="isCompactMode"
                :title="
                  isCompactMode
                    ? '当前为紧凑视图，点击切换标准卡片'
                    : '切换紧凑视图（隐藏协议标签，展示更多节点）'
                "
                class="h-8 inline-flex items-center gap-1 px-2.5 rounded-xl border text-[12px] font-medium cursor-pointer whitespace-nowrap transition-colors"
                :class="
                  isCompactMode
                    ? 'border-accent/50 bg-accent-soft text-accent'
                    : 'border-border bg-surface text-muted hover:text-ink hover:bg-subtle'
                "
                @click="toggleCompactMode"
              >
                <LayoutGrid class="w-3.5 h-3.5 shrink-0" />
                <span>紧凑视图</span>
              </button>

              <button
                type="button"
                :aria-pressed="shouldHideTimeout"
                :title="
                  shouldHideTimeout
                    ? '已隐藏测速超时节点（保留当前已选节点），点击显示全部'
                    : '隐藏测速超时的节点'
                "
                class="h-8 inline-flex items-center gap-1 px-2.5 rounded-xl border text-[12px] font-medium cursor-pointer whitespace-nowrap transition-colors"
                :class="
                  shouldHideTimeout
                    ? 'border-accent/50 bg-accent-soft text-accent'
                    : 'border-border bg-surface text-muted hover:text-ink hover:bg-subtle'
                "
                @click="shouldHideTimeout = !shouldHideTimeout"
              >
                <EyeOff v-if="shouldHideTimeout" class="w-3.5 h-3.5 shrink-0" />
                <Eye v-else class="w-3.5 h-3.5 shrink-0" />
                <span>隐藏超时</span>
              </button>

              <button
                type="button"
                :title="allExpanded ? '全部折叠' : '全部展开'"
                class="w-8 lg:w-auto lg:px-2.5 h-8 inline-flex items-center justify-center gap-1 rounded-xl border border-border bg-surface text-[12px] font-medium text-muted hover:text-ink hover:bg-subtle cursor-pointer whitespace-nowrap transition-colors"
                @click="toggleAllGroups"
              >
                <ChevronsUpDown class="w-3.5 h-3.5 shrink-0" />
                <span class="hidden lg:inline">{{ allExpanded ? '全部折叠' : '全部展开' }}</span>
              </button>
            </template>

            <button
              type="button"
              title="刷新"
              class="w-8 h-8 inline-flex items-center justify-center rounded-xl border border-border bg-surface text-muted hover:text-ink hover:bg-subtle cursor-pointer"
              @click="subView === 'groups' ? refreshProxies() : refreshProxyProviders()"
            >
              <RefreshCw class="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        <!-- Region Quick Filter Chips -->
        <div
          v-if="subView === 'groups' && availableRegions.length > 0"
          class="flex items-center gap-1.5 overflow-x-auto pb-0.5"
        >
          <button
            type="button"
            class="px-2.5 py-0.5 rounded-full text-[11px] font-medium whitespace-nowrap cursor-pointer transition-colors shrink-0"
            :class="
              selectedRegion === 'ALL'
                ? 'bg-accent text-on-accent'
                : 'bg-surface border border-border text-muted hover:text-ink'
            "
            @click="selectedRegion = 'ALL'"
          >
            全部地区
          </button>
          <button
            v-for="region in availableRegions"
            :key="region.id"
            type="button"
            class="px-2.5 py-0.5 rounded-full text-[11px] font-medium whitespace-nowrap cursor-pointer transition-colors shrink-0"
            :class="
              selectedRegion === region.id
                ? 'bg-accent text-on-accent'
                : 'bg-surface border border-border text-muted hover:text-ink'
            "
            @click="selectedRegion = region.id"
          >
            {{ region.label }}
          </button>
        </div>
      </div>

      <!-- Proxy Groups View -->
      <div v-if="subView === 'groups'" class="flex-1 overflow-y-auto p-3.5 md:p-5 space-y-3.5">
        <div
          v-if="proxyGroups.length === 0"
          class="max-w-sm mx-auto mt-6 text-center bg-surface border border-border rounded-2xl p-6"
        >
          <Gauge class="w-8 h-8 text-muted mx-auto mb-3" />
          <h2 class="text-[15px] font-semibold text-ink">暂无可用节点分组</h2>
          <p class="text-[12px] text-muted mt-1.5 leading-relaxed">
            请先在「订阅」页面导入 Clash / Mihomo 订阅链接或本地 YAML 配置文件。
          </p>
          <button
            type="button"
            class="mt-4 h-8 px-4 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover cursor-pointer whitespace-nowrap"
            @click="activeTab = 'profiles'"
          >
            前往导入订阅
          </button>
        </div>

        <div
          v-else-if="groupCards.length === 0"
          class="bg-surface border border-border rounded-2xl py-12 text-center text-[13px] text-muted"
        >
          没有匹配当前筛选条件的策略组或节点
        </div>

        <section
          v-for="item in groupCards"
          v-else
          :key="item.group.name"
          :ref="(el) => setGroupRef(item.group.name, el)"
          class="bg-surface border rounded-2xl overflow-hidden transition-all"
          :class="
            highlightedGroup === item.group.name
              ? 'border-accent shadow-[0_0_0_2px_color-mix(in_srgb,var(--wisp-accent)_25%,transparent)]'
              : 'border-border'
          "
        >
          <div
            role="button"
            tabindex="0"
            class="px-3.5 md:px-4 py-3 flex items-center justify-between gap-2.5 cursor-pointer hover:bg-canvas/50 transition-colors select-none"
            @click="toggleGroup(item.group.name)"
            @keydown.enter.prevent="toggleGroup(item.group.name)"
            @contextmenu.prevent="handleTestGroup(item.group.name)"
          >
            <div class="flex items-center gap-2 min-w-0 flex-1">
              <ChevronDown
                class="w-4 h-4 text-muted shrink-0 transition-transform duration-200"
                :class="{ '-rotate-90': !isGroupExpanded(item.group.name) }"
              />
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2 min-w-0">
                  <span class="text-[14px] font-semibold text-ink truncate">{{
                    item.group.name
                  }}</span>
                  <span
                    class="px-2 py-0.5 rounded-md bg-subtle border border-border/80 text-[10px] font-medium text-muted shrink-0"
                  >
                    {{ formatProtocol(item.group.type) }}
                  </span>
                  <span
                    v-if="item.isActiveGroup"
                    class="px-2 py-0.5 rounded-full bg-fast/15 text-fast text-[10px] font-medium shrink-0"
                  >
                    生效中
                  </span>
                  <span
                    v-if="item.chainLabel"
                    class="hidden sm:inline-flex items-center px-2 py-0.5 rounded-full text-[11px] font-medium truncate max-w-[230px]"
                    :class="
                      item.isActiveGroup ? 'bg-accent-soft text-accent' : 'bg-subtle text-muted'
                    "
                    :title="item.chainLabel"
                  >
                    {{ item.chainLabel }}
                  </span>
                </div>
                <div
                  v-if="item.chainLabel"
                  class="sm:hidden text-[11px] truncate mt-0.5"
                  :class="item.isActiveGroup ? 'text-accent' : 'text-muted'"
                >
                  {{ item.chainLabel }}
                </div>
              </div>
            </div>

            <div class="flex items-center gap-2.5 shrink-0">
              <div class="hidden md:flex items-center gap-1" title="节点延迟状态概览">
                <span
                  v-for="(dotDelay, dotIdx) in item.dots"
                  :key="dotIdx"
                  class="w-1.5 h-1.5 rounded-full"
                  :class="dotClass(dotDelay)"
                />
              </div>

              <span class="text-[11px] font-mono tabular-nums text-muted">
                {{ item.nodes.length
                }}<template v-if="item.nodes.length !== item.totalCount"
                  >/{{ item.totalCount }}</template
                >
              </span>

              <button
                type="button"
                :disabled="Boolean(testingGroups[item.group.name])"
                title="测试该策略组延迟（或右键分组标题）"
                class="h-7 inline-flex items-center gap-1 px-2.5 rounded-lg border border-border bg-canvas text-[11px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-50 cursor-pointer whitespace-nowrap"
                @click.stop="handleTestGroup(item.group.name)"
              >
                <Zap
                  class="w-3 h-3 text-accent"
                  :class="{ 'animate-pulse': testingGroups[item.group.name] }"
                />
                <span>{{ testingGroups[item.group.name] ? '测速中' : '测速' }}</span>
              </button>
            </div>
          </div>

          <div
            v-if="isGroupExpanded(item.group.name)"
            class="p-3 md:p-3.5 border-t border-border/70 bg-canvas/45"
          >
            <div v-if="item.nodes.length === 0" class="py-6 text-center text-[12px] text-muted">
              当前筛选条件下无节点可显示
            </div>
            <div
              v-else
              class="grid gap-2"
              :class="
                isCompactMode
                  ? 'grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5'
                  : 'grid-cols-1 sm:grid-cols-2 md:grid-cols-3 xl:grid-cols-4 gap-2.5'
              "
            >
              <div
                v-for="node in item.nodes"
                :key="node.name"
                class="relative rounded-xl border flex items-center justify-between gap-2 transition-all cursor-pointer select-none"
                :class="[
                  isCompactMode ? 'p-2' : 'p-3',
                  node.isActiveSelection
                    ? 'bg-accent-soft border-accent shadow-[0_0_0_1px_var(--wisp-accent)]'
                    : node.isSelected
                      ? 'bg-subtle/75 border-border-strong'
                      : 'bg-surface border-border hover:border-border-strong',
                ]"
                @click="handleSelectNode(item.group.name, item.group.type, node.name)"
                @contextmenu.prevent="handleTestNode(node.name)"
              >
                <span
                  v-if="node.isActiveSelection"
                  class="absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-accent"
                />
                <div class="min-w-0 flex-1 pl-0.5">
                  <div
                    class="font-medium text-ink truncate leading-snug"
                    :class="isCompactMode ? 'text-[12px]' : 'text-[13px]'"
                    :title="node.name"
                  >
                    {{ node.name }}
                  </div>
                  <div v-if="!isCompactMode" class="flex items-center gap-1.5 mt-1">
                    <span
                      class="px-1.5 py-0.5 rounded bg-subtle text-[10px] font-medium text-muted leading-none"
                    >
                      {{ node.type }}
                    </span>
                  </div>
                </div>

                <div class="shrink-0 flex flex-col items-end gap-0.5">
                  <button
                    type="button"
                    class="px-1.5 py-0.5 rounded-md text-[11px] font-mono tabular-nums font-medium hover:bg-subtle cursor-pointer whitespace-nowrap"
                    :class="delayClass(node.delay)"
                    title="点击或右键测试单节点延迟"
                    @click.stop="handleTestNode(node.name)"
                  >
                    {{ testingNode === node.name ? '...' : formatDelay(node.delay) }}
                  </button>
                  <Check
                    v-if="node.isActiveSelection && !isCompactMode"
                    class="w-3.5 h-3.5 text-accent shrink-0"
                  />
                  <Check
                    v-else-if="node.isSelected && !isCompactMode"
                    class="w-3.5 h-3.5 text-muted/70 shrink-0"
                    title="该分组当前未生效（已记住上次选择）"
                  />
                </div>
              </div>
            </div>
          </div>
        </section>
      </div>

      <!-- Proxy Providers View -->
      <div v-else class="flex-1 overflow-y-auto p-3.5 md:p-5 space-y-3.5">
        <div
          v-if="isProvidersLoading && providerList.length === 0"
          class="py-12 text-center text-[13px] text-muted"
        >
          正在加载代理集合...
        </div>

        <div
          v-else-if="providerList.length === 0"
          class="bg-surface border border-border rounded-2xl p-10 text-center space-y-2"
        >
          <Package class="w-8 h-8 text-muted/60 mx-auto" />
          <p class="text-[13px] font-medium text-ink">暂无外部代理集合（Proxy Providers）</p>
          <p class="text-[12px] text-muted">
            当配置中使用 proxy-providers 时会在此处显示并支持单独更新与测速。
          </p>
        </div>

        <section
          v-for="provider in providerList"
          v-else
          :key="provider.name"
          class="bg-surface border border-border rounded-2xl overflow-hidden"
        >
          <div class="p-4 space-y-3">
            <div class="flex flex-wrap items-start justify-between gap-3">
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <h2 class="text-[14px] font-semibold text-ink truncate">{{ provider.name }}</h2>
                  <span
                    class="px-2 py-0.5 rounded-md bg-subtle border border-border/80 text-[10px] font-medium text-muted shrink-0"
                  >
                    {{ provider.vehicleType }}
                  </span>
                  <span
                    class="px-2 py-0.5 rounded-full bg-accent-soft text-accent text-[11px] font-mono tabular-nums shrink-0"
                  >
                    {{ provider.proxies?.length ?? 0 }} 节点
                  </span>
                </div>
                <div v-if="provider.updatedAt" class="text-[11px] text-muted mt-1 tabular-nums">
                  更新于
                  {{ new Date(provider.updatedAt).toLocaleString('zh-CN', { hour12: false }) }}
                </div>
              </div>

              <div class="flex items-center gap-1.5 shrink-0">
                <button
                  type="button"
                  :disabled="Boolean(testingProviders[provider.name])"
                  class="h-8 inline-flex items-center gap-1 px-2.5 rounded-xl border border-border bg-canvas text-[12px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-50 cursor-pointer whitespace-nowrap"
                  @click="handleHealthcheckProvider(provider.name)"
                >
                  <Zap class="w-3.5 h-3.5 text-accent" />
                  <span>{{ testingProviders[provider.name] ? '测速中' : '测速' }}</span>
                </button>
                <button
                  v-if="provider.vehicleType !== 'Compatible'"
                  type="button"
                  :disabled="Boolean(updatingProviders[provider.name])"
                  class="h-8 inline-flex items-center gap-1 px-2.5 rounded-xl border border-border bg-canvas text-[12px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-50 cursor-pointer whitespace-nowrap"
                  @click="handleUpdateProvider(provider.name)"
                >
                  <RefreshCw
                    class="w-3.5 h-3.5"
                    :class="{ 'animate-spin': updatingProviders[provider.name] }"
                  />
                  <span>更新</span>
                </button>
                <button
                  type="button"
                  class="h-8 px-2.5 rounded-xl border border-border bg-canvas text-[12px] font-medium text-muted hover:text-ink cursor-pointer whitespace-nowrap"
                  @click="toggleProvider(provider.name)"
                >
                  {{ expandedProviders[provider.name] ? '收起节点' : '展开节点' }}
                </button>
              </div>
            </div>

            <template v-if="normalizeProviderSubInfo(provider.subscriptionInfo)">
              <div
                v-for="sub in [normalizeProviderSubInfo(provider.subscriptionInfo)!]"
                :key="`${provider.name}-${sub.upload}-${sub.download}-${sub.total}-${sub.expire}`"
                class="pt-2.5 border-t border-border/70 space-y-1.5"
              >
                <div class="flex items-center justify-between text-[11px] text-muted tabular-nums">
                  <span>
                    已用 {{ formatBytes(sub.upload + sub.download) }}
                    <template v-if="sub.total > 0">
                      / {{ formatBytes(sub.total) }}（{{
                        Math.min(100, Math.round(((sub.upload + sub.download) / sub.total) * 100))
                      }}%）
                    </template>
                  </span>
                  <span v-if="formatExpireDate(sub.expire)">
                    到期 {{ formatExpireDate(sub.expire) }}
                  </span>
                </div>
                <div v-if="sub.total > 0" class="h-1.5 bg-subtle rounded-full overflow-hidden">
                  <div
                    class="h-full bg-accent rounded-full"
                    :style="{
                      width: `${Math.min(100, Math.round(((sub.upload + sub.download) / sub.total) * 100))}%`,
                    }"
                  />
                </div>
              </div>
            </template>
          </div>

          <div
            v-if="expandedProviders[provider.name]"
            class="p-3.5 border-t border-border/70 bg-canvas/45 grid grid-cols-1 sm:grid-cols-2 md:grid-cols-3 xl:grid-cols-4 gap-2"
          >
            <div
              v-for="node in provider.proxies"
              :key="node.name"
              class="rounded-xl border border-border bg-surface px-3 py-2.5 flex items-center justify-between gap-2"
            >
              <div class="min-w-0 flex-1">
                <div class="text-[12px] font-medium text-ink truncate" :title="node.name">
                  {{ node.name }}
                </div>
                <div class="text-[10px] text-muted mt-0.5">{{ formatProtocol(node.type) }}</div>
              </div>
              <button
                type="button"
                class="text-[11px] font-mono tabular-nums font-medium cursor-pointer shrink-0"
                :class="delayClass(getNodeDelay(node.name))"
                @click="handleTestNode(node.name)"
              >
                {{ testingNode === node.name ? '...' : formatDelay(getNodeDelay(node.name)) }}
              </button>
            </div>
          </div>
        </section>
      </div>
    </template>
  </div>
</template>
