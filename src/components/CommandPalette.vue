<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue';
import {
  Activity,
  CornerDownLeft,
  Eraser,
  Feather,
  FileCode2,
  GitFork,
  Globe,
  LayoutDashboard,
  Network,
  Palette,
  RefreshCw,
  ScrollText,
  Search,
  Settings,
  ShieldCheck,
  Sparkles,
  Sun,
  Wifi,
} from 'lucide-vue-next';
import TextWithFlags from '@/components/TextWithFlags.vue';
import { THEME_COLORS, THEME_MODES, useTheme } from '@/store/useTheme';
import { useWisp } from '@/store/useWisp';

interface IPaletteAction {
  id: string;
  group: string;
  label: string;
  hint?: string;
  keywords: string;
  icon: typeof Globe;
  swatch?: string;
  run: () => void | Promise<void>;
}

const {
  activeTab,
  isCommandPaletteOpen,
  coreStatus,
  settings,
  displayProxyGroups,
  currentActiveNode,
  isRemoteMode,
  navigateToProxyGroup,
  changeMode,
  toggleSystemProxy,
  toggleTunMode,
  hotPatchConfig,
  flushDnsCache,
  flushFakeIpCache,
  reloadCoreConfig,
  runConnectivityCheck,
  checkCoreUpdate,
  triggerGeoUpgrade,
  enterLightweightMode,
  toggleAutoLightweight,
} = useWisp();

const { resolvedMode, setThemeColor, setThemeMode } = useTheme();

const query = ref('');
const selectedIndex = ref(0);
const inputRef = ref<HTMLInputElement | null>(null);
const itemRefs = new Map<number, HTMLElement>();

function setItemRef(idx: number, el: unknown) {
  if (el instanceof HTMLElement) {
    itemRefs.set(idx, el);
  } else {
    itemRefs.delete(idx);
  }
}

const hasProfilesTab = computed(() => !isRemoteMode.value);

const actions = computed<IPaletteAction[]>(() => {
  const list: IPaletteAction[] = [
    {
      id: 'nav-overview',
      group: '页面导航',
      label: '前往：概览',
      hint: '⌘1',
      keywords: 'overview 概览 首页 流量',
      icon: LayoutDashboard,
      run: () => {
        activeTab.value = 'overview';
      },
    },
    {
      id: 'nav-proxies',
      group: '页面导航',
      label: '前往：节点与策略组',
      hint: '⌘2',
      keywords: 'proxies 节点 策略组 测速',
      icon: Globe,
      run: () => {
        activeTab.value = 'proxies';
      },
    },
    ...(hasProfilesTab.value
      ? [
          {
            id: 'nav-profiles',
            group: '页面导航',
            label: '前往：订阅管理',
            hint: '⌘3',
            keywords: 'profiles 订阅 yaml 配置',
            icon: FileCode2,
            run: () => {
              activeTab.value = 'profiles';
            },
          },
        ]
      : []),
    {
      id: 'nav-rules',
      group: '页面导航',
      label: '前往：分流规则',
      hint: hasProfilesTab.value ? '⌘4' : '⌘3',
      keywords: 'rules 规则 集合',
      icon: GitFork,
      run: () => {
        activeTab.value = 'rules';
      },
    },
    {
      id: 'nav-connections',
      group: '页面导航',
      label: '前往：实时连接',
      hint: hasProfilesTab.value ? '⌘5' : '⌘4',
      keywords: 'connections 连接 流量 断开',
      icon: Activity,
      run: () => {
        activeTab.value = 'connections';
      },
    },
    {
      id: 'nav-logs',
      group: '页面导航',
      label: '前往：实时日志',
      hint: hasProfilesTab.value ? '⌘6' : '⌘5',
      keywords: 'logs 日志 调试',
      icon: ScrollText,
      run: () => {
        activeTab.value = 'logs';
      },
    },
    {
      id: 'nav-settings',
      group: '页面导航',
      label: '前往：设置与主题',
      hint: hasProfilesTab.value ? '⌘7' : '⌘6',
      keywords: 'settings 设置 主题 tun 后端',
      icon: Settings,
      run: () => {
        activeTab.value = 'settings';
      },
    },
    {
      id: 'mode-rule',
      group: '快捷控制',
      label: '切换路由模式：规则模式',
      hint: settings.value.mode === 'rule' ? '当前' : undefined,
      keywords: 'mode rule 规则模式',
      icon: GitFork,
      run: () => changeMode('rule'),
    },
    {
      id: 'mode-global',
      group: '快捷控制',
      label: '切换路由模式：全局模式',
      hint: settings.value.mode === 'global' ? '当前' : undefined,
      keywords: 'mode global 全局模式',
      icon: Globe,
      run: () => changeMode('global'),
    },
    {
      id: 'mode-direct',
      group: '快捷控制',
      label: '切换路由模式：直连模式',
      hint: settings.value.mode === 'direct' ? '当前' : undefined,
      keywords: 'mode direct 直连模式',
      icon: Network,
      run: () => changeMode('direct'),
    },
    {
      id: 'enter-lightweight-mode',
      group: '快捷控制',
      label: '进入轻量模式（关闭主界面）',
      hint: '仅留状态栏',
      keywords: 'lightweight 轻量 托盘 状态栏 关闭主界面 内存',
      icon: Feather,
      run: () => enterLightweightMode(),
    },
    ...(!isRemoteMode.value
      ? [
          {
            id: 'toggle-auto-lightweight',
            group: '快捷控制',
            label: settings.value.autoLightweightMode
              ? '关闭空闲自动轻量模式'
              : '开启空闲自动轻量模式',
            hint: `${settings.value.autoLightweightDelayMins} 分钟`,
            keywords: 'auto lightweight 自动 轻量 空闲 休眠 内存',
            icon: Feather,
            run: () => toggleAutoLightweight(),
          },
        ]
      : []),
    ...(!isRemoteMode.value
      ? [
          {
            id: 'toggle-sysproxy',
            group: '快捷控制',
            label: settings.value.systemProxy ? '关闭系统代理' : '开启系统代理',
            hint: `:${settings.value.mixedPort}`,
            keywords: 'system proxy 系统代理 开关',
            icon: ShieldCheck,
            run: () => toggleSystemProxy(),
          },
        ]
      : []),
    ...(!isRemoteMode.value || coreStatus.value.running
      ? [
          {
            id: 'toggle-tun',
            group: '快捷控制',
            label: settings.value.tunEnabled ? '关闭 TUN 虚拟网卡' : '开启 TUN 虚拟网卡',
            hint: settings.value.tunStack,
            keywords: 'tun 虚拟网卡 接管',
            icon: Network,
            run: () => toggleTunMode(),
          },
        ]
      : []),
  ];

  if (coreStatus.value.running) {
    list.push(
      {
        id: 'toggle-ipv6',
        group: '快捷控制',
        label: settings.value.ipv6 ? '关闭 IPv6 流量' : '开启 IPv6 流量',
        keywords: 'ipv6 热开关',
        icon: Network,
        run: () => hotPatchConfig({ ipv6: !settings.value.ipv6 }),
      },
      {
        id: 'flush-dns',
        group: '快捷控制',
        label: '清除 DNS 缓存',
        keywords: 'flush dns 缓存',
        icon: Eraser,
        run: () => flushDnsCache(),
      },
      {
        id: 'flush-fakeip',
        group: '快捷控制',
        label: '清除 FakeIP 缓存',
        keywords: 'flush fakeip 缓存',
        icon: Sparkles,
        run: () => flushFakeIpCache(),
      },
      {
        id: 'reload-config',
        group: '快捷控制',
        label: '重载核心配置',
        keywords: 'reload 重载 配置',
        icon: RefreshCw,
        run: () => reloadCoreConfig(),
      },
      {
        id: 'check-connectivity',
        group: '快捷控制',
        label: '检测出口 IP 与站点连通性',
        keywords: 'connectivity ip 测速 连通性',
        icon: Wifi,
        run: () => {
          activeTab.value = 'overview';
          return runConnectivityCheck();
        },
      },
      {
        id: 'upgrade-geo',
        group: '快捷控制',
        label: '更新 GeoIP / GeoSite 数据库',
        keywords: 'geo upgrade 更新 数据库',
        icon: RefreshCw,
        run: () => triggerGeoUpgrade(),
      },
    );
  }

  list.push({
    id: 'check-core-update',
    group: '快捷控制',
    label: '检查 Mihomo 内核最新版本',
    keywords: 'update release 检查 内核 更新',
    icon: RefreshCw,
    run: () => checkCoreUpdate(true),
  });

  for (const color of THEME_COLORS) {
    list.push({
      id: `theme-color-${color.id}`,
      group: '主题与外观',
      label: `切换主题色：${color.label}`,
      keywords: `theme color 主题色 ${color.id} ${color.label}`,
      icon: Palette,
      swatch: resolvedMode.value === 'dark' ? color.darkSwatch : color.swatch,
      run: () => setThemeColor(color.id),
    });
  }

  for (const mode of THEME_MODES) {
    list.push({
      id: `theme-mode-${mode.id}`,
      group: '主题与外观',
      label: `切换外观模式：${mode.label}`,
      keywords: `appearance mode 外观 ${mode.id} ${mode.label}`,
      icon: Sun,
      run: () => setThemeMode(mode.id),
    });
  }

  for (const group of displayProxyGroups.value.slice(0, 12)) {
    const isActiveGroup =
      currentActiveNode.value.mode !== 'direct'
      && currentActiveNode.value.leafGroupName === group.name;
    list.push({
      id: `group-${group.name}`,
      group: '策略组跳转',
      label: `定位策略组：${group.name}`,
      hint: isActiveGroup ? currentActiveNode.value.leafName : undefined,
      keywords: `group proxy 策略组 ${group.name} ${isActiveGroup ? currentActiveNode.value.leafName : ''}`,
      icon: Globe,
      run: () => navigateToProxyGroup(group.name),
    });
  }

  return list;
});

const filteredActions = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return actions.value.slice(0, 18);
  return actions.value.filter(
    (item) =>
      item.label.toLowerCase().includes(q) ||
      item.group.toLowerCase().includes(q) ||
      item.keywords.toLowerCase().includes(q),
  );
});

watch(isCommandPaletteOpen, async (open) => {
  if (open) {
    query.value = '';
    selectedIndex.value = 0;
    await nextTick();
    inputRef.value?.focus();
  }
});

watch(filteredActions, (list) => {
  if (selectedIndex.value >= list.length) {
    selectedIndex.value = Math.max(0, list.length - 1);
  }
});

watch(selectedIndex, async (idx) => {
  if (!isCommandPaletteOpen.value) return;
  await nextTick();
  itemRefs.get(idx)?.scrollIntoView({ block: 'nearest' });
});

function closePalette() {
  isCommandPaletteOpen.value = false;
}

function executeAction(item: IPaletteAction) {
  closePalette();
  void item.run();
}

function handleKeydown(event: KeyboardEvent) {
  if (!isCommandPaletteOpen.value) return;
  if (event.key === 'Escape') {
    event.preventDefault();
    event.stopPropagation();
    closePalette();
    return;
  }
  if (filteredActions.value.length === 0) return;

  if (event.key === 'ArrowDown') {
    event.preventDefault();
    event.stopPropagation();
    selectedIndex.value = (selectedIndex.value + 1) % filteredActions.value.length;
  } else if (event.key === 'ArrowUp') {
    event.preventDefault();
    event.stopPropagation();
    selectedIndex.value =
      (selectedIndex.value - 1 + filteredActions.value.length) % filteredActions.value.length;
  } else if (event.key === 'Enter') {
    event.preventDefault();
    event.stopPropagation();
    const chosen = filteredActions.value[selectedIndex.value];
    if (chosen) executeAction(chosen);
  }
}

onMounted(() => {
  window.addEventListener('keydown', handleKeydown);
});

onUnmounted(() => {
  window.removeEventListener('keydown', handleKeydown);
});
</script>

<template>
  <Transition name="wisp-modal">
    <div
      v-if="isCommandPaletteOpen"
      class="fixed inset-0 z-50 bg-black/45 backdrop-blur-xs flex items-start justify-center pt-[12vh] px-4"
      @click.self="closePalette"
    >
      <div
        class="wisp-modal-panel bg-surface border border-border rounded-2xl w-full max-w-lg shadow-2xl overflow-hidden flex flex-col max-h-[70dvh]"
      >
        <div class="px-3.5 py-2.5 border-b border-border flex items-center gap-2.5">
          <Search class="w-4 h-4 text-accent shrink-0" />
          <input
            ref="inputRef"
            v-model="query"
            type="text"
            placeholder="输入命令、页面、主题或策略组名称..."
            class="flex-1 bg-transparent text-[13px] text-ink placeholder:text-muted focus:outline-none"
          />
          <kbd
            class="px-1.5 py-0.5 rounded bg-subtle border border-border text-[10px] font-mono text-muted"
          >
            ESC
          </kbd>
        </div>

        <div class="flex-1 overflow-y-auto p-1.5 space-y-0.5">
          <div v-if="filteredActions.length === 0" class="py-10 text-center text-[12px] text-muted">
            没有匹配的命令
          </div>

          <button
            v-for="(item, idx) in filteredActions"
            :key="item.id"
            :ref="(el) => setItemRef(idx, el)"
            type="button"
            class="w-full px-3 py-2 rounded-xl flex items-center justify-between gap-3 text-left transition-colors cursor-pointer"
            :class="idx === selectedIndex ? 'bg-accent-soft text-ink' : 'text-ink hover:bg-canvas'"
            @mouseenter="selectedIndex = idx"
            @click="executeAction(item)"
          >
            <div class="flex items-center gap-2.5 min-w-0">
              <span
                v-if="item.swatch"
                class="w-3.5 h-3.5 rounded-full shrink-0"
                :style="{ backgroundColor: item.swatch }"
              />
              <component
                :is="item.icon"
                v-else
                class="w-4 h-4 shrink-0"
                :class="idx === selectedIndex ? 'text-accent' : 'text-muted'"
              />
              <div class="min-w-0">
                <div class="text-[13px] font-medium truncate">{{ item.label }}</div>
                <div class="text-[10px] text-muted">{{ item.group }}</div>
              </div>
            </div>

            <div class="flex items-center gap-1.5 shrink-0">
              <TextWithFlags
                v-if="item.hint"
                :text="item.hint"
                class="px-2 py-0.5 rounded-full bg-subtle text-[10px] font-mono text-muted max-w-[120px] truncate"
              />
              <CornerDownLeft v-if="idx === selectedIndex" class="w-3.5 h-3.5 text-accent" />
            </div>
          </button>
        </div>

        <div
          class="px-3.5 py-2 border-t border-border bg-canvas/70 flex items-center justify-between text-[11px] text-muted"
        >
          <span>↑↓ 选择 · Enter 执行</span>
          <span>⌘/Ctrl + K 呼出面板</span>
        </div>
      </div>
    </div>
  </Transition>
</template>
