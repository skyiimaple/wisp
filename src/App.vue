<script setup lang="ts">
import { onMounted, onUnmounted } from 'vue';
import AppShell from '@/layouts/AppShell.vue';
import { useWisp } from '@/store/useWisp';
import type { NavTab } from '@/types';

const { activeTab, isCommandPaletteOpen, isRemoteMode, initWisp } = useWisp();

function isEditableElement(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable;
}

function handleGlobalKeydown(event: KeyboardEvent): void {
  if (!(event.metaKey || event.ctrlKey)) return;

  if (event.key.toLowerCase() === 'k') {
    event.preventDefault();
    isCommandPaletteOpen.value = !isCommandPaletteOpen.value;
    return;
  }

  if (isCommandPaletteOpen.value || isEditableElement(event.target)) return;

  const num = Number.parseInt(event.key, 10);
  if (Number.isInteger(num) && num >= 1 && num <= 7) {
    const desktopTabs: NavTab[] = !isRemoteMode.value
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
  <AppShell />
</template>
