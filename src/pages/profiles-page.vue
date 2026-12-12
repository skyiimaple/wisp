<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue';
import {
  Check,
  Clock,
  Copy,
  ExternalLink,
  FilePlus2,
  Globe,
  Pencil,
  RefreshCw,
  Trash2,
  Upload,
} from 'lucide-vue-next';
import { useWisp } from '@/store/useWisp';
import { formatBytes, formatExpireDate } from '@/utils/profile-utils';
import { tauriBridge } from '@/api/tauri-bridge';
import type { IProfileMeta } from '@/types';

const AUTO_UPDATE_OPTIONS = [
  { label: '不自动更新', value: 0 },
  { label: '每 1 小时', value: 60 },
  { label: '每 6 小时', value: 360 },
  { label: '每 12 小时', value: 720 },
  { label: '每 24 小时', value: 1440 },
] as const;

const {
  activeTab,
  isCommandPaletteOpen,
  profiles,
  settings,
  isLoading,
  isRemoteMode,
  importSubscriptionUrl,
  importRawYamlProfile,
  updateExistingProfileYaml,
  activateProfile,
  refreshProfile,
  updateAllRemoteProfiles,
  removeProfile,
  saveSettings,
  openUrl,
  showToast,
} = useWisp();

const subscriptionUrl = ref('');
const subscriptionName = ref('');
const formError = ref('');

const showPasteModal = ref(false);
const pasteName = ref('');
const pasteYaml = ref('');
const pasteError = ref('');

const editingProfile = ref<IProfileMeta | null>(null);
const editName = ref('');
const editHomeUrl = ref('');
const editYaml = ref('');
const editError = ref('');

const fileInputRef = ref<HTMLInputElement | null>(null);
const confirmDeleteId = ref<string | null>(null);
let confirmTimer: ReturnType<typeof setTimeout> | null = null;

function handleEscape(event: KeyboardEvent) {
  if (isCommandPaletteOpen.value || event.key !== 'Escape') return;
  if (showPasteModal.value) showPasteModal.value = false;
  if (editingProfile.value) editingProfile.value = null;
}

onMounted(() => {
  window.addEventListener('keydown', handleEscape);
});

onUnmounted(() => {
  if (confirmTimer) clearTimeout(confirmTimer);
  window.removeEventListener('keydown', handleEscape);
});

const remoteProfilesCount = computed(() => profiles.value.filter((p) => Boolean(p.url)).length);

async function handleAutoUpdateIntervalChange(event: Event) {
  const select = event.target as HTMLSelectElement;
  const mins = Number(select.value) || 0;
  await saveSettings(
    {
      ...settings.value,
      autoUpdateIntervalMins: mins,
    },
    false,
  );
}

async function handleImportUrl() {
  formError.value = '';
  const url = subscriptionUrl.value.trim();
  if (!url) {
    formError.value = '请输入以 http:// 或 https:// 开头的订阅链接';
    return;
  }
  try {
    await importSubscriptionUrl(url, subscriptionName.value);
    subscriptionUrl.value = '';
    subscriptionName.value = '';
  } catch (err) {
    formError.value = err instanceof Error ? err.message : String(err);
  }
}

async function handleImportYaml() {
  pasteError.value = '';
  if (!pasteYaml.value.trim()) {
    pasteError.value = '请粘贴有效的 Mihomo YAML 配置内容';
    return;
  }
  try {
    await importRawYamlProfile(pasteName.value, pasteYaml.value);
    showPasteModal.value = false;
    pasteName.value = '';
    pasteYaml.value = '';
  } catch (err) {
    pasteError.value = err instanceof Error ? err.message : String(err);
  }
}

function triggerFileImport() {
  fileInputRef.value?.click();
}

async function handleFileSelected(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  try {
    const content = await file.text();
    const baseName = file.name.replace(/\.(yaml|yml|txt)$/i, '');
    await importRawYamlProfile(baseName, content);
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  } finally {
    input.value = '';
  }
}

async function openEditModal(profile: IProfileMeta) {
  editError.value = '';
  try {
    const raw = await tauriBridge.readProfileRaw(profile.id);
    editingProfile.value = profile;
    editName.value = profile.name;
    editHomeUrl.value = profile.homeUrl ?? '';
    editYaml.value = raw;
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err), 'error');
  }
}

async function handleSaveEdit() {
  if (!editingProfile.value) return;
  editError.value = '';
  const trimmedHomeUrl = editHomeUrl.value.trim();
  if (trimmedHomeUrl && !/^https?:\/\/\S+/i.test(trimmedHomeUrl)) {
    editError.value = '主页链接需以 http:// 或 https:// 开头';
    return;
  }
  try {
    await updateExistingProfileYaml(
      editingProfile.value,
      editName.value,
      editYaml.value,
      trimmedHomeUrl || null,
    );
    editingProfile.value = null;
  } catch (err) {
    editError.value = err instanceof Error ? err.message : String(err);
  }
}

async function handleDeleteClick(id: string) {
  if (confirmDeleteId.value !== id) {
    confirmDeleteId.value = id;
    if (confirmTimer) clearTimeout(confirmTimer);
    confirmTimer = setTimeout(() => {
      confirmDeleteId.value = null;
    }, 3000);
    return;
  }
  confirmDeleteId.value = null;
  if (confirmTimer) clearTimeout(confirmTimer);
  await removeProfile(id);
}

async function copyUrl(url: string) {
  try {
    await navigator.clipboard.writeText(url);
    showToast('已复制订阅链接');
  } catch {
    showToast('复制失败', 'error');
  }
}

function usagePercent(profile: IProfileMeta): number {
  const info = profile.userinfo;
  if (!info || info.total <= 0) return 0;
  return Math.min(100, Math.round(((info.upload + info.download) / info.total) * 100));
}

function formatUpdatedAt(ts: number): string {
  return new Date(ts).toLocaleString('zh-CN', { hour12: false });
}
</script>

<template>
  <div class="h-full flex flex-col">
    <!-- Translucent Sticky Header -->
    <header
      class="h-[54px] shrink-0 px-3.5 md:px-5 border-b border-border bg-surface/85 backdrop-blur-md flex items-center justify-between gap-2"
    >
      <div class="flex items-center gap-2">
        <h1 class="text-[15px] font-semibold text-ink tracking-tight whitespace-nowrap">订阅</h1>
        <span
          class="px-2 py-0.5 rounded-full bg-subtle border border-border text-[11px] text-muted tabular-nums whitespace-nowrap shrink-0"
        >
          {{ profiles.length }} 份
        </span>
      </div>

      <div v-if="!isRemoteMode" class="flex items-center gap-1.5 shrink-0">
        <button
          v-if="remoteProfilesCount > 0"
          type="button"
          :disabled="isLoading"
          title="更新全部远端订阅"
          class="h-8 inline-flex items-center gap-1.5 px-2.5 md:px-3 rounded-xl border border-border bg-surface text-[12px] font-medium text-ink hover:bg-subtle disabled:opacity-50 cursor-pointer whitespace-nowrap shrink-0"
          @click="updateAllRemoteProfiles"
        >
          <RefreshCw class="w-3.5 h-3.5 shrink-0" :class="{ 'animate-spin': isLoading }" />
          <span class="hidden sm:inline">全部更新</span>
        </button>

        <input
          ref="fileInputRef"
          type="file"
          accept=".yaml,.yml,.txt"
          class="hidden"
          @change="handleFileSelected"
        />
        <button
          type="button"
          class="h-8 inline-flex items-center gap-1.5 px-2.5 md:px-3 rounded-xl border border-border bg-surface text-[12px] font-medium text-ink hover:bg-subtle cursor-pointer whitespace-nowrap shrink-0"
          @click="triggerFileImport"
        >
          <Upload class="w-3.5 h-3.5 shrink-0" />
          <span>导入文件</span>
        </button>
        <button
          type="button"
          class="h-8 inline-flex items-center gap-1.5 px-2.5 md:px-3 rounded-xl border border-border bg-surface text-[12px] font-medium text-ink hover:bg-subtle cursor-pointer whitespace-nowrap shrink-0"
          @click="showPasteModal = true"
        >
          <FilePlus2 class="w-3.5 h-3.5 shrink-0" />
          <span>粘贴 YAML</span>
        </button>
      </div>
    </header>

    <!-- Remote Mode Notice -->
    <div v-if="isRemoteMode" class="flex-1 flex items-center justify-center p-6">
      <div class="max-w-md bg-surface border border-border rounded-2xl p-6 text-center space-y-3">
        <h2 class="text-[15px] font-semibold text-ink">当前正在控制远端 Mihomo 后端</h2>
        <p class="text-[12px] text-muted leading-relaxed">
          本机订阅管理仅在控制桌面端内置内核时可用；远端后端请前往「节点 →
          代理集合」直接更新远程节点集合。
        </p>
        <button
          type="button"
          class="h-8 px-4 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover cursor-pointer"
          @click="activeTab = 'proxies'"
        >
          前往节点页
        </button>
      </div>
    </div>

    <div v-else class="flex-1 overflow-y-auto p-3.5 md:p-5 space-y-4">
      <!-- Subscription URL Bar + Auto-Update Policy -->
      <form
        class="bg-surface border border-border rounded-2xl p-4 space-y-3"
        @submit.prevent="handleImportUrl"
      >
        <div class="grid grid-cols-1 sm:grid-cols-[1fr_160px_auto] gap-2">
          <input
            v-model="subscriptionUrl"
            type="url"
            placeholder="https://example.com/subscribe?token=..."
            class="h-9 px-3 text-[13px] bg-canvas border border-border rounded-xl text-ink placeholder:text-muted focus:outline-none focus:border-accent"
          />
          <input
            v-model="subscriptionName"
            type="text"
            placeholder="配置名称（可选）"
            class="h-9 px-3 text-[13px] bg-canvas border border-border rounded-xl text-ink placeholder:text-muted focus:outline-none focus:border-accent"
          />
          <button
            type="submit"
            :disabled="isLoading"
            class="h-9 px-4 rounded-xl bg-accent text-on-accent text-[13px] font-medium hover:bg-accent-hover disabled:opacity-50 cursor-pointer whitespace-nowrap shrink-0"
          >
            {{ isLoading ? '导入中...' : '导入订阅' }}
          </button>
        </div>

        <div
          class="flex flex-wrap items-center justify-between gap-2 pt-1 border-t border-border/60"
        >
          <p v-if="formError" class="text-[12px] text-danger">{{ formError }}</p>
          <span v-else class="text-[11px] text-muted">
            已保存的订阅地址支持直接点击打开浏览器访问
          </span>

          <label class="inline-flex items-center gap-1.5 text-[12px] text-muted ml-auto">
            <Clock class="w-3.5 h-3.5 text-accent" />
            <span>自动更新</span>
            <select
              :value="settings.autoUpdateIntervalMins"
              class="h-7 px-2 rounded-lg border border-border bg-canvas text-[12px] text-ink focus:outline-none focus:border-accent"
              @change="handleAutoUpdateIntervalChange"
            >
              <option v-for="opt in AUTO_UPDATE_OPTIONS" :key="opt.value" :value="opt.value">
                {{ opt.label }}
              </option>
            </select>
          </label>
        </div>
      </form>

      <!-- Profiles List -->
      <div
        v-if="profiles.length === 0"
        class="bg-surface border border-border rounded-2xl p-10 text-center"
      >
        <p class="text-[14px] font-medium text-ink">暂无保存的订阅配置</p>
        <p class="text-[12px] text-muted mt-1.5">
          在上方粘贴机场订阅链接，或导入本地 YAML 文件即可开始使用。
        </p>
      </div>

      <div v-else class="grid grid-cols-1 gap-3">
        <div
          v-for="profile in profiles"
          :key="profile.id"
          class="bg-surface border rounded-2xl p-4 transition-colors"
          :class="
            settings.activeProfileId === profile.id
              ? 'border-accent/70 bg-accent-soft/30 shadow-[0_0_0_1px_color-mix(in_srgb,var(--wisp-accent)_25%,transparent)]'
              : 'border-border hover:border-border-strong'
          "
        >
          <div class="flex flex-col sm:flex-row sm:items-start justify-between gap-3 sm:gap-4">
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-2">
                <h2 class="text-[14px] font-semibold text-ink truncate">{{ profile.name }}</h2>
                <span
                  v-if="settings.activeProfileId === profile.id"
                  class="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-accent text-on-accent text-[11px] font-medium whitespace-nowrap shrink-0"
                >
                  <Check class="w-3 h-3" />
                  使用中
                </span>
              </div>

              <div v-if="profile.homeUrl" class="flex items-center gap-1.5 mt-1 min-w-0">
                <button
                  type="button"
                  :title="`在浏览器中打开主页：${profile.homeUrl}`"
                  class="inline-flex items-center gap-1 text-[11px] text-accent hover:underline truncate max-w-full cursor-pointer text-left"
                  @click="openUrl(profile.homeUrl)"
                >
                  <Globe class="w-3 h-3 shrink-0" />
                  <span class="truncate">{{ profile.homeUrl }}</span>
                  <ExternalLink class="w-3 h-3 shrink-0" />
                </button>
              </div>

              <div
                class="flex flex-wrap items-center gap-x-2.5 gap-y-1 mt-1 text-[11px] text-muted tabular-nums"
              >
                <span>更新于 {{ formatUpdatedAt(profile.updatedAt) }}</span>
                <button
                  v-if="profile.url"
                  type="button"
                  title="复制原始订阅链接"
                  class="inline-flex items-center gap-1 text-muted hover:text-ink cursor-pointer transition-colors"
                  @click="copyUrl(profile.url)"
                >
                  <Copy class="w-3 h-3 shrink-0" />
                  <span>复制订阅链接</span>
                </button>
              </div>
            </div>

            <div class="flex items-center gap-1.5 shrink-0">
              <button
                v-if="settings.activeProfileId !== profile.id"
                type="button"
                :disabled="isLoading"
                class="h-8 px-3 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover disabled:opacity-50 cursor-pointer whitespace-nowrap"
                @click="activateProfile(profile.id)"
              >
                启用
              </button>
              <button
                v-if="profile.url"
                type="button"
                :disabled="isLoading"
                title="更新订阅"
                class="w-8 h-8 inline-flex items-center justify-center rounded-xl border border-border bg-surface text-muted hover:text-ink hover:bg-subtle disabled:opacity-50 cursor-pointer"
                @click="refreshProfile(profile)"
              >
                <RefreshCw class="w-3.5 h-3.5" />
              </button>
              <button
                type="button"
                :disabled="isLoading"
                title="查看或编辑 YAML"
                class="w-8 h-8 inline-flex items-center justify-center rounded-xl border border-border bg-surface text-muted hover:text-ink hover:bg-subtle disabled:opacity-50 cursor-pointer"
                @click="openEditModal(profile)"
              >
                <Pencil class="w-3.5 h-3.5" />
              </button>
              <button
                type="button"
                :disabled="isLoading"
                :title="confirmDeleteId === profile.id ? '再次点击确认删除' : '删除配置'"
                class="h-8 px-2.5 inline-flex items-center justify-center rounded-xl border text-[12px] font-medium transition-colors disabled:opacity-50 cursor-pointer whitespace-nowrap"
                :class="
                  confirmDeleteId === profile.id
                    ? 'border-danger bg-danger text-white'
                    : 'border-border bg-surface text-muted hover:text-danger hover:bg-danger/10'
                "
                @click="handleDeleteClick(profile.id)"
              >
                <span v-if="confirmDeleteId === profile.id">确认删除？</span>
                <Trash2 v-else class="w-3.5 h-3.5" />
              </button>
            </div>
          </div>

          <!-- Subscription Usage Bar -->
          <div v-if="profile.userinfo" class="mt-3.5 pt-3 border-t border-border/70 space-y-1.5">
            <div class="flex items-center justify-between text-[11px] text-muted tabular-nums">
              <span>
                已用 {{ formatBytes(profile.userinfo.upload + profile.userinfo.download) }}
                <template v-if="profile.userinfo.total > 0">
                  / {{ formatBytes(profile.userinfo.total) }}（{{ usagePercent(profile) }}%）
                </template>
              </span>
              <span v-if="formatExpireDate(profile.userinfo.expire)">
                到期 {{ formatExpireDate(profile.userinfo.expire) }}
              </span>
            </div>
            <div
              v-if="profile.userinfo.total > 0"
              class="h-1.5 bg-subtle rounded-full overflow-hidden"
            >
              <div
                class="h-full bg-accent rounded-full transition-all"
                :style="{ width: `${usagePercent(profile)}%` }"
              />
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- Paste YAML Modal -->
    <Transition name="wisp-modal">
      <div
        v-if="showPasteModal"
        class="fixed inset-0 bg-black/40 backdrop-blur-xs flex items-center justify-center p-4 md:p-6 z-50"
        @click.self="showPasteModal = false"
      >
        <div
          class="wisp-modal-panel bg-surface border border-border rounded-2xl w-full max-w-lg p-5 space-y-3 shadow-xl max-h-[90dvh] overflow-y-auto"
        >
          <h3 class="text-[15px] font-semibold text-ink">粘贴 YAML 配置</h3>
          <input
            v-model="pasteName"
            type="text"
            placeholder="配置名称"
            class="w-full px-3 py-2 text-[13px] bg-canvas border border-border rounded-xl text-ink placeholder:text-muted focus:outline-none focus:border-accent"
          />
          <textarea
            v-model="pasteYaml"
            rows="10"
            placeholder="proxies:&#10;  - name: ..."
            class="w-full px-3 py-2 text-[12px] font-mono bg-canvas border border-border rounded-xl text-ink placeholder:text-muted focus:outline-none focus:border-accent"
          />
          <p v-if="pasteError" class="text-[12px] text-danger">{{ pasteError }}</p>
          <div class="flex justify-end gap-2 pt-1">
            <button
              type="button"
              class="h-8 px-3 rounded-xl border border-border text-[12px] font-medium text-muted hover:text-ink hover:bg-subtle cursor-pointer whitespace-nowrap"
              @click="showPasteModal = false"
            >
              取消
            </button>
            <button
              type="button"
              :disabled="isLoading"
              class="h-8 px-3.5 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover disabled:opacity-50 cursor-pointer whitespace-nowrap"
              @click="handleImportYaml"
            >
              保存并启用
            </button>
          </div>
        </div>
      </div>
    </Transition>

    <!-- Edit YAML Modal -->
    <Transition name="wisp-modal">
      <div
        v-if="editingProfile"
        class="fixed inset-0 bg-black/40 backdrop-blur-xs flex items-center justify-center p-4 md:p-6 z-50"
        @click.self="editingProfile = null"
      >
        <div
          class="wisp-modal-panel bg-surface border border-border rounded-2xl w-full max-w-2xl p-5 space-y-3 shadow-xl max-h-[90dvh] overflow-y-auto"
        >
          <h3 class="text-[15px] font-semibold text-ink">查看与编辑配置</h3>
          <input
            v-model="editName"
            type="text"
            placeholder="配置名称"
            class="w-full px-3 py-2 text-[13px] bg-canvas border border-border rounded-xl text-ink placeholder:text-muted focus:outline-none focus:border-accent"
          />
          <input
            v-model="editHomeUrl"
            type="url"
            placeholder="服务商主页链接（可选，如 https://example.com）"
            class="w-full px-3 py-2 text-[12px] bg-canvas border border-border rounded-xl text-ink placeholder:text-muted focus:outline-none focus:border-accent"
          />
          <textarea
            v-model="editYaml"
            rows="14"
            class="w-full px-3 py-2 text-[12px] font-mono bg-canvas border border-border rounded-xl text-ink focus:outline-none focus:border-accent"
          />
          <p v-if="editError" class="text-[12px] text-danger">{{ editError }}</p>
          <div class="flex justify-end gap-2 pt-1">
            <button
              type="button"
              class="h-8 px-3 rounded-xl border border-border text-[12px] font-medium text-muted hover:text-ink hover:bg-subtle cursor-pointer whitespace-nowrap"
              @click="editingProfile = null"
            >
              取消
            </button>
            <button
              type="button"
              :disabled="isLoading"
              class="h-8 px-3.5 rounded-xl bg-accent text-on-accent text-[12px] font-medium hover:bg-accent-hover disabled:opacity-50 cursor-pointer whitespace-nowrap"
              @click="handleSaveEdit"
            >
              保存并应用
            </button>
          </div>
        </div>
      </div>
    </Transition>
  </div>
</template>
