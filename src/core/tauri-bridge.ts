import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AppPaths,
  ConnectivityReport,
  ConnectivityTarget,
  CoreReleaseInfo,
  CoreStatus,
  FetchedSubscription,
  ProfileMeta,
  ProxyMode,
  TunPrivilegeStatus,
  WispSettings,
} from '@/types';

export const tauriBridge = {
  getCoreStatus: () => invoke<CoreStatus>('get_core_status'),
  mihomoRequest: <T = unknown>(method: string, path: string, body?: unknown) =>
    invoke<T>('mihomo_request', { method, path, body: body ?? null }),
  startCore: () => invoke<CoreStatus>('start_core'),
  stopCore: () => invoke<CoreStatus>('stop_core'),
  restartCore: () => invoke<CoreStatus>('restart_core'),
  reloadCore: () => invoke<void>('reload_core'),
  detectCorePath: () => invoke<string | null>('detect_core_path'),

  getSettings: () => invoke<WispSettings>('get_settings'),
  updateSettings: (payload: WispSettings) =>
    invoke<WispSettings>('update_settings', { payload }),
  setSystemProxy: (enable: boolean) =>
    invoke<WispSettings>('set_system_proxy', { enable }),
  setMode: (mode: ProxyMode) => invoke<WispSettings>('set_mode', { mode }),

  checkTunPrivilege: () => invoke<TunPrivilegeStatus>('check_tun_privilege'),
  grantTunPrivilege: () => invoke<TunPrivilegeStatus>('grant_tun_privilege'),
  revokeTunPrivilege: () => invoke<TunPrivilegeStatus>('revoke_tun_privilege'),
  setTunEnabled: (enable: boolean) =>
    invoke<WispSettings>('set_tun_enabled', { enable }),
  patchRuntimeConfig: (patch: Record<string, unknown>) =>
    invoke<WispSettings>('patch_runtime_config', { patch }),

  fetchSubscription: (url: string) =>
    invoke<FetchedSubscription>('fetch_subscription', { url }),
  listProfiles: () => invoke<ProfileMeta[]>('list_profiles'),
  saveProfileRaw: (meta: ProfileMeta, rawYaml: string) =>
    invoke<ProfileMeta[]>('save_profile_raw', { meta, rawYaml }),
  readProfileRaw: (id: string) =>
    invoke<string>('read_profile_raw', { id }),
  deleteProfile: (id: string) =>
    invoke<ProfileMeta[]>('delete_profile', { id }),

  writeRuntimeConfig: (yamlContent: string) =>
    invoke<void>('write_runtime_config', { yamlContent }),
  getAppPaths: () => invoke<AppPaths>('get_app_paths'),
  readCoreLog: (maxLines = 80) => invoke<string>('read_core_log', { maxLines }),
  openExternalUrl: (url: string) => invoke<void>('open_external_url', { url }),
  checkConnectivity: (targets: ConnectivityTarget[]) =>
    invoke<ConnectivityReport>('check_connectivity', { targets }),
  setAutoLaunch: (enable: boolean) =>
    invoke<WispSettings>('set_auto_launch', { enable }),
  setSilentStart: (enable: boolean) =>
    invoke<WispSettings>('set_silent_start', { enable }),
  enterLightweightMode: () => invoke<void>('enter_lightweight_mode'),
  setAutoLightweight: (enable: boolean, delayMins?: number) =>
    invoke<WispSettings>('set_auto_lightweight', {
      enable,
      delayMins: delayMins ?? null,
    }),
  checkCoreRelease: () => invoke<CoreReleaseInfo>('check_core_release'),

  onStateChanged: (handler: () => void): Promise<UnlistenFn> =>
    listen('wisp://state-changed', () => handler()),
};
