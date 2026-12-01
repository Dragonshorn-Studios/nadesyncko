export type DaemonPhase = 'missingBinary' | 'stopped' | 'starting' | 'online' | 'unhealthy' | 'stopping' | 'exited';

export interface Settings {
  guiPort: number;
  autoStart: boolean;
  closeToTray: boolean;
  startPaused: boolean;
  checkBinaryUpdates: boolean;
  customBinaryPath: string | null;
  launchMinimized: boolean;
}

export interface BinaryInfo {
  path: string;
  source: 'managed' | 'system' | 'custom' | string;
  version: string | null;
}

export interface EngineStatus {
  binary: BinaryInfo | null;
  managedVersion: string | null;
  latestVersion: string | null;
  updateAvailable: string | null;
  busy: boolean;
  lastError: string | null;
  platformAsset: string;
}

export type ReleasePhase = 'resolve' | 'download' | 'verify' | 'extract' | 'done' | 'failed';

export interface ReleaseProgress {
  phase: ReleasePhase;
  version: string | null;
  received: number;
  total: number | null;
  message: string | null;
}

export interface DaemonStatus {
  phase: DaemonPhase;
  pid: number | null;
  apiUrl: string | null;
  startedAtUnix: number | null;
  binaryPath: string | null;
  binarySource: string | null;
  binaryVersion: string | null;
  lastError: string | null;
}

export interface LogLine {
  stream: string;
  line: string;
  atUnix: number;
}

export interface ActivityItem {
  id: number;
  kind: 'event' | 'process' | 'error' | string;
  message: string;
  atUnix: number;
}

export interface VersionInfo {
  arch: string;
  longVersion: string;
  os: string;
  version: string;
}

export interface SystemErrorEntry {
  when: string;
  message: string;
}

export interface PendingDevice {
  time: string;
  name: string;
  address: string;
}

export interface PendingFolderOffer {
  time: string;
  label: string;
  receiveEncrypted: boolean;
  remoteEncrypted: boolean;
}

export interface PendingFolder {
  offeredBy: Record<string, PendingFolderOffer>;
}

export interface FolderView {
  id: string;
  label: string;
  path: string;
  folderType: string;
  paused: boolean;
  deviceIds: string[];
  state: string;
  stateChanged: string;
  completion: number;
  globalBytes: number;
  globalFiles: number;
  needBytes: number;
  needItems: number;
  pullErrors: number;
  receiveOnlyChangedBytes: number;
  lastScan: string;
  lastFile: string;
}

export interface DeviceView {
  deviceId: string;
  name: string;
  addresses: string[];
  paused: boolean;
  connected: boolean;
  address: string;
  clientVersion: string;
  connectionType: string;
  isLocal: boolean;
  isSelf: boolean;
  completion: number;
  needBytes: number;
  inBytesTotal: number;
  outBytesTotal: number;
  lastSeen: string;
}

export interface SyncSnapshot {
  online: boolean;
  myDeviceId: string;
  version: VersionInfo | null;
  uptime: number;
  folders: FolderView[];
  devices: DeviceView[];
  totalInBytes: number;
  totalOutBytes: number;
  overallCompletion: number;
  errors: SystemErrorEntry[];
  pendingDevices: Record<string, PendingDevice>;
  pendingFolders: Record<string, PendingFolder>;
  restartRequired: boolean;
  updatedAtUnix: number;
}

export interface Bootstrap {
  settings: Settings;
  engine: EngineStatus;
  daemon: DaemonStatus;
  sync: SyncSnapshot;
  activity: ActivityItem[];
  logs: LogLine[];
}

export type FolderType = 'sendreceive' | 'sendonly' | 'receiveonly';

export interface NewFolder {
  id: string;
  label: string;
  path: string;
  folderType: FolderType;
  deviceIds: string[];
}

export interface NewDevice {
  deviceId: string;
  name: string;
}

export interface UpdateInfo {
  version: string;
  date?: string | null;
  notes?: string | null;
}

export interface UpdateProgress {
  received: number;
  total?: number | null;
}

export type View = 'dashboard' | 'folders' | 'devices' | 'activity' | 'settings';
