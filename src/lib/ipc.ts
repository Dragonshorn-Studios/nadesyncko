import { invoke } from '@tauri-apps/api/core';
import type { Bootstrap, DaemonStatus, EngineStatus, NewDevice, NewFolder, Settings, SyncSnapshot, UpdateInfo } from '../types';
import { demoBootstrap, demoSync } from './demo';

export const isTauri = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

let browserState = demoBootstrap();

const delay = () => new Promise((resolve) => window.setTimeout(resolve, 70));

function offlineSync(): SyncSnapshot {
  return { ...structuredClone(demoSync), online: false, myDeviceId: '', version: null, uptime: 0, folders: [], devices: [], totalInBytes: 0, totalOutBytes: 0, overallCompletion: 0, errors: [], pendingDevices: {}, pendingFolders: {}, restartRequired: false, updatedAtUnix: Math.floor(Date.now() / 1000) };
}

async function call<T>(name: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri()) return invoke<T>(name, args);
  await delay();
  switch (name) {
    case 'get_bootstrap': return structuredClone(browserState) as T;
    case 'save_settings':
      browserState.settings = structuredClone(args?.settings as Settings);
      return structuredClone(browserState.settings) as T;
    case 'engine_status': return structuredClone(browserState.engine) as T;
    case 'engine_check_updates':
      browserState.engine.latestVersion = 'v2.1.7';
      browserState.engine.updateAvailable = null;
      return null as T;
    case 'engine_install':
      browserState.engine = { ...browserState.engine, busy: false, managedVersion: 'v2.1.7', latestVersion: 'v2.1.7', updateAvailable: null, binary: { path: 'C:/Users/demo/AppData/Local/Nadesyncko-dev/engine/versions/v2.1.7/syncthing.exe', source: 'managed', version: 'v2.1.7' } };
      return 'v2.1.7' as T;
    case 'daemon_start':
      browserState.daemon = { ...browserState.daemon, phase: 'online', pid: 21844, apiUrl: `http://127.0.0.1:${browserState.settings.guiPort}`, startedAtUnix: Math.floor(Date.now() / 1000), lastError: null };
      browserState.sync = structuredClone(demoSync);
      return structuredClone(browserState.daemon) as T;
    case 'daemon_stop':
      browserState.daemon = { ...browserState.daemon, phase: 'stopped', pid: null, apiUrl: null, startedAtUnix: null };
      browserState.sync = offlineSync();
      return structuredClone(browserState.daemon) as T;
    case 'daemon_restart':
      browserState.daemon = { ...browserState.daemon, phase: 'online', pid: 21844, apiUrl: `http://127.0.0.1:${browserState.settings.guiPort}`, startedAtUnix: Math.floor(Date.now() / 1000), lastError: null };
      browserState.sync = structuredClone(demoSync);
      return structuredClone(browserState.daemon) as T;
    case 'sync_refresh': return structuredClone(browserState.sync) as T;
    case 'scan_folder': return undefined as T;
    case 'pause_all':
      browserState.sync.devices = browserState.sync.devices.map((device) => ({ ...device, paused: true }));
      return undefined as T;
    case 'resume_all':
      browserState.sync.devices = browserState.sync.devices.map((device) => ({ ...device, paused: false }));
      return undefined as T;
    case 'add_folder': {
      const input = args?.input as NewFolder;
      browserState.sync.folders = [...browserState.sync.folders, {
        id: input.id, label: input.label, path: input.path, folderType: input.folderType, paused: false, deviceIds: input.deviceIds,
        state: 'scanning', stateChanged: new Date().toISOString(), completion: 0, globalBytes: 0, globalFiles: 0, needBytes: 0, needItems: 0,
        pullErrors: 0, receiveOnlyChangedBytes: 0, lastScan: '', lastFile: '',
      }];
      return undefined as T;
    }
    case 'set_folder_paused': {
      browserState.sync.folders = browserState.sync.folders.map((folder) => folder.id === args?.folderId ? { ...folder, paused: Boolean(args.paused), state: args.paused ? 'paused' : 'idle' } : folder);
      return undefined as T;
    }
    case 'remove_folder':
      browserState.sync.folders = browserState.sync.folders.filter((folder) => folder.id !== args?.folderId);
      return undefined as T;
    case 'share_folder':
      browserState.sync.folders = browserState.sync.folders.map((folder) => {
        if (folder.id !== args?.folderId) return folder;
        const deviceId = String(args.deviceId);
        return { ...folder, deviceIds: args.share ? [...new Set([...folder.deviceIds, deviceId])] : folder.deviceIds.filter((id) => id !== deviceId) };
      });
      return undefined as T;
    case 'add_device':
    case 'accept_pending_device': {
      const input = args?.input as NewDevice | undefined;
      const deviceId = String(input?.deviceId ?? args?.deviceId ?? '');
      const name = String(input?.name ?? args?.name ?? 'New device');
      delete browserState.sync.pendingDevices[deviceId];
      if (!browserState.sync.devices.some((device) => device.deviceId === deviceId)) {
        browserState.sync.devices = [...browserState.sync.devices, {
          deviceId, name, addresses: ['dynamic'], paused: false, connected: false, address: '', clientVersion: '', connectionType: '', isLocal: false, isSelf: false,
          completion: 0, needBytes: 0, inBytesTotal: 0, outBytesTotal: 0, lastSeen: '',
        }];
      }
      return undefined as T;
    }
    case 'set_device_paused':
      browserState.sync.devices = browserState.sync.devices.map((device) => device.deviceId === args?.deviceId ? { ...device, paused: Boolean(args.paused) } : device);
      return undefined as T;
    case 'remove_device':
      browserState.sync.devices = browserState.sync.devices.filter((device) => device.deviceId !== args?.deviceId);
      return undefined as T;
    case 'pause_device':
      browserState.sync.devices = browserState.sync.devices.map((device) => device.deviceId === args?.deviceId ? { ...device, paused: true } : device);
      return undefined as T;
    case 'resume_device':
      browserState.sync.devices = browserState.sync.devices.map((device) => device.deviceId === args?.deviceId ? { ...device, paused: false } : device);
      return undefined as T;
    case 'open_native_gui': return undefined as T;
    case 'update_check': return { version: '0.1.1', date: new Date().toISOString(), notes: 'Fixture update for the browser demo.' } as T;
    case 'update_install': return undefined as T;
    default: throw new Error(`No browser fixture for ${name}`);
  }
}

export const api = {
  getBootstrap: () => call<Bootstrap>('get_bootstrap'),
  saveSettings: (settings: Settings) => call<Settings>('save_settings', { settings }),
  engineStatus: () => call<EngineStatus>('engine_status'),
  engineCheckUpdates: () => call<string | null>('engine_check_updates'),
  engineInstall: () => call<string>('engine_install'),
  daemonStart: () => call<DaemonStatus>('daemon_start'),
  daemonStop: () => call<DaemonStatus>('daemon_stop'),
  daemonRestart: () => call<DaemonStatus>('daemon_restart'),
  syncRefresh: () => call<SyncSnapshot>('sync_refresh'),
  scanFolder: (folderId?: string) => call<void>('scan_folder', { folderId }),
  pauseAll: () => call<void>('pause_all'),
  resumeAll: () => call<void>('resume_all'),
  addFolder: (input: NewFolder) => call<void>('add_folder', { input }),
  setFolderPaused: (folderId: string, paused: boolean) => call<void>('set_folder_paused', { folderId, paused }),
  removeFolder: (folderId: string) => call<void>('remove_folder', { folderId }),
  shareFolder: (folderId: string, deviceId: string, share: boolean) => call<void>('share_folder', { folderId, deviceId, share }),
  addDevice: (input: NewDevice) => call<void>('add_device', { input }),
  acceptPendingDevice: (deviceId: string, name: string) => call<void>('accept_pending_device', { deviceId, name }),
  setDevicePaused: (deviceId: string, paused: boolean) => call<void>('set_device_paused', { deviceId, paused }),
  removeDevice: (deviceId: string) => call<void>('remove_device', { deviceId }),
  pauseDevice: (deviceId?: string) => call<void>('pause_device', { deviceId }),
  resumeDevice: (deviceId?: string) => call<void>('resume_device', { deviceId }),
  openNativeGui: () => call<void>('open_native_gui'),
  updateCheck: () => call<UpdateInfo | null>('update_check'),
  updateInstall: () => call<void>('update_install'),
};
