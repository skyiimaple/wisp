<script setup lang="ts">
import AppSidebar from '@/components/AppSidebar.vue';
import CommandPalette from '@/components/CommandPalette.vue';
import MobileNav from '@/components/MobileNav.vue';
import { pageComponents } from '@/router/tabs';
import { useWisp } from '@/store/useWisp';

const { activeTab, toastMessage } = useWisp();
</script>

<template>
  <div class="h-dvh w-screen flex flex-col md:flex-row overflow-hidden bg-canvas text-ink">
    <AppSidebar />

    <main class="flex-1 min-w-0 min-h-0 overflow-hidden wisp-ambient">
      <component :is="pageComponents[activeTab]" />
    </main>

    <MobileNav />
    <CommandPalette />

    <Transition name="wisp-toast">
      <div
        v-if="toastMessage"
        class="fixed bottom-20 md:bottom-4 right-4 z-50 flex items-center gap-2 px-3.5 py-2.5 rounded-xl border bg-surface/95 backdrop-blur-md text-[12px] font-medium shadow-lg max-w-[calc(100vw-2rem)]"
        :class="
          toastMessage.tone === 'error' ? 'border-danger/50 text-danger' : 'border-border text-ink'
        "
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
