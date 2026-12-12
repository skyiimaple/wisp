import { computed, ref, type Ref } from 'vue';
import { VIRTUAL_LIST_THRESHOLD } from '@/constants/storage';

export function useVirtualWindow(itemCount: Ref<number>, itemHeight: Ref<number> | number) {
  const scrollTop = ref(0);
  const viewportHeight = ref(640);
  const overscan = 8;
  const height = computed(() => (typeof itemHeight === 'number' ? itemHeight : itemHeight.value));

  function onScroll(event: Event): void {
    const element = event.currentTarget;
    if (!(element instanceof HTMLElement)) return;
    scrollTop.value = element.scrollTop;
    viewportHeight.value = element.clientHeight;
  }

  const enabled = computed(() => itemCount.value > VIRTUAL_LIST_THRESHOLD);
  const start = computed(() => {
    if (!enabled.value) return 0;
    return Math.max(0, Math.floor(scrollTop.value / height.value) - overscan);
  });
  const end = computed(() => {
    if (!enabled.value) return itemCount.value;
    const visibleCount = Math.ceil(viewportHeight.value / height.value) + overscan * 2;
    return Math.min(itemCount.value, start.value + visibleCount);
  });
  const topSpacer = computed(() => (enabled.value ? start.value * height.value : 0));
  const bottomSpacer = computed(() =>
    enabled.value ? Math.max(0, (itemCount.value - end.value) * height.value) : 0,
  );

  return { onScroll, start, end, topSpacer, bottomSpacer };
}
