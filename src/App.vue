<script setup lang="ts">
import { onMounted, onUnmounted } from 'vue';
import CommandPalette from '@/components/CommandPalette.vue';
import MobileNav from '@/components/MobileNav.vue';
import Sidebar from '@/components/Sidebar.vue';
import { useWisp } from '@/composables/useWisp';
import ConnectionsPage from '@/pages/ConnectionsPage.vue';
import LogsPage from '@/pages/LogsPage.vue';
import OverviewPage from '@/pages/OverviewPage.vue';
import ProfilesPage from '@/pages/ProfilesPage.vue';
import ProxiesPage from '@/pages/ProxiesPage.vue';
import RulesPage from '@/pages/RulesPage.vue';
import SettingsPage from '@/pages/SettingsPage.vue';
import type { NavTab } from '@/types';

const {
  activeTab,
  commandPaletteOpen,
  toastMessage,
  isRemoteMode,
  initWisp,
} = useWisp();

function isEditableElement(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return (
    tag === 'INPUT'
    || tag === 'TEXTAREA'
    || tag === 'SELECT'
    || target.isContentEditable
  );
}

function handleGlobalKeydown(event: KeyboardEvent) {
  if (!(event.metaKey || event.ctrlKey)) return;

  if (event.key.toLowerCase() === 'k') {
    event.preventDefault();
    commandPaletteOpen.value = !commandPaletteOpen.value;
    return;
  }

  if (commandPaletteOpen.value || isEditableElement(event.target)) return;

  const num = Number.parseInt(event.key, 10);
  if (Number.isInteger(num) && num >= 1 && num <= 7) {
    const desktopTabs: NavTab[] =
      !isRemoteMode.value
        ? ['overview', 'proxies', 'profiles', 'rules', 'connections', 'logs', 'settings']
        : ['overview', 'proxies', 'rules', 'connections', 'logs', 'settings'];
    const target = desktopTabs[num - 1];
    if (target) {
      event.preventDefault();
      activeTab.value = target;
    }
  }
}

onMounted(() => {
  void initWisp();
  window.addEventListener('keydown', handleGlobalKeydown);
});

onUnmounted(() => {
  window.removeEventListener('keydown', handleGlobalKeydown);
});
</script>

<template>
  <div class="h-dvh w-screen flex flex-col md:flex-row overflow-hidden bg-canvas text-ink">
    <Sidebar />

    <main class="flex-1 min-w-0 min-h-0 overflow-hidden wisp-ambient">
      <OverviewPage v-if="activeTab === 'overview'" />
      <ProxiesPage v-else-if="activeTab === 'proxies'" />
      <ProfilesPage v-else-if="activeTab === 'profiles'" />
      <RulesPage v-else-if="activeTab === 'rules'" />
      <ConnectionsPage v-else-if="activeTab === 'connections'" />
      <LogsPage v-else-if="activeTab === 'logs'" />
      <SettingsPage v-else />
    </main>

    <MobileNav />
    <CommandPalette />

    <Transition name="wisp-toast">
      <div
        v-if="toastMessage"
        class="fixed bottom-20 md:bottom-4 right-4 z-50 flex items-center gap-2 px-3.5 py-2.5 rounded-xl border bg-surface/95 backdrop-blur-md text-[12px] font-medium shadow-lg max-w-[calc(100vw-2rem)]"
        :class="toastMessage.tone === 'error'
          ? 'border-danger/50 text-danger'
          : 'border-border text-ink'"
      >
        <span
          class="w-2 h-2 rounded-full shrink-0"
          :class="toastMessage.tone === 'error' ? 'bg-danger' : 'bg-accent'"
        />
        <span class="truncate">{{ toastMessage.text }}</span>
      </div>
    </Transition>
  </div>
</template>
