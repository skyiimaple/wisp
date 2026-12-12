import { defineAsyncComponent, type Component } from 'vue';
import type { NavTab } from '@/types';

export const pageComponents: Record<NavTab, Component> = {
  overview: defineAsyncComponent(() => import('@/pages/overview-page.vue')),
  proxies: defineAsyncComponent(() => import('@/pages/proxies-page.vue')),
  profiles: defineAsyncComponent(() => import('@/pages/profiles-page.vue')),
  rules: defineAsyncComponent(() => import('@/pages/rules-page.vue')),
  connections: defineAsyncComponent(() => import('@/pages/connections-page.vue')),
  logs: defineAsyncComponent(() => import('@/pages/logs-page.vue')),
  settings: defineAsyncComponent(() => import('@/pages/settings-page.vue')),
};
