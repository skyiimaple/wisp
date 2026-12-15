<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue';
import {
  Activity,
  ChevronLeft,
  Feather,
  FileCode2,
  GitFork,
  Globe,
  LayoutDashboard,
  Network,
  ScrollText,
  Search,
  Settings,
  ShieldCheck,
} from 'lucide-vue-next';
import TextWithFlags from '@/components/TextWithFlags.vue';
import WispLogo from '@/components/WispLogo.vue';
import { useWisp } from '@/store/useWisp';
import { formatDelay, getDelayTone } from '@/utils/profile-utils';
import type { NavTab, ProxyMode } from '@/types';

const SIDEBAR_STORAGE_KEY = 'wisp:sidebar-collapsed';

function loadCollapsedState(): boolean {
  try {
    return typeof localStorage !== 'undefined' && localStorage.getItem(SIDEBAR_STORAGE_KEY) === '1';
  } catch {
    return false;
  }
}

const collapsed = ref(loadCollapsedState());

interface IFloatingTooltip {
  label: string;
  detail?: string;
  shortcut?: string;
  x: number;
  y: number;
}

const asideRef = ref<HTMLElement | null>(null);
const tooltip = ref<IFloatingTooltip | null>(null);

const isMac =
  typeof navigator !== 'undefined' &&
  /mac|iphone|ipad|ipod/i.test(navigator.platform || navigator.userAgent);
const toggleShortcutLabel = isMac ? '⌘B' : 'Ctrl+B';
const commandShortcutLabel = isMac ? '⌘K' : 'Ctrl+K';

function hideTooltip() {
  tooltip.value = null;
}

function showTooltip(
  event: Event,
  label: string,
  detail?: string,
  shortcut?: string,
  anchorToAside = false,
) {
  const el = event.currentTarget as HTMLElement | null;
  if (!el) return;
  const rect = el.getBoundingClientRect();
  const baseRight = anchorToAside
    ? (asideRef.value?.getBoundingClientRect().right ?? rect.right)
    : rect.right;
  tooltip.value = {
    label,
    detail,
    shortcut,
    x: Math.round(baseRight + 8),
    y: Math.round(rect.top + rect.height / 2),
  };
}

function showCollapsedTooltip(event: Event, label: string, detail?: string) {
  if (!collapsed.value) return;
  showTooltip(event, label, detail, undefined, true);
}

function toggleCollapsed() {
  hideTooltip();
  collapsed.value = !collapsed.value;
  try {
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(SIDEBAR_STORAGE_KEY, collapsed.value ? '1' : '0');
    }
  } catch {
    // Ignore storage errors
  }
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable;
}

function handleWindowKeydown(event: KeyboardEvent) {
  if (
    (event.key === 'b' || event.key === 'B') &&
    (isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey) &&
    !event.altKey &&
    !event.shiftKey &&
    !isEditableTarget(event.target)
  ) {
    event.preventDefault();
    toggleCollapsed();
  }
}

function handleWindowResize() {
  hideTooltip();
}

onMounted(() => {
  if (typeof window === 'undefined') return;
  window.addEventListener('keydown', handleWindowKeydown);
  window.addEventListener('resize', handleWindowResize);
});

onUnmounted(() => {
  if (typeof window === 'undefined') return;
  window.removeEventListener('keydown', handleWindowKeydown);
  window.removeEventListener('resize', handleWindowResize);
});

const {
  activeTab,
  isCommandPaletteOpen,
  coreStatus,
  runtimeInfo,
  settings,
  currentActiveNode,
  isRemoteMode,
  navigateToProxyGroup,
  toggleSystemProxy,
  toggleTunMode,
  changeMode,
  enterLightweightMode,
} = useWisp();

const navItems = computed<{ id: NavTab; label: string; icon: typeof Globe }[]>(() => {
  const all: { id: NavTab; label: string; icon: typeof Globe }[] = [
    { id: 'overview', label: '概览', icon: LayoutDashboard },
    { id: 'proxies', label: '节点', icon: Globe },
    { id: 'profiles', label: '订阅', icon: FileCode2 },
    { id: 'rules', label: '规则', icon: GitFork },
    { id: 'connections', label: '连接', icon: Activity },
    { id: 'logs', label: '日志', icon: ScrollText },
    { id: 'settings', label: '设置', icon: Settings },
  ];
  return !isRemoteMode.value ? all : all.filter((item) => item.id !== 'profiles');
});

const modes: { id: ProxyMode; label: string }[] = [
  { id: 'rule', label: '规则' },
  { id: 'global', label: '全局' },
  { id: 'direct', label: '直连' },
];

const currentModeLabel = computed(() => {
  return modes.find((m) => m.id === settings.value.mode)?.label ?? '规则';
});

const statusLabel = computed(() => {
  if (!coreStatus.value.running) return '未启动';
  return isRemoteMode.value ? '远端已连' : '运行中';
});

async function handleCollapsedSystemProxyClick(event: Event) {
  await toggleSystemProxy();
  showCollapsedTooltip(
    event,
    '系统代理',
    settings.value.systemProxy
      ? `已开启 · :${settings.value.mixedPort}`
      : `已关闭 · :${settings.value.mixedPort}`,
  );
}

async function handleCollapsedTunClick(event: Event) {
  await toggleTunMode();
  showCollapsedTooltip(
    event,
    'TUN 虚拟网卡',
    settings.value.tunEnabled ? `${settings.value.tunStack} · 已接管` : '未开启',
  );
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

function handleCollapsedModeClick(event: Event) {
  const order: ProxyMode[] = ['rule', 'global', 'direct'];
  const idx = order.indexOf(settings.value.mode);
  const nextMode = order[(idx + 1) % order.length];
  const nextLabel = modes.find((m) => m.id === nextMode)?.label ?? currentModeLabel.value;
  void changeMode(nextMode);
  showCollapsedTooltip(event, '代理模式', `${nextLabel}（点击切换）`);
}
</script>

<template>
  <aside
    ref="asideRef"
    class="relative z-20 hidden md:flex shrink-0 flex-col bg-rail border-r border-border select-none transition-[width] duration-200 ease-[cubic-bezier(0.2,0,0,1)]"
    :class="collapsed ? 'w-16' : 'w-[224px]'"
  >
    <!-- Border-Edge Collapse/Expand Handle -->
    <button
      type="button"
      :aria-label="collapsed ? '展开侧边栏' : '收起侧边栏'"
      :aria-expanded="!collapsed"
      class="absolute top-[54px] -right-3 -translate-y-1/2 z-30 w-6 h-6 rounded-full bg-surface border border-border text-muted hover:text-ink hover:border-border-strong hover:bg-canvas shadow-xs flex items-center justify-center transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/40"
      @click="toggleCollapsed"
      @mouseenter="
        showTooltip($event, collapsed ? '展开侧边栏' : '收起侧边栏', undefined, toggleShortcutLabel)
      "
      @mouseleave="hideTooltip"
      @focus="
        showTooltip($event, collapsed ? '展开侧边栏' : '收起侧边栏', undefined, toggleShortcutLabel)
      "
      @blur="hideTooltip"
    >
      <ChevronLeft
        class="w-3.5 h-3.5 transition-transform duration-200"
        :class="collapsed ? 'rotate-180' : ''"
      />
    </button>

    <!-- Brand Header (54px height aligned with main page headers) -->
    <div class="h-[54px] shrink-0 px-3.5 border-b border-border flex items-center overflow-hidden">
      <button
        type="button"
        aria-label="Wisp 概览"
        class="w-full flex items-center rounded-[10px] text-left cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/40"
        @click="activeTab = 'overview'"
        @mouseenter="
          showCollapsedTooltip(
            $event,
            'Wisp',
            coreStatus.running ? `${statusLabel} · ${currentActiveNode.leafName}` : statusLabel,
          )
        "
        @mouseleave="hideTooltip"
        @focus="
          showCollapsedTooltip(
            $event,
            'Wisp',
            coreStatus.running ? `${statusLabel} · ${currentActiveNode.leafName}` : statusLabel,
          )
        "
        @blur="hideTooltip"
      >
        <span class="relative w-9 h-9 shrink-0 flex items-center justify-center">
          <WispLogo class="w-7 h-7 rounded-[9px] shadow-xs" />
          <span
            class="absolute bottom-0.5 right-0.5 w-2.5 h-2.5 rounded-full border-2 border-rail transition-all duration-200"
            :class="[
              coreStatus.running ? 'bg-fast' : 'bg-danger',
              collapsed ? 'opacity-100 scale-100' : 'opacity-0 scale-75 pointer-events-none',
            ]"
          />
        </span>

        <span
          class="min-w-0 overflow-hidden transition-[opacity,max-width,margin] duration-200"
          :class="collapsed ? 'max-w-0 opacity-0 ml-0' : 'max-w-[140px] opacity-100 ml-2.5'"
        >
          <span
            class="block text-[14px] font-semibold tracking-tight text-ink leading-tight truncate"
          >
            Wisp
          </span>
          <span
            class="inline-flex items-center gap-1 text-[10px] font-medium text-muted whitespace-nowrap"
            :title="
              coreStatus.running ? `控制端口 :${coreStatus.port}` : coreStatus.lastError || '未连接'
            "
          >
            <span
              class="w-1.5 h-1.5 rounded-full"
              :class="coreStatus.running ? 'bg-fast' : 'bg-danger'"
            />
            {{ statusLabel }}
          </span>
        </span>
      </button>
    </div>

    <!-- Navigation Rail -->
    <nav class="flex-1 min-h-0 overflow-hidden px-3.5 py-3 space-y-1" aria-label="主导航">
      <button
        type="button"
        aria-label="命令面板"
        class="w-full h-8 mb-1.5 px-2.5 flex items-center justify-between rounded-[10px] border border-border bg-surface/80 hover:border-border-strong text-[12px] text-muted hover:text-ink transition-colors duration-150 cursor-pointer whitespace-nowrap overflow-hidden focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/40"
        @click="isCommandPaletteOpen = true"
        @mouseenter="
          collapsed
            ? showTooltip($event, '命令面板', undefined, commandShortcutLabel, true)
            : undefined
        "
        @mouseleave="hideTooltip"
        @focus="
          collapsed
            ? showTooltip($event, '命令面板', undefined, commandShortcutLabel, true)
            : undefined
        "
        @blur="hideTooltip"
      >
        <span class="flex items-center min-w-0">
          <Search class="w-3.5 h-3.5 shrink-0" />
          <span
            class="truncate transition-[opacity,max-width,margin] duration-200"
            :class="collapsed ? 'max-w-0 opacity-0 ml-0' : 'max-w-[110px] opacity-100 ml-2.5'"
          >
            命令面板
          </span>
        </span>
        <kbd
          v-if="!collapsed"
          class="px-1.5 py-0.5 rounded bg-subtle text-[10px] font-mono text-muted shrink-0"
        >
          {{ commandShortcutLabel }}
        </kbd>
      </button>

      <button
        v-for="item in navItems"
        :key="item.id"
        type="button"
        :aria-label="item.label"
        :aria-current="activeTab === item.id ? 'page' : undefined"
        class="w-full h-9 px-2.5 flex items-center rounded-[10px] text-[13px] transition-colors duration-150 cursor-pointer whitespace-nowrap overflow-hidden focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/40"
        :class="
          activeTab === item.id
            ? 'bg-accent text-on-accent font-medium shadow-xs'
            : 'text-muted hover:text-ink hover:bg-subtle/80'
        "
        @click="activeTab = item.id"
        @mouseenter="showCollapsedTooltip($event, item.label)"
        @mouseleave="hideTooltip"
        @focus="showCollapsedTooltip($event, item.label)"
        @blur="hideTooltip"
      >
        <component :is="item.icon" class="w-4 h-4 shrink-0" />
        <span
          class="truncate transition-[opacity,max-width,margin] duration-200"
          :class="collapsed ? 'max-w-0 opacity-0 ml-0' : 'max-w-[140px] opacity-100 ml-2.5'"
        >
          {{ item.label }}
        </span>
      </button>
    </nav>

    <!-- Bottom Proxy Controls -->
    <div class="shrink-0 border-t border-border px-3.5 py-3">
      <div v-if="!collapsed" class="space-y-2.5">
        <!-- Active Outbound Node Quick Pill -->
        <button
          type="button"
          class="w-full bg-surface border border-border hover:border-accent/50 rounded-xl px-2.5 py-2 flex items-center justify-between gap-2 text-left transition-colors cursor-pointer"
          @click="
            currentActiveNode.leafGroupName || currentActiveNode.groupName
              ? navigateToProxyGroup((currentActiveNode.leafGroupName || currentActiveNode.groupName)!)
              : (activeTab = 'proxies')
          "
        >
          <div class="min-w-0 flex-1">
            <div class="text-[10px] text-muted leading-none">
              当前节点{{
                currentActiveNode.leafGroupName || currentActiveNode.groupName
                  ? ` · ${currentActiveNode.leafGroupName || currentActiveNode.groupName}`
                  : ''
              }}
            </div>
            <TextWithFlags
              :text="currentActiveNode.leafName"
              class="text-[12px] font-medium text-ink truncate mt-1"
            />
          </div>
          <span
            v-if="currentActiveNode.delay !== undefined"
            class="text-[10px] font-mono tabular-nums font-medium shrink-0"
            :class="delayClass(currentActiveNode.delay)"
          >
            {{ formatDelay(currentActiveNode.delay) }}
          </span>
        </button>

        <!-- Unified System Proxy & TUN Card -->
        <div class="bg-surface border border-border rounded-xl p-2.5 space-y-2.5">
          <div v-if="!isRemoteMode" class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2 min-w-0">
              <span
                class="w-7 h-7 rounded-lg flex items-center justify-center shrink-0 transition-colors"
                :class="
                  settings.systemProxy ? 'bg-accent-soft text-accent' : 'bg-subtle text-muted'
                "
              >
                <ShieldCheck class="w-3.5 h-3.5" />
              </span>
              <div class="min-w-0">
                <div class="text-[12px] font-medium text-ink whitespace-nowrap">系统代理</div>
                <div class="text-[10px] font-mono tabular-nums text-muted">
                  127.0.0.1:{{ settings.mixedPort }}
                </div>
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-label="系统代理"
              :aria-checked="settings.systemProxy"
              class="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/40"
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
            class="flex items-center justify-between gap-2"
            :class="{ 'pt-2.5 border-t border-border/60': !isRemoteMode }"
          >
            <div class="flex items-center gap-2 min-w-0">
              <span
                class="w-7 h-7 rounded-lg flex items-center justify-center shrink-0 transition-colors"
                :class="settings.tunEnabled ? 'bg-accent-soft text-accent' : 'bg-subtle text-muted'"
              >
                <Network class="w-3.5 h-3.5" />
              </span>
              <div class="min-w-0">
                <div class="text-[12px] font-medium text-ink whitespace-nowrap">TUN 虚拟网卡</div>
                <div class="text-[10px] text-muted truncate">
                  {{
                    settings.tunEnabled
                      ? runtimeInfo?.tunDevice
                        ? `${runtimeInfo.tunDevice} · ${settings.tunStack}`
                        : `${settings.tunStack} · 已接管`
                      : '全流量接管'
                  }}
                </div>
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-label="TUN 虚拟网卡"
              :aria-checked="settings.tunEnabled"
              class="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/40"
              :class="settings.tunEnabled ? 'bg-accent' : 'bg-border-strong'"
              @click="toggleTunMode"
            >
              <span
                class="inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-xs transition-transform"
                :class="settings.tunEnabled ? 'translate-x-4.5' : 'translate-x-1'"
              />
            </button>
          </div>
        </div>

        <!-- Proxy Mode Segmented Control -->
        <div class="bg-subtle p-1 rounded-xl grid grid-cols-3 gap-0.5">
          <button
            v-for="mode in modes"
            :key="mode.id"
            type="button"
            class="h-7 rounded-lg text-[12px] transition-all cursor-pointer whitespace-nowrap"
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

        <button
          type="button"
          title="关闭主界面，仅保留状态栏图标"
          class="w-full h-8 px-2.5 rounded-xl border border-border bg-surface hover:border-border-strong hover:bg-canvas text-[12px] text-muted hover:text-ink flex items-center justify-center gap-1.5 transition-colors cursor-pointer"
          @click="enterLightweightMode"
        >
          <Feather class="w-3.5 h-3.5 text-accent shrink-0" />
          <span>进入轻量模式</span>
        </button>
      </div>

      <!-- Collapsed Quick Controls (uniform 36x36 single-column rail) -->
      <div v-else class="flex flex-col items-center gap-1.5">
        <button
          v-if="!isRemoteMode"
          type="button"
          aria-label="系统代理"
          class="w-9 h-9 rounded-[10px] flex items-center justify-center transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/40"
          :class="
            settings.systemProxy
              ? 'bg-accent-soft text-accent border border-accent/30'
              : 'border border-transparent text-muted hover:text-ink hover:bg-subtle/80'
          "
          @click="handleCollapsedSystemProxyClick"
          @mouseenter="
            showCollapsedTooltip(
              $event,
              '系统代理',
              settings.systemProxy
                ? `已开启 · :${settings.mixedPort}`
                : `已关闭 · :${settings.mixedPort}`,
            )
          "
          @mouseleave="hideTooltip"
          @focus="
            showCollapsedTooltip(
              $event,
              '系统代理',
              settings.systemProxy
                ? `已开启 · :${settings.mixedPort}`
                : `已关闭 · :${settings.mixedPort}`,
            )
          "
          @blur="hideTooltip"
        >
          <ShieldCheck class="w-4 h-4" />
        </button>

        <button
          type="button"
          aria-label="TUN 虚拟网卡"
          class="w-9 h-9 rounded-[10px] flex items-center justify-center transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/40"
          :class="
            settings.tunEnabled
              ? 'bg-accent-soft text-accent border border-accent/30'
              : 'border border-transparent text-muted hover:text-ink hover:bg-subtle/80'
          "
          @click="handleCollapsedTunClick"
          @mouseenter="
            showCollapsedTooltip(
              $event,
              'TUN 虚拟网卡',
              settings.tunEnabled ? `${settings.tunStack} · 已接管` : '未开启',
            )
          "
          @mouseleave="hideTooltip"
          @focus="
            showCollapsedTooltip(
              $event,
              'TUN 虚拟网卡',
              settings.tunEnabled ? `${settings.tunStack} · 已接管` : '未开启',
            )
          "
          @blur="hideTooltip"
        >
          <Network class="w-4 h-4" />
        </button>

        <button
          type="button"
          aria-label="切换代理模式"
          class="w-9 h-9 rounded-[10px] bg-subtle/85 hover:bg-subtle flex items-center justify-center text-[11px] font-semibold text-ink hover:text-accent transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/40"
          @click="handleCollapsedModeClick"
          @mouseenter="showCollapsedTooltip($event, '代理模式', `${currentModeLabel}（点击切换）`)"
          @mouseleave="hideTooltip"
          @focus="showCollapsedTooltip($event, '代理模式', `${currentModeLabel}（点击切换）`)"
          @blur="hideTooltip"
        >
          {{ currentModeLabel }}
        </button>

        <button
          type="button"
          aria-label="进入轻量模式"
          class="w-9 h-9 rounded-[10px] border border-transparent text-muted hover:text-accent hover:bg-subtle/80 flex items-center justify-center transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/40"
          @click="enterLightweightMode"
          @mouseenter="showCollapsedTooltip($event, '进入轻量模式', '关闭主界面，仅留状态栏图标')"
          @mouseleave="hideTooltip"
          @focus="showCollapsedTooltip($event, '进入轻量模式', '关闭主界面，仅留状态栏图标')"
          @blur="hideTooltip"
        >
          <Feather class="w-4 h-4" />
        </button>
      </div>
    </div>

    <!-- Floating Tooltip -->
    <Teleport to="body">
      <div
        v-if="tooltip"
        role="tooltip"
        class="fixed z-50 pointer-events-none -translate-y-1/2 px-2.5 py-1.5 rounded-lg bg-ink text-surface shadow-md text-[12px] font-medium whitespace-nowrap flex items-center gap-1.5"
        :style="{ left: `${tooltip.x}px`, top: `${tooltip.y}px` }"
      >
        <span>{{ tooltip.label }}</span>
        <span v-if="tooltip.detail" class="text-[11px] opacity-80 font-normal">
          {{ tooltip.detail }}
        </span>
        <kbd
          v-if="tooltip.shortcut"
          class="ml-0.5 px-1.5 py-0.5 rounded bg-surface/15 text-[10px] font-mono leading-none"
        >
          {{ tooltip.shortcut }}
        </kbd>
      </div>
    </Teleport>
  </aside>
</template>
