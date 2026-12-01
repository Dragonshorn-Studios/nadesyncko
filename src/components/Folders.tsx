import { useMemo, useState } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import { FolderPlus, FolderSync, Pause, Play, RefreshCcw, ScanSearch, Share2, Trash2 } from 'lucide-react';
import { api, isTauri } from '../lib/ipc';
import { errorText, folderTypeLabel, formatBytes, formatDateTime, formatPercent, slugifyFolderId } from '../lib/format';
import type { FolderType, FolderView, SyncSnapshot } from '../types';
import { ConfirmDialog, EmptyState, Modal, ProgressBar, StatusPill } from './ui';

function AddFolderModal({ sync, onClose, onAdded, onError }: { sync: SyncSnapshot; onClose: () => void; onAdded: () => Promise<void>; onError: (message: string) => void }) {
  const [label, setLabel] = useState('');
  const [id, setId] = useState('');
  const [path, setPath] = useState('');
  const [folderType, setFolderType] = useState<FolderType>('sendreceive');
  const [deviceIds, setDeviceIds] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [editedId, setEditedId] = useState(false);
  const effectiveId = editedId ? id : slugifyFolderId(label);
  const canSubmit = label.trim() && path.trim() && effectiveId;

  const choose = async () => {
    if (!isTauri()) return;
    try {
      const picked = await open({ directory: true, multiple: false, title: 'Choose a folder to synchronize' });
      if (typeof picked === 'string') {
        setPath(picked);
        if (!label) setLabel(picked.split(/[\\/]/).filter(Boolean).pop() ?? '');
      }
    } catch (error) { onError(errorText(error)); }
  };
  const submit = async () => {
    if (!canSubmit) return;
    setBusy(true);
    try { await api.addFolder({ id: effectiveId, label: label.trim(), path, folderType, deviceIds }); await onAdded(); onClose(); }
    catch (error) { onError(errorText(error)); } finally { setBusy(false); }
  };

  return <Modal title="Add synchronized folder" subtitle="Creates Syncthing configuration only; it never deletes or rewrites the folder contents." onClose={onClose}>
    <div className="form-grid">
      <label><span>Folder label</span><input value={label} onChange={(event) => setLabel(event.target.value)} placeholder="Family photos" autoFocus /></label>
      <label><span>Folder ID</span><input value={effectiveId} onChange={(event) => { setEditedId(true); setId(event.target.value); }} placeholder="family-photos" /></label>
      <label><span>Path</span><div className="input-action"><input value={path} onChange={(event) => setPath(event.target.value)} placeholder="Choose a directory" /><button type="button" className="ghost-button small" onClick={() => void choose()}>Browse</button></div></label>
      <label><span>Type</span><select value={folderType} onChange={(event) => setFolderType(event.target.value as FolderType)}><option value="sendreceive">Send & Receive</option><option value="sendonly">Send Only</option><option value="receiveonly">Receive Only</option></select></label>
      {sync.devices.length > 0 && <fieldset className="share-picker"><legend>Share with devices</legend>{sync.devices.map((device) => <label key={device.deviceId}><input type="checkbox" checked={deviceIds.includes(device.deviceId)} onChange={(event) => setDeviceIds((rows) => event.target.checked ? [...rows, device.deviceId] : rows.filter((id) => id !== device.deviceId))} />{device.name}</label>)}</fieldset>}
    </div>
    <footer className="modal-actions"><button type="button" className="ghost-button" onClick={onClose}>Cancel</button><button type="button" className="primary-button" disabled={!canSubmit || busy} onClick={() => void submit()}>{busy ? 'Adding…' : 'Add folder'}</button></footer>
  </Modal>;
}

function FolderCard({ folder, sync, refresh, askRemove, onError }: { folder: FolderView; sync: SyncSnapshot; refresh: () => Promise<void>; askRemove: (folder: FolderView) => void; onError: (message: string) => void }) {
  const [busy, setBusy] = useState(false);
  const act = async (action: () => Promise<unknown>) => {
    setBusy(true); try { await action(); await refresh(); } catch (error) { onError(errorText(error)); } finally { setBusy(false); }
  };
  const tone = folder.pullErrors ? 'bad' : folder.paused ? 'warn' : folder.completion >= 100 ? 'good' : 'info';
  return <article className="folder-card panel">
    <div className="folder-card-head">
      <div className="folder-icon"><FolderSync size={19} /></div>
      <div className="folder-title"><h2>{folder.label}</h2><span>{folder.id} · {folderTypeLabel(folder.folderType)}</span></div>
      <StatusPill tone={tone}>{folder.paused ? 'paused' : folder.state || 'idle'}</StatusPill>
    </div>
    <code className="path-line">{folder.path}</code>
    <div className="folder-progress-row"><ProgressBar value={folder.completion} tone={tone === 'bad' ? 'bad' : tone === 'warn' ? 'warn' : 'accent'} label={`${folder.label} completion`} /><strong>{formatPercent(folder.completion)}</strong></div>
    <div className="detail-grid compact">
      <span>Size</span><strong>{formatBytes(folder.globalBytes)}</strong>
      <span>Files</span><strong>{folder.globalFiles.toLocaleString()}</strong>
      <span>Needed</span><strong>{formatBytes(folder.needBytes)}</strong>
      <span>Last scan</span><strong>{formatDateTime(folder.lastScan)}</strong>
    </div>
    {folder.pullErrors > 0 && <div className="inline-warning">{folder.pullErrors} file{folder.pullErrors === 1 ? '' : 's'} failed to sync.</div>}
    {folder.receiveOnlyChangedBytes > 0 && <div className="inline-warning">{formatBytes(folder.receiveOnlyChangedBytes)} changed locally in receive-only mode.</div>}
    <div className="share-row"><Share2 size={13} />{sync.devices.map((device) => <button type="button" key={device.deviceId} className={`share-chip ${folder.deviceIds.includes(device.deviceId) ? 'active' : ''}`} disabled={busy} title={`${folder.deviceIds.includes(device.deviceId) ? 'Stop sharing' : 'Share'} with ${device.name}`} onClick={() => void act(() => api.shareFolder(folder.id, device.deviceId, !folder.deviceIds.includes(device.deviceId)))}>{device.name}</button>)}{!sync.devices.length && <span>no remote devices configured</span>}</div>
    <div className="card-actions">
      <button type="button" className="ghost-button small" disabled={busy} onClick={() => void act(() => api.scanFolder(folder.id))}><ScanSearch size={13} />Scan</button>
      <button type="button" className="ghost-button small" disabled={busy} onClick={() => void act(() => api.setFolderPaused(folder.id, !folder.paused))}>{folder.paused ? <Play size={13} /> : <Pause size={13} />}{folder.paused ? 'Resume' : 'Pause'}</button>
      <button type="button" className="ghost-button small" disabled={busy} onClick={() => void act(() => api.syncRefresh())}><RefreshCcw size={13} />Refresh</button>
      <button type="button" className="ghost-button small danger" disabled={busy} onClick={() => askRemove(folder)}><Trash2 size={13} />Remove</button>
    </div>
  </article>;
}

export function Folders({ sync, refresh, onError }: { sync: SyncSnapshot; refresh: () => Promise<void>; onError: (message: string) => void }) {
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<FolderView | null>(null);
  const [busyRemove, setBusyRemove] = useState(false);
  const sorted = useMemo(() => [...sync.folders].sort((a, b) => a.label.localeCompare(b.label)), [sync.folders]);
  const remove = async () => {
    if (!removing) return;
    setBusyRemove(true);
    try { await api.removeFolder(removing.id); await refresh(); setRemoving(null); } catch (error) { onError(errorText(error)); } finally { setBusyRemove(false); }
  };
  return <div className="page-fade">
    <header className="page-header"><div><p className="eyebrow">shared places</p><h1>Folders</h1><p className="subtle">Synchronized roots, health, sharing and scan controls. Removal changes configuration only — files stay on disk.</p></div><button type="button" className="primary-button" disabled={!sync.online} onClick={() => setAdding(true)}><FolderPlus size={15} />Add folder</button></header>
    {!sorted.length && <EmptyState icon={<FolderSync size={25} />} title="No synchronized folders">Choose a folder and Nadesyncko will configure Syncthing for it.</EmptyState>}
    <div className="card-grid">{sorted.map((folder) => <FolderCard key={folder.id} folder={folder} sync={sync} refresh={refresh} askRemove={setRemoving} onError={onError} />)}</div>
    {adding && <AddFolderModal sync={sync} onClose={() => setAdding(false)} onAdded={refresh} onError={onError} />}
    {removing && <ConfirmDialog title="Remove folder from Syncthing?" danger busy={busyRemove} confirmLabel="Remove configuration" message={<span><strong>{removing.label}</strong> will stop synchronizing. The folder and all files at <code>{removing.path}</code> remain untouched.</span>} onCancel={() => setRemoving(null)} onConfirm={() => void remove()} />}
  </div>;
}
