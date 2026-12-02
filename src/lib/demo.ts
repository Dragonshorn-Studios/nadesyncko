import type { ActivityItem, Bootstrap, DaemonStatus, EngineStatus, LogLine, Settings, SyncSnapshot, TransferSnapshot } from '../types';

export const demoSettings: Settings = {
  guiPort: 18384,
  autoStart: true,
  closeToTray: true,
  startPaused: false,
  checkBinaryUpdates: true,
  customBinaryPath: null,
  launchMinimized: false,
};

export const demoEngine: EngineStatus = {
  binary: {
    path: 'C:/Users/demo/AppData/Local/Nadesyncko-dev/engine/versions/v2.1.7/syncthing.exe',
    source: 'managed',
    version: 'v2.1.7',
  },
  managedVersion: 'v2.1.7',
  latestVersion: 'v2.1.7',
  updateAvailable: null,
  busy: false,
  lastError: null,
  platformAsset: 'syncthing-windows-amd64-<version>.zip',
};

export const demoDaemon: DaemonStatus = {
  phase: 'online',
  pid: 21844,
  apiUrl: 'http://127.0.0.1:18384',
  startedAtUnix: Math.floor(Date.now() / 1000) - 4820,
  binaryPath: demoEngine.binary?.path ?? null,
  binarySource: 'managed',
  binaryVersion: 'v2.1.7',
  lastError: null,
};

const alpha = 'P56IOI7-MZJNU2Y-IQGDREY-DM2MGTI-MGL3BXN-PQ6W5BM-TBBZ4TJ-XZWICQ2';
const beta = 'UYGDMA4-TPHOFO5-2VQYDCC-7CWX7XW-INZINQT-LE4B42N-4JUZTSM-IWCSXA4';

export const demoSync: SyncSnapshot = {
  online: true,
  myDeviceId: 'DOVII4U-SQEEESM-VZ2CVTC-CJM4YN5-QNV7DCU-5U3ASRL-YVFG6TH-W5DV5AA',
  version: { arch: 'amd64', longVersion: 'syncthing v2.1.7 (go1.25 windows-amd64)', os: 'windows', version: 'v2.1.7' },
  uptime: 4820,
  folders: [
    {
      id: 'family-photos', label: 'Family photos', path: 'E:/media/photos', folderType: 'sendreceive', paused: false,
      deviceIds: [alpha, beta], state: 'idle', stateChanged: new Date(Date.now() - 360000).toISOString(), completion: 100,
      globalBytes: 18_543_218_688, globalFiles: 8214, needBytes: 0, needItems: 0, pullErrors: 0,
      receiveOnlyChangedBytes: 0, lastScan: new Date(Date.now() - 180000).toISOString(), lastFile: '2026/autumn/hakone-0412.jpg',
    },
    {
      id: 'notes', label: 'Notes', path: 'E:/notes', folderType: 'sendreceive', paused: false,
      deviceIds: [alpha], state: 'syncing', stateChanged: new Date(Date.now() - 40000).toISOString(), completion: 91.4,
      globalBytes: 418_119_680, globalFiles: 342, needBytes: 35_887_104, needItems: 7, pullErrors: 0,
      receiveOnlyChangedBytes: 0, lastScan: new Date(Date.now() - 50000).toISOString(), lastFile: 'inbox/syncthing-release-notes.md',
    },
    {
      id: 'game-saves', label: 'Game saves', path: 'E:/games/saves', folderType: 'receiveonly', paused: true,
      deviceIds: [beta], state: 'paused', stateChanged: new Date(Date.now() - 840000).toISOString(), completion: 98.2,
      globalBytes: 2_315_546_624, globalFiles: 184, needBytes: 41_943_040, needItems: 3, pullErrors: 0,
      receiveOnlyChangedBytes: 16_777_216, lastScan: new Date(Date.now() - 840000).toISOString(), lastFile: 'stardew/queen-save',
    },
  ],
  devices: [
    {
      deviceId: alpha, name: 'Nanami workstation', addresses: ['dynamic'], paused: false, connected: true,
      address: '192.168.1.24:22000', clientVersion: 'v2.1.7', connectionType: 'tcp-client', isLocal: true, isSelf: false,
      completion: 98.6, needBytes: 41_943_040, inBytesTotal: 812_345_123, outBytesTotal: 2_912_552_102,
      lastSeen: new Date().toISOString(),
    },
    {
      deviceId: beta, name: 'Pocket server', addresses: ['dynamic'], paused: false, connected: false,
      address: '', clientVersion: '', connectionType: '', isLocal: false, isSelf: false,
      completion: 84.1, needBytes: 512_000_000, inBytesTotal: 41_233_012, outBytesTotal: 92_112_552,
      lastSeen: new Date(Date.now() - 7200000).toISOString(),
    },
  ],
  discoveredDevices: [
    {
      deviceId: 'KZE4W5A-2XEXAMP-LEQA7VJ-XD5M2MG-TIMGL3B-XNPQ6W5-BMTBBZ4-TJXZWIC',
      addresses: ['192.168.1.77:22000'],
    },
  ],
  totalInBytes: 853_578_135,
  totalOutBytes: 3_004_664_654,
  overallCompletion: 96.8,
  errors: [],
  pendingDevices: {
    'YZJBJFX-RDBL7WY-6ZGKJ2D-4MJB4E7-ZATSDUY-LD6Y3L3-MLFUYWE-AEMXJAC': {
      time: new Date(Date.now() - 640000).toISOString(), name: 'Living room tablet', address: '192.168.1.52:22000',
    },
  },
  pendingFolders: {
    'unraid-media': {
      offeredBy: {
        [alpha]: { time: new Date(Date.now() - 940000).toISOString(), label: 'Unraid media', receiveEncrypted: false, remoteEncrypted: false },
      },
    },
  },
  restartRequired: false,
  updatedAtUnix: Math.floor(Date.now() / 1000),
};

export const demoTransfers: TransferSnapshot = {
  incoming: [
    { folderId: 'notes', folderLabel: 'Notes', deviceId: '', deviceName: '', path: 'inbox/syncthing-release-notes.md', size: 23_881_984, blocksDone: 0, totalBlocks: 0, state: 'downloading', updatedAt: new Date(Date.now() - 24000).toISOString() },
    { folderId: 'notes', folderLabel: 'Notes', deviceId: '', deviceName: '', path: 'inbox/draft.md', size: 8_388_608, blocksDone: 0, totalBlocks: 0, state: 'queued', updatedAt: new Date(Date.now() - 70000).toISOString() },
    { folderId: 'family-photos', folderLabel: 'Family photos', deviceId: '', deviceName: '', path: '2026/autumn/hakone-0412.jpg', size: 8_126_464, blocksDone: 0, totalBlocks: 0, state: 'waiting', updatedAt: new Date(Date.now() - 90000).toISOString() },
  ],
  remote: [
    { folderId: 'family-photos', folderLabel: 'Family photos', deviceId: alpha, deviceName: 'Nanami workstation', path: '2026/autumn/hakone-0411.jpg', size: 9_453_568, blocksDone: 42, totalBlocks: 72, state: 'remote download', updatedAt: new Date(Date.now() - 12000).toISOString() },
    { folderId: 'notes', folderLabel: 'Notes', deviceId: alpha, deviceName: 'Nanami workstation', path: 'reference/manual.pdf', size: 3_616_512, blocksDone: 18, totalBlocks: 29, state: 'remote download', updatedAt: new Date(Date.now() - 12000).toISOString() },
  ],
  updatedAtUnix: Math.floor(Date.now() / 1000),
};

export const demoActivity: ActivityItem[] = [
  { id: 1, kind: 'process', message: 'Syncthing REST API is online', atUnix: Math.floor(Date.now() / 1000) - 4820 },
  { id: 2, kind: 'event', message: 'Device P56IOI7… connected', atUnix: Math.floor(Date.now() / 1000) - 4400 },
  { id: 3, kind: 'event', message: 'Synced inbox/syncthing-release-notes.md', atUnix: Math.floor(Date.now() / 1000) - 640 },
  { id: 4, kind: 'event', message: 'Folder notes is syncing', atUnix: Math.floor(Date.now() / 1000) - 42 },
];

export const demoLogs: LogLine[] = [
  { stream: 'stdout', line: '[monitor] starting syncthing v2.1.7', atUnix: Math.floor(Date.now() / 1000) - 4820 },
  { stream: 'stdout', line: '[gui] GUI and API listening on 127.0.0.1:18384', atUnix: Math.floor(Date.now() / 1000) - 4817 },
  { stream: 'stdout', line: '[connections] tcp-client established with Nanami workstation', atUnix: Math.floor(Date.now() / 1000) - 4400 },
];

export function demoBootstrap(): Bootstrap {
  return {
    settings: structuredClone(demoSettings),
    engine: structuredClone(demoEngine),
    daemon: structuredClone(demoDaemon),
    sync: structuredClone(demoSync),
    activity: structuredClone(demoActivity),
    logs: structuredClone(demoLogs),
  };
}
