import { useEffect, useMemo, useRef, useState } from 'react';
import { ArrowDownUp, CloudDownload, ExternalLink, FolderSync, HardDrive, Play, RefreshCcw, RotateCcw, ScanSearch, Sparkles, Square, TriangleAlert } from 'lucide-react';
import { api } from '../lib/ipc';
import { errorText, formatBytes, formatPercent, formatRate, formatUptime, shortDeviceId } from '../lib/format';
import type { DaemonStatus, EngineStatus, ReleaseProgress, SyncSnapshot } from '../types';
import { EmptyState, phaseLabel, phaseTone, ProgressBar, StatusPill } from './ui';

function useRates(sync: SyncSnapshot) {
  const previous = useRef(sync);
  const [rates, setRates] = useState({ down: 0, up: 0 });
  useEffect(() => {
    const before = previous.current;
    const elapsed = Math.max(1, sync.updatedAtUnix - before.updatedAtUnix);
    if (before.updatedAtUnix !== sync.updatedAtUnix) {
      setRates({
        down: Math.max(0, (sync.totalInBytes - before.totalInBytes) / elapsed),
        up: Math.max(0, (sync.totalOutBytes - before.totalOutBytes) / elapsed),
      });
      previous.current = sync;
    }
  }, [sync]);
  return rates;
}

export function Dashboard({ engine, daemon, sync, releaseProgress, refresh, onError }: {
  engine: EngineStatus;
  daemon: DaemonStatus;
  sync: SyncSnapshot;
  releaseProgress: ReleaseProgress | null;
  refresh: () => Promise<void>;
  onError: (message: string) => void;
}) {
  const [busy, setBusy] = useState('');
  const rates = useRates(sync);
  const remoteDevices = sync.devices.filter((device) => !device.isSelf);
  const connected = remoteDevices.filter((device) => device.connected).length;
  const activeFolders = sync.folders.filter((folder) => folder.state === 'syncing' || folder.needBytes > 0);
  const syncing = activeFolders.length;
  const bytesInFlight = activeFolders.reduce((total, folder) => total + folder.needBytes, 0);
  const pendingDevices = Object.entries(sync.pendingDevices);
  const needsSetup = !engine.binary;
  const updateRestartNeeded = Boolean(engine.managedVersion && daemon.binarySource === 'managed' && daemon.binaryVersion && engine.managedVersion !== daemon.binaryVersion);

  const act = async (name: string, action: () => Promise<unknown>) => {
    setBusy(name);
    try { await action(); await refresh(); } catch (error) { onError(errorText(error)); } finally { setBusy(''); }
  };
  const install = () => act('install', () => api.engineInstall());

  const heroStatus = useMemo(() => {
    if (needsSetup) return 'Syncthing is not installed yet';
    if (daemon.phase === 'online') return `${connected} connected · ${syncing} folders moving`;
    return daemon.lastError || `Syncthing is ${phaseLabel(daemon.phase)}`;
  }, [connected, daemon, needsSetup, syncing]);

  return <div className="page-fade dashboard-page">
    <section className="hero-panel">
      <div className="hero-copy">
        <p className="eyebrow">private synchronization</p>
        <h1>Your files, braided together.</h1>
        <p className="subtle">Nadesyncko embeds and supervises Syncthing, keeping the REST API on loopback and the controls in one calm desktop shell.</p>
        <div className="hero-status-row">
          <StatusPill tone={phaseTone(daemon.phase)} pulse={daemon.phase === 'starting'}>{phaseLabel(daemon.phase)}</StatusPill>
          <span>{heroStatus}</span>
        </div>
      </div>
      <div className="hero-orb"><img src="/brand/nadesyncko-mark.png" alt="" /></div>
      <div className="hero-actions">
        {needsSetup ? <button type="button" className="primary-button" disabled={busy === 'install' || engine.busy} onClick={install}><CloudDownload size={15} />{engine.busy ? 'Downloading…' : 'Download Syncthing'}</button> : <>
          {daemon.phase !== 'online' && <button type="button" className="primary-button" disabled={Boolean(busy)} onClick={() => act('start', () => api.daemonStart())}><Play size={15} />Start</button>}
          {daemon.phase === 'online' && <button type="button" className="ghost-button" disabled={Boolean(busy)} onClick={() => act('stop', () => api.daemonStop())}><Square size={14} />Stop</button>}
          <button type="button" className="ghost-button" disabled={Boolean(busy) || daemon.phase === 'missingBinary'} onClick={() => act('restart', () => api.daemonRestart())}><RotateCcw size={14} />Restart</button>
          <button type="button" className="ghost-button" disabled={daemon.phase !== 'online'} onClick={() => act('scan', () => api.scanFolder())}><ScanSearch size={14} />Scan all</button>
          <button type="button" className="ghost-button" disabled={daemon.phase !== 'online'} onClick={() => void api.openNativeGui().catch((error) => onError(errorText(error)))}><ExternalLink size={14} />Native GUI</button>
        </>}
      </div>
      {releaseProgress && releaseProgress.phase !== 'done' && <div className="download-strip">
        <span>{releaseProgress.phase === 'download' ? `Downloading ${formatBytes(releaseProgress.received)}${releaseProgress.total ? ` of ${formatBytes(releaseProgress.total)}` : ''}` : releaseProgress.message || releaseProgress.phase}</span>
        <ProgressBar value={releaseProgress.total ? (releaseProgress.received / releaseProgress.total) * 100 : releaseProgress.phase === 'download' ? 8 : 72} label="Syncthing download progress" />
      </div>}
    </section>

    {updateRestartNeeded && <div className="notice-banner"><RefreshCcw size={15} /><span>Syncthing {engine.managedVersion} is installed. Restart the daemon to switch from {daemon.binaryVersion}.</span></div>}
    {sync.errors.length > 0 && <div className="error-banner"><TriangleAlert size={15} />{sync.errors[sync.errors.length - 1].message}</div>}

    <div className="metric-grid">
      <section className="stat-card"><ArrowDownUp size={17} /><span>Download</span><strong>{formatRate(rates.down)}</strong><small>{formatBytes(sync.totalInBytes)} total</small></section>
      <section className="stat-card"><ArrowDownUp size={17} className="flip" /><span>Upload</span><strong>{formatRate(rates.up)}</strong><small>{formatBytes(sync.totalOutBytes)} total</small></section>
      <section className="stat-card"><FolderSync size={17} /><span>Folders</span><strong>{sync.folders.length}</strong><small>{syncing} out of sync or moving</small></section>
      <section className="stat-card"><HardDrive size={17} /><span>Devices</span><strong>{connected}/{remoteDevices.length}</strong><small>connected now</small></section>
    </div>

    {sync.online && activeFolders.length > 0 && <section className="dashboard-sync-panel">
      <div className="sync-constellation"><Sparkles size={27} /></div>
      <div className="global-sync-list">
        <div><p className="eyebrow">currently syncing</p><h2>{activeFolders.length === 1 ? 'One folder is braiding changes' : `${activeFolders.length} folders are braiding changes`}</h2></div>
        {activeFolders.slice(0, 3).map((folder) => <div className="global-sync-row" key={folder.id}><strong>{folder.label}</strong><ProgressBar value={folder.completion} label={`${folder.label} completion`} /><span>{formatBytes(folder.needBytes)} left</span></div>)}
      </div>
      <div className="global-sync-rate"><span>remaining</span><strong>{formatBytes(bytesInFlight)}</strong><span>down {formatRate(rates.down)} · up {formatRate(rates.up)}</span></div>
    </section>}

    <div className="dashboard-grid">
      <section className="panel">
        <div className="panel-title-row"><div><p className="eyebrow">local device</p><h2>{sync.version?.version ?? 'Syncthing offline'}</h2></div><StatusPill tone={sync.online ? 'good' : 'muted'}>{sync.online ? 'API connected' : 'offline'}</StatusPill></div>
        <div className="device-id-card">
          <span>Device ID</span>
          <code>{sync.myDeviceId || '—'}</code>
          {sync.myDeviceId && <button type="button" className="ghost-button small" onClick={() => void navigator.clipboard?.writeText(sync.myDeviceId)}>Copy</button>}
        </div>
        <div className="detail-grid">
          <span>Uptime</span><strong>{formatUptime(sync.uptime)}</strong>
          <span>Completion</span><strong>{formatPercent(sync.overallCompletion)}</strong>
          <span>Binary</span><strong>{engine.binary?.version ?? 'not installed'}</strong>
          <span>Source</span><strong>{engine.binary?.source ?? '—'}</strong>
        </div>
      </section>

      <section className="panel">
        <div className="panel-title-row"><div><p className="eyebrow">folder health</p><h2>Sync state</h2></div></div>
        {!sync.folders.length && <EmptyState icon={<FolderSync size={22} />} title="No folders yet">Add a folder to begin synchronizing.</EmptyState>}
        <div className="folder-health-list">
          {sync.folders.slice(0, 5).map((folder) => <div className="health-row" key={folder.id}>
            <div><strong>{folder.label}</strong><span>{folder.paused ? 'paused' : folder.state || 'idle'} · {formatBytes(folder.needBytes)} needed</span></div>
            <ProgressBar value={folder.completion} tone={folder.pullErrors ? 'bad' : folder.paused ? 'warn' : 'accent'} label={`${folder.label} completion`} />
            <b>{formatPercent(folder.completion)}</b>
          </div>)}
        </div>
      </section>

      <section className="panel">
        <div className="panel-title-row"><div><p className="eyebrow">introductions</p><h2>Pending devices</h2></div></div>
        {!pendingDevices.length && <EmptyState icon={<HardDrive size={22} />} title="No introductions waiting">When another device connects for the first time, it appears here.</EmptyState>}
        {pendingDevices.map(([id, pending]) => <div className="pending-row" key={id}>
          <div><strong>{pending.name || shortDeviceId(id)}</strong><span>{pending.address || shortDeviceId(id)}</span></div>
          <button type="button" className="primary-button small" disabled={daemon.phase !== 'online'} onClick={() => act(`accept-${id}`, () => api.acceptPendingDevice(id, pending.name || shortDeviceId(id)))}>Accept</button>
        </div>)}
      </section>
    </div>
  </div>;
}
