import { useMemo, useState } from 'react';
import { CloudDownload, HardDrive, Link2, Pause, Play, Plus, Radar, Trash2, Wifi, WifiOff } from 'lucide-react';
import { api } from '../lib/ipc';
import { errorText, formatBytes, formatDateTime, formatPercent, shortDeviceId } from '../lib/format';
import type { DeviceView, SyncSnapshot } from '../types';
import { ConfirmDialog, EmptyState, Modal, ProgressBar, StatusPill } from './ui';
import { InstallGuide } from './InstallGuide';

function AddDeviceModal({ localId, initialDeviceId = '', onClose, onAdded, onError }: { localId: string; initialDeviceId?: string; onClose: () => void; onAdded: () => Promise<void>; onError: (message: string) => void }) {
  const [deviceId, setDeviceId] = useState(initialDeviceId);
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const isSelf = deviceId.trim().toUpperCase() === localId.trim().toUpperCase();
  const submit = async () => {
    setBusy(true);
    try { await api.addDevice({ deviceId, name }); await onAdded(); onClose(); } catch (error) { onError(errorText(error)); } finally { setBusy(false); }
  };
  return <Modal title="Add remote device" subtitle="Both devices must know each other before Syncthing can connect them." onClose={onClose}>
    <div className="form-grid">
      <label><span>Device ID</span><textarea rows={3} value={deviceId} onChange={(event) => setDeviceId(event.target.value)} placeholder="AAAAAAA-BBBBBBB-…" autoFocus={!initialDeviceId} /></label>
      <label><span>Name</span><input value={name} onChange={(event) => setName(event.target.value)} placeholder="Nanami workstation" autoFocus={Boolean(initialDeviceId)} /></label>
      {isSelf && <div className="inline-info">That is this device's own ID. Enter the ID shown on the other machine.</div>}
    </div>
    <footer className="modal-actions"><button type="button" className="ghost-button" onClick={onClose}>Cancel</button><button type="button" className="primary-button" disabled={!deviceId.trim() || !name.trim() || busy || isSelf} onClick={() => void submit()}>{busy ? 'Adding…' : 'Add device'}</button></footer>
  </Modal>;
}

function DeviceCard({ device, refresh, askRemove, onError }: { device: DeviceView; refresh: () => Promise<void>; askRemove: (device: DeviceView) => void; onError: (message: string) => void }) {
  const [busy, setBusy] = useState(false);
  const act = async (action: () => Promise<unknown>) => {
    setBusy(true); try { await action(); await refresh(); } catch (error) { onError(errorText(error)); } finally { setBusy(false); }
  };
  const statusTone = device.isSelf ? 'info' : device.connected ? 'good' : device.paused ? 'warn' : 'muted';
  const statusLabel = device.isSelf ? 'this device' : device.connected ? 'connected' : device.paused ? 'paused' : 'offline';
  return <article className="device-card panel">
    <div className="folder-card-head">
      <div className={`device-orb ${device.connected || device.isSelf ? 'connected' : ''}`}>{device.isSelf ? <HardDrive size={18} /> : device.connected ? <Wifi size={18} /> : <WifiOff size={18} />}</div>
      <div className="folder-title"><h2>{device.name || shortDeviceId(device.deviceId)}</h2><span>{shortDeviceId(device.deviceId)}</span></div>
      <StatusPill tone={statusTone}>{statusLabel}</StatusPill>
    </div>
    {device.isSelf && <div className="inline-info">This is the local Syncthing identity. Syncthing v2 keeps it in configuration automatically; it is not a remote connection and cannot be removed.</div>}
    {!device.isSelf && <div className="folder-progress-row"><ProgressBar value={device.completion} tone={device.paused ? 'warn' : 'accent'} label={`${device.name} completion`} /><strong>{formatPercent(device.completion)}</strong></div>}
    <div className="detail-grid compact">
      <span>Address</span><strong>{device.address || '—'}</strong>
      <span>Type</span><strong>{device.isSelf ? 'local identity' : device.connectionType || '—'}</strong>
      <span>Client</span><strong>{device.clientVersion || '—'}</strong>
      <span>Last seen</span><strong>{formatDateTime(device.lastSeen)}</strong>
      <span>Received</span><strong>{formatBytes(device.inBytesTotal)}</strong>
      <span>Sent</span><strong>{formatBytes(device.outBytesTotal)}</strong>
    </div>
    <div className="card-actions">
      <button type="button" className="ghost-button small" disabled={busy || device.isSelf} onClick={() => void act(() => device.paused ? api.resumeDevice(device.deviceId) : api.pauseDevice(device.deviceId))}>{device.paused ? <Play size={13} /> : <Pause size={13} />}{device.paused ? 'Resume' : 'Pause'}</button>
      <button type="button" className="ghost-button small" disabled={busy} onClick={() => void navigator.clipboard?.writeText(device.deviceId)}><Link2 size={13} />Copy ID</button>
      {!device.isSelf && <button type="button" className="ghost-button small danger" disabled={busy} onClick={() => askRemove(device)}><Trash2 size={13} />Remove</button>}
    </div>
  </article>;
}

export function Devices({ sync, refresh, onError }: { sync: SyncSnapshot; refresh: () => Promise<void>; onError: (message: string) => void }) {
  const [adding, setAdding] = useState<{ deviceId: string } | null>(null);
  const [showInstallGuide, setShowInstallGuide] = useState(false);
  const [removing, setRemoving] = useState<DeviceView | null>(null);
  const [busyRemove, setBusyRemove] = useState(false);
  const [accepting, setAccepting] = useState('');
  const sorted = useMemo(() => [...sync.devices].sort((a, b) => Number(b.connected) - Number(a.connected) || a.name.localeCompare(b.name)), [sync.devices]);
  const pending = Object.entries(sync.pendingDevices);
  const discovered = sync.discoveredDevices;
  const accept = async (id: string, name: string) => {
    setAccepting(id); try { await api.acceptPendingDevice(id, name || shortDeviceId(id)); await refresh(); } catch (error) { onError(errorText(error)); } finally { setAccepting(''); }
  };
  const remove = async () => {
    if (!removing) return;
    setBusyRemove(true); try { await api.removeDevice(removing.deviceId); await refresh(); setRemoving(null); } catch (error) { onError(errorText(error)); } finally { setBusyRemove(false); }
  };
  return <div className="page-fade">
    <header className="page-header"><div><p className="eyebrow">trusted machines</p><h1>Devices</h1><p className="subtle">Device identity is explicit. Pending introductions stay inert until you accept them.</p></div><div className="page-actions"><button type="button" className="ghost-button" onClick={() => setShowInstallGuide(true)}><CloudDownload size={15} />Install elsewhere</button><button type="button" className="primary-button" disabled={!sync.online} onClick={() => setAdding({ deviceId: '' })}><Plus size={15} />Add device</button></div></header>
    <section className="panel identity-panel"><p className="eyebrow">this device</p><code>{sync.myDeviceId || 'Syncthing offline'}</code>{sync.myDeviceId && <button type="button" className="ghost-button small" onClick={() => void navigator.clipboard?.writeText(sync.myDeviceId)}><Link2 size={13} />Copy ID</button>}</section>
    {pending.length > 0 && <section className="panel pending-panel"><div className="panel-title-row"><div><p className="eyebrow">pending introductions</p><h2>Devices asking to connect</h2></div></div>{pending.map(([id, item]) => <div className="pending-row" key={id}><div><strong>{item.name || shortDeviceId(id)}</strong><span>{item.address || shortDeviceId(id)} · {formatDateTime(item.time)}</span></div><button type="button" className="primary-button small" disabled={accepting === id} onClick={() => void accept(id, item.name)}>{accepting === id ? 'Accepting…' : 'Accept'}</button></div>)}</section>}
    {discovered.length > 0 && <section className="panel discovery-panel"><div className="panel-title-row"><div><p className="eyebrow">network discovery</p><h2>Seen on the network</h2></div><Radar size={16} className="muted-icon" /></div><p className="discovery-copy">Syncthing has heard these unconfigured device IDs through network discovery. Discovery is not trust; add one only when you recognize the machine.</p>{discovered.map((device) => <div className="pending-row discovery-row" key={device.deviceId}><div><strong title={device.deviceId}>{shortDeviceId(device.deviceId)}</strong><span>{device.addresses.length ? device.addresses.join(' · ') : 'No address cached'}</span></div><div className="row-actions"><button type="button" className="ghost-button small" aria-label={`Copy discovered device ID ${shortDeviceId(device.deviceId)}`} onClick={() => void navigator.clipboard?.writeText(device.deviceId)}><Link2 size={13} />Copy ID</button><button type="button" className="primary-button small" aria-label={`Add discovered device ${shortDeviceId(device.deviceId)}`} onClick={() => setAdding({ deviceId: device.deviceId })}><Plus size={13} />Add</button></div></div>)}</section>}
    {!sorted.length && <EmptyState icon={<HardDrive size={25} />} title="No remote devices">Add another device's ID, then add this device on the other side.</EmptyState>}
    <div className="card-grid">{sorted.map((device) => <DeviceCard key={device.deviceId} device={device} refresh={refresh} askRemove={setRemoving} onError={onError} />)}</div>
    {showInstallGuide && <InstallGuide localDeviceId={sync.myDeviceId} onClose={() => setShowInstallGuide(false)} />}
    {adding && <AddDeviceModal localId={sync.myDeviceId} initialDeviceId={adding.deviceId} onClose={() => setAdding(null)} onAdded={refresh} onError={onError} />}
    {removing && <ConfirmDialog title="Remove remote device?" danger busy={busyRemove} confirmLabel="Remove device" message={<span><strong>{removing.name}</strong> will be removed from this configuration. Files already synchronized are not deleted.</span>} onCancel={() => setRemoving(null)} onConfirm={() => void remove()} />}
  </div>;
}
