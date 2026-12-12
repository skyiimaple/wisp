import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  IAppPaths,
  IConnectivityReport,
  IConnectivityTarget,
  ICoreReleaseInfo,
  ICoreStatus,
  IFetchedSubscription,
  IProfileMeta,
  ProxyMode,
  ITunPrivilegeStatus,
  IWispSettings,
} from '@/types';

export const tauriBridge = {
  getCoreStatus: () => invoke<ICoreStatus>('get_core_status'),
  mihomoRequest: <T = unknown>(method: string, path: string, body?: unknown) =>
    invoke<T>('mihomo_request', { method, path, body: body ?? null }),
  startCore: () => invoke<ICoreStatus>('start_core'),
  stopCore: () => invoke<ICoreStatus>('stop_core'),
  restartCore: () => invoke<ICoreStatus>('restart_core'),
  reloadCore: () => invoke<void>('reload_core'),
  detectCorePath: () => invoke<string | null>('detect_core_path'),

  getSettings: () => invoke<IWispSettings>('get_settings'),
  updateSettings: (payload: IWispSettings) => invoke<IWispSettings>('update_settings', { payload }),
  setSystemProxy: (enable: boolean) => invoke<IWispSettings>('set_system_proxy', { enable }),
  setMode: (mode: ProxyMode) => invoke<IWispSettings>('set_mode', { mode }),

  checkTunPrivilege: () => invoke<ITunPrivilegeStatus>('check_tun_privilege'),
  grantTunPrivilege: () => invoke<ITunPrivilegeStatus>('grant_tun_privilege'),
  revokeTunPrivilege: () => invoke<ITunPrivilegeStatus>('revoke_tun_privilege'),
  setTunEnabled: (enable: boolean) => invoke<IWispSettings>('set_tun_enabled', { enable }),
  patchRuntimeConfig: (patch: Record<string, unknown>) =>
    invoke<IWispSettings>('patch_runtime_config', { patch }),

  fetchSubscription: (url: string) => invoke<IFetchedSubscription>('fetch_subscription', { url }),
  listProfiles: () => invoke<IProfileMeta[]>('list_profiles'),
  saveProfileRaw: (meta: IProfileMeta, rawYaml: string) =>
    invoke<IProfileMeta[]>('save_profile_raw', { meta, rawYaml }),
  readProfileRaw: (id: string) => invoke<string>('read_profile_raw', { id }),
  deleteProfile: (id: string) => invoke<IProfileMeta[]>('delete_profile', { id }),

  writeRuntimeConfig: (yamlContent: string) =>
    invoke<void>('write_runtime_config', { yamlContent }),
  getAppPaths: () => invoke<IAppPaths>('get_app_paths'),
  readCoreLog: (maxLines = 80) => invoke<string>('read_core_log', { maxLines }),
  openExternalUrl: (url: string) => invoke<void>('open_external_url', { url }),
  checkConnectivity: (targets: IConnectivityTarget[]) =>
    invoke<IConnectivityReport>('check_connectivity', { targets }),
  setAutoLaunch: (enable: boolean) => invoke<IWispSettings>('set_auto_launch', { enable }),
  setSilentStart: (enable: boolean) => invoke<IWispSettings>('set_silent_start', { enable }),
  enterLightweightMode: () => invoke<void>('enter_lightweight_mode'),
  setAutoLightweight: (enable: boolean, delayMins?: number) =>
    invoke<IWispSettings>('set_auto_lightweight', {
      enable,
      delayMins: delayMins ?? null,
    }),
  checkCoreRelease: () => invoke<ICoreReleaseInfo>('check_core_release'),
  loadBackendSecrets: () => invoke<Array<{ id: string; secret: string }>>('load_backend_secrets'),
  saveBackendSecrets: (secrets: Array<{ id: string; secret: string }>) =>
    invoke<void>('save_backend_secrets', { secrets }),

  onStateChanged: (handler: () => void): Promise<UnlistenFn> =>
    listen('wisp://state-changed', () => handler()),
};
