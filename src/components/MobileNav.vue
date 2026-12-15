<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue';
import {
  Activity,
  FileCode2,
  GitFork,
  Globe,
  LayoutDashboard,
  Menu,
  Monitor,
  Moon,
  Network,
  ScrollText,
  Search,
  Settings,
  ShieldCheck,
  Sun,
  X,
} from 'lucide-vue-next';
import TextWithFlags from '@/components/TextWithFlags.vue';
import WispLogo from '@/components/WispLogo.vue';
import { THEME_COLORS, THEME_MODES, useTheme } from '@/store/useTheme';
import { useWisp } from '@/store/useWisp';
import type { NavTab, ProxyMode } from '@/types';

const drawerOpen = ref(false);

const {
  activeTab,
  isCommandPaletteOpen,
  coreStatus,
  currentActiveNode,
  settings,
  activeProfile,
  isRemoteMode,
  activeBackend,
  toggleSystemProxy,
  toggleTunMode,
  changeMode,
} = useWisp();

const { themeColor, themeMode, resolvedMode, setThemeColor, setThemeMode } = useTheme();

const primaryTabs: { id: NavTab; label: string; icon: typeof Globe }[] = [
  { id: 'overview', label: '概览', icon: LayoutDashboard },
  { id: 'proxies', label: '节点', icon: Globe },
  { id: 'rules', label: '规则', icon: GitFork },
  { id: 'connections', label: '连接', icon: Activity },
];

const secondaryTabs = computed<{ id: NavTab; label: string; icon: typeof Globe }[]>(() => {
  const list: { id: NavTab; label: string; icon: typeof Globe }[] = [
    { id: 'profiles', label: '订阅', icon: FileCode2 },
    { id: 'logs', label: '日志', icon: ScrollText },
    { id: 'settings', label: '设置', icon: Settings },
  ];
  return !isRemoteMode.value ? list : list.filter((item) => item.id !== 'profiles');
});

const modes: { id: ProxyMode; label: string }[] = [
  { id: 'rule', label: '规则' },
  { id: 'global', label: '全局' },
  { id: 'direct', label: '直连' },
];

const isSecondaryActive = computed(() => secondaryTabs.value.some((t) => t.id === activeTab.value));

function selectTab(tab: NavTab) {
  activeTab.value = tab;
  drawerOpen.value = false;
}

function handleEscape(event: KeyboardEvent) {
  if (isCommandPaletteOpen.value) return;
  if (event.key === 'Escape' && drawerOpen.value) {
    drawerOpen.value = false;
  }
}

onMounted(() => {
  window.addEventListener('keydown', handleEscape);
});

onUnmounted(() => {
  window.removeEventListener('keydown', handleEscape);
});
</script>

<template>
  <!-- Mobile Bottom Dock -->
  <nav
    class="md:hidden shrink-0 bg-surface/92 backdrop-blur-md border-t border-border pb-safe select-none z-40"
    aria-label="移动端主导航"
  >
    <div class="grid grid-cols-5 h-14 px-1.5 items-center">
      <button
        v-for="tab in primaryTabs"
        :key="tab.id"
        type="button"
        class="h-11 rounded-xl flex flex-col items-center justify-center gap-0.5 text-[10px] transition-colors cursor-pointer"
        :class="activeTab === tab.id ? 'text-accent font-semibold' : 'text-muted hover:text-ink'"
        @click="selectTab(tab.id)"
      >
        <div
          class="px-3 py-0.5 rounded-full transition-colors"
          :class="activeTab === tab.id ? 'bg-accent-soft' : ''"
        >
          <component :is="tab.icon" class="w-4 h-4" />
        </div>
        <span>{{ tab.label }}</span>
      </button>

      <button
        type="button"
        class="h-11 rounded-xl flex flex-col items-center justify-center gap-0.5 text-[10px] transition-colors cursor-pointer"
        :class="
          drawerOpen || isSecondaryActive
            ? 'text-accent font-semibold'
            : 'text-muted hover:text-ink'
        "
        @click="drawerOpen = !drawerOpen"
      >
        <div
          class="px-3 py-0.5 rounded-full transition-colors"
          :class="drawerOpen || isSecondaryActive ? 'bg-accent-soft' : ''"
        >
          <Menu class="w-4 h-4" />
        </div>
        <span>更多</span>
      </button>
    </div>
  </nav>

  <!-- Mobile Slide-up Drawer Sheet -->
  <Transition name="wisp-sheet">
    <div
      v-if="drawerOpen"
      class="md:hidden fixed inset-0 z-50 bg-black/45 backdrop-blur-xs flex items-end"
      @click.self="drawerOpen = false"
    >
      <div
        class="wisp-sheet-panel w-full bg-surface border-t border-border rounded-t-3xl p-4 pb-safe shadow-2xl space-y-4 max-h-[85dvh] overflow-y-auto"
      >
        <div class="flex items-center justify-between gap-3">
          <div class="flex items-center gap-2.5 min-w-0">
            <WispLogo class="w-7 h-7 rounded-[9px] shrink-0" />
            <div class="min-w-0">
              <div class="flex items-center gap-2">
                <span class="text-[14px] font-semibold text-ink">Wisp</span>
                <span
                  class="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-medium"
                  :class="
                    coreStatus.running ? 'bg-accent-soft text-accent' : 'bg-subtle text-muted'
                  "
                >
                  <span
                    class="w-1.5 h-1.5 rounded-full"
                    :class="coreStatus.running ? 'bg-fast' : 'bg-danger'"
                  />
                  {{ coreStatus.running ? (isRemoteMode ? '远端已连' : '运行中') : '未启动' }}
                </span>
              </div>
              <div class="text-[11px] text-muted truncate">
                <TextWithFlags
                  v-if="coreStatus.running"
                  :text="`节点 · ${currentActiveNode.leafName}`"
                />
                <template v-else-if="isRemoteMode">
                  {{ activeBackend ? `后端 · ${activeBackend.name}` : '未配置远端后端' }}
                </template>
                <template v-else>
                  {{ activeProfile ? `配置 · ${activeProfile.name}` : '未启用订阅配置' }}
                </template>
              </div>
            </div>
          </div>

          <div class="flex items-center gap-1.5 shrink-0">
            <button
              type="button"
              title="打开命令面板"
              class="w-8 h-8 rounded-xl border border-border bg-canvas inline-flex items-center justify-center text-muted hover:text-ink cursor-pointer"
              @click="
                drawerOpen = false;
                isCommandPaletteOpen = true;
              "
            >
              <Search class="w-4 h-4" />
            </button>
            <button
              type="button"
              class="w-8 h-8 rounded-xl border border-border bg-canvas inline-flex items-center justify-center text-muted hover:text-ink cursor-pointer"
              @click="drawerOpen = false"
            >
              <X class="w-4 h-4" />
            </button>
          </div>
        </div>

        <!-- Secondary Navigation Tiles -->
        <div class="grid gap-2" :class="secondaryTabs.length === 3 ? 'grid-cols-3' : 'grid-cols-2'">
          <button
            v-for="tab in secondaryTabs"
            :key="tab.id"
            type="button"
            class="flex flex-col items-center justify-center gap-1.5 py-3 rounded-2xl border transition-all cursor-pointer"
            :class="
              activeTab === tab.id
                ? 'bg-accent text-on-accent border-accent shadow-xs'
                : 'bg-canvas border-border text-ink hover:border-border-strong'
            "
            @click="selectTab(tab.id)"
          >
            <component :is="tab.icon" class="w-4 h-4" />
            <span class="text-[12px] font-medium">{{ tab.label }}</span>
          </button>
        </div>

        <!-- System Proxy, TUN & Proxy Mode -->
        <div class="bg-canvas border border-border rounded-2xl p-3 space-y-3">
          <div v-if="!isRemoteMode" class="flex items-center justify-between gap-3">
            <div class="flex items-center gap-2.5 min-w-0">
              <div
                class="w-8 h-8 rounded-xl flex items-center justify-center shrink-0"
                :class="
                  settings.systemProxy ? 'bg-accent-soft text-accent' : 'bg-subtle text-muted'
                "
              >
                <ShieldCheck class="w-4 h-4" />
              </div>
              <div class="min-w-0">
                <div class="text-[13px] font-medium text-ink">系统代理</div>
                <div class="text-[11px] font-mono text-muted">
                  127.0.0.1:{{ settings.mixedPort }}
                </div>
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
            class="flex items-center justify-between gap-3"
            :class="{ 'pt-2.5 border-t border-border/70': !isRemoteMode }"
          >
            <div class="flex items-center gap-2.5 min-w-0">
              <div
                class="w-8 h-8 rounded-xl flex items-center justify-center shrink-0"
                :class="settings.tunEnabled ? 'bg-accent-soft text-accent' : 'bg-subtle text-muted'"
              >
                <Network class="w-4 h-4" />
              </div>
              <div class="min-w-0">
                <div class="text-[13px] font-medium text-ink">TUN 虚拟网卡</div>
                <div class="text-[11px] text-muted">
                  {{ settings.tunEnabled ? `${settings.tunStack} · 已接管` : '全流量接管模式' }}
                </div>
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

          <div class="bg-subtle p-1 rounded-xl grid grid-cols-3 gap-1">
            <button
              v-for="mode in modes"
              :key="mode.id"
              type="button"
              class="h-8 rounded-lg text-[12px] transition-all cursor-pointer"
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

        <!-- Theme Color & Appearance Switcher -->
        <div class="bg-canvas border border-border rounded-2xl p-3 space-y-3">
          <div class="flex items-center justify-between">
            <span class="text-[12px] font-medium text-ink">主题色</span>
            <div class="flex items-center gap-2">
              <button
                v-for="color in THEME_COLORS"
                :key="color.id"
                type="button"
                :title="color.label"
                class="w-5 h-5 rounded-full transition-transform cursor-pointer"
                :class="
                  themeColor === color.id
                    ? 'ring-2 ring-offset-2 ring-accent ring-offset-canvas scale-105'
                    : 'opacity-85'
                "
                :style="{
                  backgroundColor: resolvedMode === 'dark' ? color.darkSwatch : color.swatch,
                }"
                @click="setThemeColor(color.id)"
              />
            </div>
          </div>

          <div class="bg-subtle p-1 rounded-xl grid grid-cols-3 gap-1">
            <button
              v-for="mode in THEME_MODES"
              :key="mode.id"
              type="button"
              class="h-8 inline-flex items-center justify-center gap-1 rounded-lg text-[12px] transition-all cursor-pointer"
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
      </div>
    </div>
  </Transition>
</template>
