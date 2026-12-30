import { useEffect, useMemo, useRef, useState } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import { Check, ChevronRight, CircleAlert, CircleCheck, CloudDownload, File, Folder, FolderPlus, FolderSync, History, ListTree, Pause, Play, RefreshCcw, ScanSearch, Share2, Sparkles, Trash2, TriangleAlert } from 'lucide-react';
import { api, isTauri } from '../lib/ipc';
import { errorText, folderTypeLabel, formatBytes, formatDateTime, formatPercent, shortDeviceId, slugifyFolderId } from '../lib/format';
import type { CaseConflictGroup, FolderBrowseEntry, FolderErrors, FolderNeed, FolderType, FolderView, SyncSnapshot, SyncthingEvent } from '../types';
import { ConfirmDialog, EmptyState, Modal, ProgressBar, StatusPill } from './ui';

type AddFolderPreset = { id?: string; label?: string; deviceIds?: string[] };

function AddFolderModal({ sync, preset, onClose, onAdded, onError }: { sync: SyncSnapshot; preset?: AddFolderPreset | null; onClose: () => void; onAdded: () => Promise<void>; onError: (message: string) => void }) {
  const [label, setLabel] = useState(preset?.label ?? '');
  const [id, setId] = useState(preset?.id ?? '');
  const [path, setPath] = useState('');
  const [folderType, setFolderType] = useState<FolderType>('sendreceive');
  const [deviceIds, setDeviceIds] = useState<string[]>(preset?.deviceIds ?? []);
  const [busy, setBusy] = useState(false);
  const [editedId, setEditedId] = useState(Boolean(preset?.id));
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
  const toggleDevice = (deviceId: string) => setDeviceIds((rows) => rows.includes(deviceId) ? rows.filter((row) => row !== deviceId) : [...rows, deviceId]);

  return <Modal wide title={preset?.id ? 'Accept shared folder' : 'Add synchronized folder'} subtitle="Creates Syncthing configuration only; it never deletes or rewrites the folder contents." onClose={onClose}>
    <div className="add-folder-layout">
      <div className="form-grid add-folder-form">
        <label><span>Folder label</span><input value={label} onChange={(event) => setLabel(event.target.value)} placeholder="Family photos" autoFocus /></label>
        <label><span>Folder ID</span><input value={effectiveId} onChange={(event) => { setEditedId(true); setId(event.target.value); }} placeholder="family-photos" /></label>
        <label><span>Local path</span><div className="input-action"><input value={path} onChange={(event) => setPath(event.target.value)} placeholder="Choose a directory" /><button type="button" className="ghost-button small" onClick={() => void choose()}>Browse</button></div></label>
        <label><span>Type</span><select value={folderType} onChange={(event) => setFolderType(event.target.value as FolderType)}><option value="sendreceive">Send & Receive</option><option value="sendonly">Send Only</option><option value="receiveonly">Receive Only</option></select></label>
        {sync.devices.length > 0 && <div className="device-choice-field"><span>Share with devices</span><div className="device-choice-grid">{sync.devices.map((device) => <button type="button" key={device.deviceId} className={`device-choice ${deviceIds.includes(device.deviceId) ? 'active' : ''}`} aria-pressed={deviceIds.includes(device.deviceId)} onClick={() => toggleDevice(device.deviceId)}><span className="choice-check">{deviceIds.includes(device.deviceId) && <Check size={12} />}</span><span><strong>{device.name}</strong><small>{shortDeviceId(device.deviceId)}</small></span></button>)}</div></div>}
      </div>
      <aside className="process-aside">
        <p className="eyebrow">what happens next</p>
        <h3>A calm setup, in four steps</h3>
        <ol>
          <li><strong>Configuration is written.</strong><span>Nadesyncko does not move, delete or rewrite the folder contents.</span></li>
          <li><strong>Syncthing scans and hashes files.</strong><span>Large folders can take a while before they look complete.</span></li>
          <li><strong>Both sides must trust each other.</strong><span>The folder must be shared and accepted on the other device before data moves.</span></li>
          <li><strong>Removal stays non-destructive.</strong><span>Removing the folder later only removes Syncthing configuration; synchronized files remain on disk.</span></li>
        </ol>
        <div className="type-note"><strong>Send & Receive</strong> syncs changes both ways. <strong>Send Only</strong> publishes this copy. <strong>Receive Only</strong> follows remote copies and treats local edits as deviations.</div>
      </aside>
    </div>
    <footer className="modal-actions"><button type="button" className="ghost-button" onClick={onClose}>Cancel</button><button type="button" className="primary-button" disabled={!canSubmit || busy} onClick={() => void submit()}>{busy ? 'Adding…' : preset?.id ? 'Accept folder' : 'Add folder'}</button></footer>
  </Modal>;
}

function FolderCard({ folder, sync, refresh, askRemove, openDetails, onError }: { folder: FolderView; sync: SyncSnapshot; refresh: () => Promise<void>; askRemove: (folder: FolderView) => void; openDetails: (folder: FolderView) => void; onError: (message: string) => void }) {
  const [busy, setBusy] = useState(false);
  const act = async (action: () => Promise<unknown>) => {
    setBusy(true); try { await action(); await refresh(); } catch (error) { onError(errorText(error)); } finally { setBusy(false); }
  };
  const tone = folder.pullErrors ? 'bad' : folder.paused ? 'warn' : folder.completion >= 100 ? 'good' : 'info';
  return <article className="folder-card panel">
    <div className="folder-card-head">
      <button type="button" className="folder-icon folder-open" onClick={() => openDetails(folder)} aria-label={`Open ${folder.label} details`}><FolderSync size={19} /></button>
      <div className="folder-title"><button type="button" className="folder-title-link" onClick={() => openDetails(folder)}><h2>{folder.label}</h2></button><span>{folder.id} · {folderTypeLabel(folder.folderType)}</span></div>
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
    {folder.pullErrors > 0 && <button type="button" className="inline-warning failure-link" onClick={() => openDetails(folder)}><TriangleAlert size={14} />{folder.pullErrors} item{folder.pullErrors === 1 ? '' : 's'} need attention</button>}
    {folder.receiveOnlyChangedBytes > 0 && <div className="inline-warning">{formatBytes(folder.receiveOnlyChangedBytes)} changed locally in receive-only mode.</div>}
    <div className="share-row"><Share2 size={13} />{sync.devices.map((device) => <button type="button" key={device.deviceId} className={`share-chip ${folder.deviceIds.includes(device.deviceId) ? 'active' : ''}`} disabled={busy} title={`${folder.deviceIds.includes(device.deviceId) ? 'Stop sharing' : 'Share'} with ${device.name}`} onClick={() => void act(() => api.shareFolder(folder.id, device.deviceId, !folder.deviceIds.includes(device.deviceId)))}>{device.name}</button>)}</div>
    <div className="card-actions">
      <button type="button" className="primary-button small" onClick={() => openDetails(folder)}><ListTree size={13} />Details</button>
      <button type="button" className="ghost-button small" disabled={busy} onClick={() => void act(() => api.scanFolder(folder.id))}><ScanSearch size={13} />Scan</button>
      <button type="button" className="ghost-button small" disabled={busy} onClick={() => void act(() => api.setFolderPaused(folder.id, !folder.paused))}>{folder.paused ? <Play size={13} /> : <Pause size={13} />}{folder.paused ? 'Resume' : 'Pause'}</button>
      <button type="button" className="ghost-button small danger" disabled={busy} onClick={() => askRemove(folder)}><Trash2 size={13} />Remove</button>
    </div>
  </article>;
}

function CasedPath({ text, other }: { text: string; other: string }) {
  return <code className="case-path">{[...text].map((char, index) => <span key={index} className={char !== other[index] ? 'case-diff' : ''}>{char}</span>)}</code>;
}

type RenameProps = {
  renaming: string | null;
  startRename: (folder: FolderView, groups: CaseConflictGroup[]) => void;
};

function CaseConflictCard({ conflict, disabled, resolve }: { conflict: CaseConflictGroup; disabled: boolean; resolve: () => void }) {
  return <div className="case-conflict-card">
    <div className="case-conflict-head"><Sparkles size={15} /><div><strong>Name casing conflict</strong><span>{conflict.errorCount} cascading error{conflict.errorCount === 1 ? '' : 's'} grouped at this root</span></div></div>
    <div className="case-comparison">
      <div><span>Remote name</span><CasedPath text={conflict.remotePath} other={conflict.localPath} /></div>
      <div><span>Local name</span><CasedPath text={conflict.localPath} other={conflict.remotePath} /></div>
    </div>
    <p className="subtle small-copy">Nadesyncko will rename the local item through a temporary intermediate name, after checking that no different file or directory would be overwritten or merged.</p>
    <button type="button" className="primary-button small" disabled={disabled} onClick={resolve}>Match remote name</button>
  </div>;
}

function NeedList({ title, files, tone }: { title: string; files: { name: string; size: number; modified: string }[]; tone: string }) {
  return <section className="need-section"><h3>{title}</h3>{!files.length && <div className="quiet-line">Nothing here right now.</div>}{files.map((file) => <div className={`need-row ${tone}`} key={`${title}-${file.name}`}><File size={14} /><div><strong title={file.name}>{file.name}</strong><span>{formatDateTime(file.modified)}</span></div><b>{formatBytes(file.size)}</b></div>)}</section>;
}

function FileBrowser({ folder }: { folder: FolderView }) {
  const [prefix, setPrefix] = useState('');
  const [entries, setEntries] = useState<FolderBrowseEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  useEffect(() => {
    let cancelled = false;
    setLoading(true); setError('');
    api.folderBrowse(folder.id, prefix).then((rows) => { if (!cancelled) setEntries(rows); }).catch((reason) => { if (!cancelled) setError(errorText(reason)); }).finally(() => { if (!cancelled) setLoading(false); });
    return () => { cancelled = true; };
  }, [folder.id, prefix]);
  const parts = prefix.split('/').filter(Boolean);
  const join = (part: string) => prefix ? `${prefix}/${part}` : part;
  return <div className="file-browser">
    <nav className="file-breadcrumbs" aria-label="Folder browser path"><button type="button" onClick={() => setPrefix('')}>{folder.label}</button>{parts.map((part, index) => <span key={index}><ChevronRight size={12} /><button type="button" onClick={() => setPrefix(parts.slice(0, index + 1).join('/'))}>{part}</button></span>)}</nav>
    {loading && <div className="quiet-line">Reading the Syncthing index…</div>}
    {error && <div className="error-banner small">{error}</div>}
    {!loading && !error && !entries.length && <EmptyState icon={<Folder size={22} />} title="No indexed entries">Syncthing has not indexed entries at this path yet.</EmptyState>}
    <div className="file-list">{entries.map((entry) => {
      const directory = entry.type.includes('DIRECTORY');
      return <button type="button" className="file-row" key={entry.name} disabled={!directory} onClick={() => directory && setPrefix(join(entry.name))}>{directory ? <Folder size={15} /> : <File size={15} />}<div><strong title={entry.name}>{entry.name}</strong><span>{formatDateTime(entry.modTime)}</span></div><b>{directory ? 'folder' : formatBytes(entry.size)}</b>{directory && <ChevronRight size={14} />}</button>;
    })}</div>
  </div>;
}

function eventSummary(event: SyncthingEvent) {
  const item = typeof event.data.item === 'string' ? event.data.item : '';
  const from = typeof event.data.from === 'string' ? event.data.from : '';
  const to = typeof event.data.to === 'string' ? event.data.to : '';
  if (event.type === 'ItemFinished') return `Finished ${item}`;
  if (event.type === 'ItemStarted') return `Started ${item}`;
  if (event.type === 'StateChanged') return `Folder changed from ${from} to ${to}`;
  return event.type.replace(/([a-z])([A-Z])/g, '$1 $2');
}

function FolderDetail({ folder, sync, refresh, onBack, onError, renaming, startRename }: RenameProps & { folder: FolderView; sync: SyncSnapshot; refresh: () => Promise<void>; onBack: () => void; onError: (message: string) => void }) {
  const [tab, setTab] = useState<'overview' | 'files' | 'syncing' | 'activity'>('overview');
  const [need, setNeed] = useState<FolderNeed | null>(null);
  const [errors, setErrors] = useState<FolderErrors | null>(null);
  const [events, setEvents] = useState<SyncthingEvent[]>([]);
  const [reviewing, setReviewing] = useState(false);
  const [conflicts, setConflicts] = useState<CaseConflictGroup[]>([]);
  const [loading, setLoading] = useState(true);
  const detailRequest = useRef(0);
  const loadDetails = async () => {
    const request = ++detailRequest.current;
    setLoading(true);
    const [needResult, errorsResult, eventsResult, conflictsResult] = await Promise.allSettled([api.folderNeed(folder.id), api.folderErrors(folder.id), api.folderEvents(folder.id), api.caseConflicts(folder.id)]);
    if (request !== detailRequest.current) return;
    if (needResult.status === 'fulfilled') setNeed(needResult.value);
    if (errorsResult.status === 'fulfilled') setErrors(errorsResult.value);
    if (eventsResult.status === 'fulfilled') setEvents([...eventsResult.value].reverse());
    if (conflictsResult.status === 'fulfilled') setConflicts(conflictsResult.value);
    const failure = [needResult, errorsResult, eventsResult, conflictsResult].find((result) => result.status === 'rejected');
    if (failure?.status === 'rejected') onError(errorText(failure.reason));
    setLoading(false);
  };
  const running = renaming === folder.id;
  useEffect(() => {
    void loadDetails();
    return () => { detailRequest.current++; };
  }, [folder.id, running]);
  const cards = (conflicts.length === 1 || reviewing) && conflicts.map((conflict) => <CaseConflictCard key={conflict.key} conflict={conflict}
    disabled={!!renaming || loading} resolve={() => startRename(folder, [conflict])} />);
  const act = async (action: () => Promise<unknown>) => {
    try { await action(); await Promise.all([refresh(), loadDetails()]); } catch (error) { onError(errorText(error)); }
  };
  const tone = folder.pullErrors ? 'bad' : folder.paused ? 'warn' : folder.completion >= 100 ? 'good' : 'info';
  const sharedNames = sync.devices.filter((device) => folder.deviceIds.includes(device.deviceId)).map((device) => device.name);
  const visibleErrors = (errors?.errors ?? []).filter((entry) => !entry.error.includes('uses different upper or lowercase characters'));
  return <div className="page-fade folder-detail-page">
    <nav className="breadcrumbs" aria-label="Folder navigation"><button type="button" onClick={onBack}>Folders</button><ChevronRight size={13} /><span>{folder.label}</span></nav>
    <header className="page-header detail-header"><div><p className="eyebrow">folder detail</p><h1>{folder.label}</h1><p className="subtle"><code>{folder.path}</code></p></div><div className="page-actions"><button type="button" className="ghost-button" onClick={() => void act(() => api.scanFolder(folder.id))}><ScanSearch size={14} />Rescan</button><button type="button" className="ghost-button" onClick={() => void act(() => api.setFolderPaused(folder.id, !folder.paused))}>{folder.paused ? <Play size={14} /> : <Pause size={14} />}{folder.paused ? 'Resume' : 'Pause'}</button></div></header>
    <section className="folder-sync-hero"><div><p className="eyebrow">current state</p><h2>{folder.paused ? 'Paused' : folder.state || 'Idle'}</h2><span>{formatBytes(folder.needBytes)} and {folder.needItems.toLocaleString()} item{folder.needItems === 1 ? '' : 's'} still needed</span></div><div className="folder-progress-orbit"><ProgressBar value={folder.completion} tone={tone === 'bad' ? 'bad' : 'accent'} label={`${folder.label} completion`} /><strong>{formatPercent(folder.completion)}</strong></div><StatusPill tone={tone}>{folderTypeLabel(folder.folderType)}</StatusPill></section>
    <div className="detail-tabs" role="tablist">{(['overview', 'files', 'syncing', 'activity'] as const).map((name) => <button type="button" role="tab" aria-selected={tab === name} className={tab === name ? 'active' : ''} key={name} onClick={() => setTab(name)}>{name === 'syncing' ? 'Syncing now' : name[0].toUpperCase() + name.slice(1)}</button>)}</div>
    {loading && <div className="quiet-line">Loading folder detail…</div>}
    {tab === 'overview' && <div className="detail-overview-grid">
      <section className="panel"><div className="panel-title-row"><div><p className="eyebrow">health</p><h2>What needs attention</h2></div></div>
        {!loading && !running && !conflicts.length && !visibleErrors.length && <div className="success-empty"><CircleCheck size={18} />Nothing is failing in this folder.</div>}
        {conflicts.length > 1 ? <div className="case-conflict-card">
          <strong>{conflicts.length} name casing conflicts</strong>
          <span className="subtle small-copy">Rename local files and folders to match remote casing, then rescan once. You can switch tabs while this runs.</span>
          <button type="button" className="primary-button small" disabled={!!renaming || loading}
            onClick={() => startRename(folder, conflicts)}>Match all {conflicts.length} remote names</button>
          <details onToggle={(event) => setReviewing(event.currentTarget.open)}><summary>Review individual renames</summary>{cards}</details>
        </div> : cards}
        {visibleErrors.map((entry) => <div className="failure-card" key={`${entry.path}-${entry.error}`}><CircleAlert size={15} /><div><strong>{entry.path || 'Folder root'}</strong><span>{entry.error}</span></div></div>)}
      </section>
      <section className="panel"><div className="panel-title-row"><div><p className="eyebrow">shape</p><h2>Folder facts</h2></div></div><div className="detail-grid"><span>Folder ID</span><strong>{folder.id}</strong><span>Type</span><strong>{folderTypeLabel(folder.folderType)}</strong><span>Shared with</span><strong>{sharedNames.join(', ') || 'No remote devices'}</strong><span>Size</span><strong>{formatBytes(folder.globalBytes)}</strong><span>Files</span><strong>{folder.globalFiles.toLocaleString()}</strong><span>Last scan</span><strong>{formatDateTime(folder.lastScan)}</strong></div></section>
    </div>}
    {tab === 'files' && <section className="panel"><div className="panel-title-row"><div><p className="eyebrow">index browser</p><h2>Files Syncthing knows about</h2></div><ListTree size={16} className="muted-icon" /></div><FileBrowser folder={folder} /></section>}
    {tab === 'syncing' && <section className="syncing-stage"><div className="syncing-glow"><CloudDownload size={28} /></div><div className="syncing-copy"><p className="eyebrow">moving now</p><h2>{folder.needBytes ? 'The braid is in motion.' : 'Everything has settled.'}</h2><p className="subtle">{folder.needBytes ? `${formatBytes(folder.needBytes)} remain. Active downloads appear first, then the orderly queue.` : 'Syncthing does not currently need any file for this folder.'}</p></div>{need && <div className="need-grid"><NeedList title="Downloading" files={need.progress} tone="active" /><NeedList title="Up next" files={need.queued} tone="queued" /><NeedList title="Waiting behind" files={need.rest} tone="rest" /></div>}</section>}
    {tab === 'activity' && <section className="panel"><div className="panel-title-row"><div><p className="eyebrow">recent folder log</p><h2>What happened here</h2></div><History size={16} className="muted-icon" /></div>{!events.length && <EmptyState icon={<History size={22} />} title="No recent folder events">Syncthing keeps a bounded event buffer; quiet folders may have nothing recent.</EmptyState>}{events.map((event) => <div className="activity-row" key={event.id}><div><strong>{eventSummary(event)}</strong><span>{event.type}</span></div><time>{formatDateTime(event.time)}</time></div>)}</section>}
  </div>;
}

export function Folders({ sync, refresh, onError, renaming, startRename }: RenameProps & { sync: SyncSnapshot; refresh: () => Promise<void>; onError: (message: string) => void }) {
  const [adding, setAdding] = useState<AddFolderPreset | null>(null);
  const [removing, setRemoving] = useState<FolderView | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [busyRemove, setBusyRemove] = useState(false);
  const sorted = useMemo(() => [...sync.folders].sort((a, b) => a.label.localeCompare(b.label)), [sync.folders]);
  const selected = sorted.find((folder) => folder.id === selectedId) ?? null;
  const pendingFolders = Object.entries(sync.pendingFolders);
  const remove = async () => {
    if (!removing) return;
    setBusyRemove(true);
    try { await api.removeFolder(removing.id); await refresh(); setRemoving(null); setSelectedId(null); } catch (error) { onError(errorText(error)); } finally { setBusyRemove(false); }
  };
  if (selected) return <><FolderDetail renaming={renaming} startRename={startRename} folder={selected} sync={sync} refresh={refresh} onBack={() => setSelectedId(null)} onError={onError} />{removing && <ConfirmDialog title="Remove folder from Syncthing?" danger busy={busyRemove} confirmLabel="Remove configuration" message={<span><strong>{removing.label}</strong> will stop synchronizing. The folder and all files at <code>{removing.path}</code> remain untouched.</span>} onCancel={() => setRemoving(null)} onConfirm={() => void remove()} />}</>;
  return <div className="page-fade">
    <header className="page-header"><div><p className="eyebrow">shared places</p><h1>Folders</h1><p className="subtle">Synchronized roots, health, sharing, file browsing and resolution tools. Removal changes configuration only — files stay on disk.</p></div><button type="button" className="primary-button" disabled={!sync.online} onClick={() => setAdding({})}><FolderPlus size={15} />Add folder</button></header>
    {pendingFolders.length > 0 && <section className="panel pending-panel"><div className="panel-title-row"><div><p className="eyebrow">shared with you</p><h2>Folder invitations</h2></div><RefreshCcw size={15} className="muted-icon" /></div>{pendingFolders.map(([folderId, pending]) => Object.entries(pending.offeredBy).map(([deviceId, offer]) => <div className="pending-row" key={`${folderId}-${deviceId}`}><div><strong>{offer.label || folderId}</strong><span>Offered by {sync.devices.find((device) => device.deviceId === deviceId)?.name || shortDeviceId(deviceId)} · {formatDateTime(offer.time)}</span></div><button type="button" className="primary-button small" onClick={() => setAdding({ id: folderId, label: offer.label || folderId, deviceIds: [deviceId] })}>Accept…</button></div>))}</section>}
    {!sorted.length && <EmptyState icon={<FolderSync size={25} />} title="No synchronized folders">Choose a folder and Nadesyncko will configure Syncthing for it.</EmptyState>}
    <div className="card-grid">{sorted.map((folder) => <FolderCard key={folder.id} folder={folder} sync={sync} refresh={refresh} askRemove={setRemoving} openDetails={(row) => setSelectedId(row.id)} onError={onError} />)}</div>
    {adding && <AddFolderModal sync={sync} preset={adding} onClose={() => setAdding(null)} onAdded={refresh} onError={onError} />}
    {removing && <ConfirmDialog title="Remove folder from Syncthing?" danger busy={busyRemove} confirmLabel="Remove configuration" message={<span><strong>{removing.label}</strong> will stop synchronizing. The folder and all files at <code>{removing.path}</code> remain untouched.</span>} onCancel={() => setRemoving(null)} onConfirm={() => void remove()} />}
  </div>;
}
