import { useCallback, useEffect, useRef, useState } from 'react';
import { ArrowDownToLine, ArrowUpFromLine, FileDown, FileUp, RefreshCcw, Satellite, Server } from 'lucide-react';
import { api } from '../lib/ipc';
import { errorText, formatBytes, formatDateTime, formatPercent, formatRate, shortDeviceId } from '../lib/format';
import type { SyncSnapshot, TransferItem, TransferSnapshot } from '../types';
import { EmptyState, ProgressBar, StatusPill } from './ui';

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

function stateTone(state: string): 'good' | 'warn' | 'bad' | 'muted' | 'info' {
  if (state === 'downloading' || state === 'remote download') return 'info';
  if (state === 'queued') return 'warn';
  return 'muted';
}

function TransferRow({ item, remote = false }: { item: TransferItem; remote?: boolean }) {
  const progress = remote && item.totalBlocks > 0 ? (item.blocksDone / item.totalBlocks) * 100 : null;
  return <article className="transfer-row">
    <div className={`transfer-kind ${remote ? 'upload' : 'download'}`}>{remote ? <FileUp size={16} /> : <FileDown size={16} />}</div>
    <div className="transfer-main">
      <div className="transfer-title-row">
        <strong title={item.path}>{item.path}</strong>
        <StatusPill tone={stateTone(item.state)} pulse={item.state === 'downloading' || remote}>{item.state}</StatusPill>
      </div>
      <div className="transfer-meta">
        <span>{item.folderLabel}</span>
        {remote && <span>to {item.deviceName || shortDeviceId(item.deviceId)}</span>}
        {item.size != null && <span>{formatBytes(item.size)}</span>}
        {remote && item.totalBlocks > 0 && <span>{item.blocksDone}/{item.totalBlocks} blocks</span>}
        {remote && item.totalBlocks === 0 && item.blocksDone > 0 && <span>{item.blocksDone} blocks reported</span>}
        <span>{formatDateTime(item.updatedAt)}</span>
      </div>
      {progress != null && <div className="transfer-progress"><ProgressBar value={progress} tone="accent" label={`${item.path} ${formatPercent(progress)}`} /><span>{formatPercent(progress)}</span></div>}
    </div>
  </article>;
}

export function Transfers({ sync }: { sync: SyncSnapshot }) {
  const [snapshot, setSnapshot] = useState<TransferSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [loadError, setLoadError] = useState('');
  const rates = useRates(sync);
  const connected = sync.devices.filter((device) => device.connected && !device.paused);

  const load = useCallback(async (manual = false) => {
    if (manual) setRefreshing(true);
    try {
      setSnapshot(await api.transfersSnapshot());
      setLoadError('');
    } catch (error) {
      setLoadError(errorText(error));
    } finally {
      setLoading(false);
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    void load(true);
    const timer = window.setInterval(() => void load(), 10_000);
    return () => window.clearInterval(timer);
  }, [load]);

  const incoming = snapshot?.incoming ?? [];
  const remote = snapshot?.remote ?? [];
  const downloading = incoming.filter((item) => item.state === 'downloading').length;

  return <div className="page-fade transfers-page">
    <header className="page-header">
      <div><p className="eyebrow">data in motion</p><h1>Transfers</h1><p className="subtle">Everything Syncthing can see moving through the cluster, gathered across every folder.</p></div>
      <button type="button" className="ghost-button" disabled={refreshing} onClick={() => void load(true)}><RefreshCcw size={15} className={refreshing ? 'spin' : ''} /> Refresh</button>
    </header>

    <section className="transfer-hero panel">
      <span className="constellation one" /><span className="constellation two" /><span className="constellation three" />
      <div className="transfer-hero-copy">
        <p className="eyebrow">live throughput</p>
        <h2>{downloading + remote.length ? 'The constellation is moving' : 'The wires are quiet'}</h2>
        <p>{downloading + remote.length ? `${downloading + remote.length} file transfer${downloading + remote.length === 1 ? '' : 's'} visible right now.` : 'No active file transfer is currently being reported.'}</p>
      </div>
      <div className="transfer-hero-metrics">
        <div><ArrowDownToLine size={15} /><span>download</span><strong>{formatRate(rates.down)}</strong></div>
        <div><ArrowUpFromLine size={15} /><span>upload</span><strong>{formatRate(rates.up)}</strong></div>
      </div>
    </section>

    <section className="transfer-note panel">
      <Satellite size={17} />
      <p><strong>What Syncthing knows:</strong> remote devices report which files and blocks they are pulling. Because Syncthing is distributed, those blocks may come from any peer; the upload rate above is the reliable measure of what this machine is sending.</p>
    </section>

    {loadError && <div className="error-banner">{loadError}</div>}
    {loading && !snapshot && <div className="panel loading-panel">Listening for file movement…</div>}

    {!loading && <div className="transfers-grid">
      <section className="panel transfer-panel">
        <div className="panel-title-row"><div><p className="eyebrow">incoming</p><h2>Downloading here</h2></div><span className="count-badge">{incoming.length}</span></div>
        {!incoming.length && <EmptyState icon={<FileDown size={22} />} title="Nothing is downloading">Files this device is pulling will appear here, regardless of folder.</EmptyState>}
        <div className="transfer-list">{incoming.map((item) => <TransferRow key={`in-${item.folderId}-${item.path}`} item={item} />)}</div>
      </section>

      <section className="panel transfer-panel">
        <div className="panel-title-row"><div><p className="eyebrow">outward view</p><h2>Remote devices pulling</h2></div><span className="count-badge">{remote.length}</span></div>
        {!remote.length && <EmptyState icon={<FileUp size={22} />} title="No remote pulls reported">When connected devices report active downloads, their file-level progress appears here.</EmptyState>}
        <div className="transfer-list">{remote.map((item) => <TransferRow key={`out-${item.deviceId}-${item.folderId}-${item.path}`} item={item} remote />)}</div>
      </section>
    </div>}

    <section className="panel transfer-peers">
      <div className="panel-title-row"><div><p className="eyebrow">network endpoints</p><h2>Connected transfer peers</h2></div><Server size={16} className="muted-icon" /></div>
      {!connected.length && <p className="subtle">No remote devices are currently connected.</p>}
      {connected.length > 0 && <div className="peer-chip-list">{connected.map((device) => <div className="peer-chip" key={device.deviceId}>
        <strong>{device.name || shortDeviceId(device.deviceId)}</strong>
        <span>{formatBytes(device.inBytesTotal)} in · {formatBytes(device.outBytesTotal)} out</span>
      </div>)}</div>}
    </section>
  </div>;
}
