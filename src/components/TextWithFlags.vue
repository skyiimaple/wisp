<script setup lang="ts">
import { computed, ref } from 'vue';
import { getFlagDataUrl, splitTextWithFlags } from '@/utils/flag-emoji';

const props = defineProps<{
  text: string;
}>();

const segments = computed(() => splitTextWithFlags(props.text));
const broken = ref(new Set<number>());

function flagSrc(code: string): string | null {
  return getFlagDataUrl(code);
}

function markBroken(index: number) {
  const next = new Set(broken.value);
  next.add(index);
  broken.value = next;
}
</script>

<template>
  <span :title="text">
    <template v-for="(seg, i) in segments" :key="i">
      <img
        v-if="seg.type === 'flag' && flagSrc(seg.code) && !broken.has(i)"
        :src="flagSrc(seg.code)!"
        :alt="seg.code"
        class="inline-block h-[1em] w-auto align-[-0.15em] mx-[0.06em] rounded-[1px]"
        width="14"
        height="10"
        draggable="false"
        @error="markBroken(i)"
      />
      <span
        v-else-if="seg.type === 'flag'"
        class="inline-block text-[0.72em] font-semibold leading-none px-1 py-0.5 mx-[0.06em] rounded align-[0.05em] bg-subtle text-muted"
      >
        {{ seg.code }}
      </span>
      <template v-else>{{ seg.value }}</template>
    </template>
  </span>
</template>
