<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { GitFork, Package, RefreshCw, Search } from 'lucide-vue-next';
import { SEARCH_DEBOUNCE_MS } from '@/constants/storage';
import { useDebouncedRef } from '@/hooks/useDebouncedRef';
import { useWisp } from '@/store/useWisp';
import { formatSafeDateTime } from '@/utils/profile-utils';

type RulesSubView = 'rules' | 'providers';

const PAGE_STEP = 200;

const {
  activeBackend,
  activeTab,
  coreStatus,
  rules,
  isRulesLoading,
  ruleProviders,
  isProvidersLoading,
  navigateToProxyGroup,
  refreshRules,
  refreshRuleProviders,
  updateRuleProvider,
  updateAllRuleProviders,
} = useWisp();

const subView = ref<RulesSubView>('rules');
const searchQuery = ref('');
const debouncedSearchQuery = useDebouncedRef(searchQuery, SEARCH_DEBOUNCE_MS);
const selectedType = ref<string>('ALL');
const visibleLimit = ref(PAGE_STEP);
const updatingProviders = ref<Record<string, boolean>>({});

onMounted(() => {
  if (coreStatus.value.running) {
    void Promise.all([refreshRules(), refreshRuleProviders()]);
  }
});

watch(
  () => [coreStatus.value.running, activeBackend.value?.id] as const,
  ([running], [, prevBackendId]) => {
    if (activeBackend.value?.id !== prevBackendId) {
      selectedType.value = 'ALL';
      visibleLimit.value = PAGE_STEP;
    }
    if (running) {
      void Promise.all([refreshRules(), refreshRuleProviders()]);
    }
  },
);

watch(subView, (view) => {
  if (view === 'providers' && coreStatus.value.running) {
    void refreshRuleProviders();
  }
});

watch([searchQuery, selectedType], () => {
  visibleLimit.value = PAGE_STEP;
});

const ruleProviderList = computed(() => {
  const q = debouncedSearchQuery.value.trim().toLowerCase();
  return Object.values(ruleProviders.value)
    .filter((p) => !q || p.name.toLowerCase().includes(q) || p.behavior.toLowerCase().includes(q))
    .sort((a, b) => a.name.localeCompare(b.name, 'zh-CN'));
});

const ruleTypes = computed(() => {
  const counts = new Map<string, number>();
  for (const rule of rules.value) {
    counts.set(rule.type, (counts.get(rule.type) ?? 0) + 1);
  }
  return Array.from(counts.entries())
    .sort((a, b) => b[1] - a[1])
    .slice(0, 6)
    .map(([type, count]) => ({ type, count }));
});

watch(ruleTypes, (types) => {
  if (selectedType.value !== 'ALL' && !types.some((item) => item.type === selectedType.value)) {
    selectedType.value = 'ALL';
  }
});

const filteredRules = computed(() => {
  const q = debouncedSearchQuery.value.trim().toLowerCase();
  return rules.value.filter((rule) => {
    if (selectedType.value !== 'ALL' && rule.type !== selectedType.value) {
      return false;
    }
    if (!q) return true;
    return (
      rule.payload.toLowerCase().includes(q) ||
      rule.proxy.toLowerCase().includes(q) ||
      rule.type.toLowerCase().includes(q)
    );
  });
});

const visibleRules = computed(() => filteredRules.value.slice(0, visibleLimit.value));
const hasMore = computed(() => filteredRules.value.length > visibleLimit.value);

function isSpecialTarget(proxy: string): boolean {
  const upper = proxy.toUpperCase();
  return upper === 'DIRECT' || upper === 'REJECT' || upper === 'REJECT-DROP';
}

function targetPillClass(proxy: string): string {
  const upper = proxy.toUpperCase();
  if (upper === 'DIRECT') {
    return 'bg-fast/12 text-fast border-fast/30';
  }
  if (upper === 'REJECT' || upper === 'REJECT-DROP') {
    return 'bg-danger/12 text-danger border-danger/30';
  }
  return 'bg-accent-soft text-accent border-accent/25 hover:bg-accent-soft-strong cursor-pointer';
}

function handleTargetClick(proxy: string) {
  if (!isSpecialTarget(proxy)) {
    navigateToProxyGroup(proxy);
  }
}

async function handleUpdateProvider(name: string) {
  if (updatingProviders.value[name]) return;
  updatingProviders.value = { ...updatingProviders.value, [name]: true };
  try {
    await updateRuleProvider(name);
  } finally {
    updatingProviders.value = { ...updatingProviders.value, [name]: false };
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
        <h1 class="text-[15px] font-semibold text-ink tracking-tight whitespace-nowrap">规则</h1>
        <div
          v-if="coreStatus.running"
          class="bg-subtle p-0.5 rounded-xl inline-flex items-center gap-0.5 shrink-0"
        >
          <button
            type="button"
            class="h-7 px-2.5 rounded-lg text-[11px] font-medium transition-colors cursor-pointer whitespace-nowrap"
            :class="
              subView === 'rules' ? 'bg-surface text-accent shadow-xs' : 'text-muted hover:text-ink'
            "
            @click="subView = 'rules'"
          >
            规则列表 ({{ rules.length }})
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
            规则集合 ({{ Object.keys(ruleProviders).length }})
          </button>
        </div>
      </div>

      <div v-if="coreStatus.running" class="flex items-center gap-1.5 shrink-0">
        <button
          v-if="subView === 'providers'"
          type="button"
          :disabled="isProvidersLoading || ruleProviderList.length === 0"
          class="h-8 inline-flex items-center gap-1.5 px-3 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover disabled:opacity-50 cursor-pointer whitespace-nowrap"
          @click="updateAllRuleProviders"
        >
          <RefreshCw class="w-3.5 h-3.5" :class="{ 'animate-spin': isProvidersLoading }" />
          <span>全部更新</span>
        </button>
        <button
          type="button"
          :disabled="isRulesLoading || isProvidersLoading"
          title="刷新"
          class="w-8 h-8 inline-flex items-center justify-center rounded-xl border border-border bg-surface text-muted hover:text-ink hover:bg-subtle disabled:opacity-40 cursor-pointer shrink-0"
          @click="subView === 'rules' ? refreshRules() : refreshRuleProviders()"
        >
          <RefreshCw
            class="w-3.5 h-3.5"
            :class="{ 'animate-spin': isRulesLoading || isProvidersLoading }"
          />
        </button>
      </div>
    </header>

    <!-- Offline State -->
    <div v-if="!coreStatus.running" class="flex-1 flex items-center justify-center p-6">
      <div class="max-w-sm text-center bg-surface border border-border rounded-2xl p-6 space-y-3">
        <GitFork class="w-8 h-8 text-muted mx-auto" />
        <h2 class="text-[15px] font-semibold text-ink">Mihomo 内核未启动</h2>
        <p class="text-[12px] text-muted leading-relaxed">
          启动内核后即可加载并检索当前配置中的路由分流规则与规则集合。
        </p>
        <button
          type="button"
          class="h-8 px-4 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover cursor-pointer"
          @click="activeTab = 'settings'"
        >
          前往设置
        </button>
      </div>
    </div>

    <template v-else>
      <!-- Search & Filter Bar -->
      <div
        class="px-3.5 md:px-5 py-2.5 border-b border-border bg-canvas/80 flex flex-wrap items-center justify-between gap-2"
      >
        <div
          v-if="subView === 'rules'"
          class="flex items-center gap-1.5 overflow-x-auto max-w-full"
        >
          <button
            type="button"
            class="px-2.5 py-1 rounded-full text-[11px] font-medium whitespace-nowrap transition-colors cursor-pointer shrink-0"
            :class="
              selectedType === 'ALL'
                ? 'bg-accent text-on-accent'
                : 'bg-surface border border-border text-muted hover:text-ink'
            "
            @click="selectedType = 'ALL'"
          >
            全部 ({{ rules.length }})
          </button>
          <button
            v-for="item in ruleTypes"
            :key="item.type"
            type="button"
            class="px-2.5 py-1 rounded-full text-[11px] font-medium whitespace-nowrap transition-colors cursor-pointer shrink-0"
            :class="
              selectedType === item.type
                ? 'bg-accent text-on-accent'
                : 'bg-surface border border-border text-muted hover:text-ink'
            "
            @click="selectedType = item.type"
          >
            {{ item.type }} ({{ item.count }})
          </button>
        </div>
        <div v-else class="text-[12px] text-muted">共 {{ ruleProviderList.length }} 个规则集合</div>

        <div class="relative w-full sm:w-56">
          <Search
            class="w-3.5 h-3.5 text-muted absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none"
          />
          <input
            v-model="searchQuery"
            type="text"
            :placeholder="subView === 'rules' ? '搜索域名、IP 或策略...' : '搜索规则集合名称...'"
            class="h-8 pl-7 pr-2.5 w-full text-[12px] bg-surface border border-border rounded-xl text-ink placeholder:text-muted focus:outline-none focus:border-accent"
          />
        </div>
      </div>

      <!-- Rules List Subview -->
      <div v-if="subView === 'rules'" class="flex-1 overflow-y-auto p-3.5 md:p-5">
        <div
          v-if="isRulesLoading && rules.length === 0"
          class="py-12 text-center text-[13px] text-muted"
        >
          正在读取规则列表...
        </div>
        <div
          v-else-if="filteredRules.length === 0"
          class="bg-surface border border-border rounded-2xl p-10 text-center text-[13px] text-muted"
        >
          {{ rules.length === 0 ? '当前配置未包含任何规则' : '没有匹配的规则条目' }}
        </div>
        <div v-else class="space-y-3">
          <div
            class="bg-surface border border-border rounded-2xl overflow-hidden divide-y divide-border/70"
          >
            <div
              v-for="(rule, index) in visibleRules"
              :key="`${rule.type}-${rule.payload}-${index}`"
              class="px-3.5 md:px-4 py-2.5 flex flex-col sm:flex-row sm:items-center justify-between gap-2 hover:bg-canvas/70 transition-colors"
            >
              <div
                class="flex items-center justify-between sm:justify-start gap-2 min-w-0 sm:flex-1"
              >
                <div class="flex items-center gap-2 min-w-0">
                  <span class="w-8 text-[11px] font-mono tabular-nums text-muted/70 shrink-0">
                    #{{ index + 1 }}
                  </span>
                  <span
                    class="px-2 py-0.5 rounded-md bg-subtle border border-border/80 text-[11px] font-mono text-muted shrink-0"
                  >
                    {{ rule.type }}
                  </span>
                </div>
                <span
                  class="hidden sm:inline text-[12px] font-mono text-ink truncate"
                  :title="rule.payload || 'MATCH'"
                >
                  {{ rule.payload || '所有剩余流量' }}
                </span>
                <button
                  type="button"
                  class="sm:hidden px-2.5 py-0.5 rounded-full border text-[11px] font-medium whitespace-nowrap shrink-0"
                  :class="targetPillClass(rule.proxy)"
                  @click="handleTargetClick(rule.proxy)"
                >
                  {{ rule.proxy }}
                </button>
              </div>

              <div class="sm:hidden pl-10 text-[12px] font-mono text-ink break-all">
                {{ rule.payload || '所有剩余流量' }}
              </div>

              <button
                type="button"
                class="hidden sm:inline-flex px-2.5 py-0.5 rounded-full border text-[11px] font-medium whitespace-nowrap shrink-0"
                :class="targetPillClass(rule.proxy)"
                :title="isSpecialTarget(rule.proxy) ? undefined : '点击前往节点页面查看策略组'"
                @click="handleTargetClick(rule.proxy)"
              >
                {{ rule.proxy }}
              </button>
            </div>
          </div>

          <div v-if="hasMore" class="flex justify-center pt-1">
            <button
              type="button"
              class="h-8 px-4 rounded-xl border border-border bg-surface text-[12px] font-medium text-ink hover:bg-subtle cursor-pointer"
              @click="visibleLimit += PAGE_STEP"
            >
              加载更多（剩余 {{ filteredRules.length - visibleLimit }} 条）
            </button>
          </div>
        </div>
      </div>

      <!-- Rule Providers Subview -->
      <div v-else class="flex-1 overflow-y-auto p-3.5 md:p-5">
        <div
          v-if="isProvidersLoading && ruleProviderList.length === 0"
          class="py-12 text-center text-[13px] text-muted"
        >
          正在加载规则集合...
        </div>
        <div
          v-else-if="ruleProviderList.length === 0"
          class="bg-surface border border-border rounded-2xl p-10 text-center space-y-2"
        >
          <Package class="w-8 h-8 text-muted/60 mx-auto" />
          <p class="text-[13px] font-medium text-ink">暂无规则集合（Rule Providers）</p>
          <p class="text-[12px] text-muted">
            当配置中使用 rule-providers 时会在此处展示并支持手动更新。
          </p>
        </div>
        <div v-else class="grid grid-cols-1 md:grid-cols-2 gap-3">
          <div
            v-for="provider in ruleProviderList"
            :key="provider.name"
            class="bg-surface border border-border rounded-2xl p-4 flex items-start justify-between gap-3"
          >
            <div class="min-w-0 flex-1 space-y-1.5">
              <div class="flex items-center gap-2">
                <h2 class="text-[14px] font-semibold text-ink truncate">{{ provider.name }}</h2>
                <span
                  class="px-2 py-0.5 rounded-full bg-accent-soft text-accent text-[11px] font-mono tabular-nums shrink-0"
                >
                  {{ provider.ruleCount }} 条
                </span>
              </div>
              <div class="flex flex-wrap items-center gap-1.5 text-[11px] text-muted">
                <span class="px-1.5 py-0.5 rounded bg-subtle">{{ provider.behavior }}</span>
                <span class="px-1.5 py-0.5 rounded bg-subtle">{{ provider.vehicleType }}</span>
                <span v-if="provider.format" class="px-1.5 py-0.5 rounded bg-subtle">{{
                  provider.format
                }}</span>
              </div>
              <div v-if="provider.updatedAt" class="text-[11px] text-muted tabular-nums">
                更新于 {{ formatSafeDateTime(provider.updatedAt) }}
              </div>
            </div>

            <button
              type="button"
              :disabled="Boolean(updatingProviders[provider.name])"
              class="h-8 inline-flex items-center gap-1 px-3 rounded-xl border border-border bg-canvas text-[12px] font-medium text-ink hover:border-accent/50 hover:text-accent disabled:opacity-50 cursor-pointer shrink-0"
              @click="handleUpdateProvider(provider.name)"
            >
              <RefreshCw
                class="w-3.5 h-3.5"
                :class="{ 'animate-spin': updatingProviders[provider.name] }"
              />
              <span>更新</span>
            </button>
          </div>
        </div>
      </div>
    </template>
  </div>
</template>
