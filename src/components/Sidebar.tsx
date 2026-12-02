import { Activity, ArrowDownUp, FolderSync, HardDrive, LayoutDashboard, Play, RotateCcw, Settings as SettingsIcon, Square, Wifi } from 'lucide-react';
import type { DaemonStatus, View } from '../types';
import { phaseLabel, phaseTone, StatusPill } from './ui';

const nav: Array<{ id: View; label: string; icon: typeof LayoutDashboard }> = [
  { id: 'dashboard', label: 'Dashboard', icon: LayoutDashboard },
  { id: 'folders', label: 'Folders', icon: FolderSync },
  { id: 'transfers', label: 'Transfers', icon: ArrowDownUp },
  { id: 'devices', label: 'Devices', icon: HardDrive },
  { id: 'activity', label: 'Activity', icon: Activity },
  { id: 'settings', label: 'Settings', icon: SettingsIcon },
];

export function Sidebar({ view, onNavigate, daemon, busy, onStart, onStop, onRestart }: {
  view: View;
  onNavigate: (view: View) => void;
  daemon: DaemonStatus | null;
  busy: boolean;
  onStart: () => void;
  onStop: () => void;
  onRestart: () => void;
}) {
  const online = daemon?.phase === 'online';
  const stopped = !daemon || ['stopped', 'exited', 'missingBinary'].includes(daemon.phase);
  return <aside className="rail">
    <div className="brand" title="Nadesyncko">
      <img className="brand-mark" src="/brand/nadesyncko-mark.png" alt="" />
      <div><strong>nadesyncko</strong><span>embedded sync</span></div>
    </div>
    {nav.map((item) => <button key={item.id} type="button" className={`rail-button ${view === item.id ? 'active' : ''}`} onClick={() => onNavigate(item.id)}>
      <item.icon size={17} /> {item.label}
    </button>)}
    <div className="rail-section">Daemon</div>
    <div className="daemon-card">
      <div className="daemon-card-top">
        <Wifi size={15} />
        {daemon ? <StatusPill tone={phaseTone(daemon.phase)}>{phaseLabel(daemon.phase)}</StatusPill> : <StatusPill>loading</StatusPill>}
      </div>
      {daemon?.pid && <span className="daemon-meta">pid {daemon.pid}</span>}
      {daemon?.binaryVersion && <span className="daemon-meta">{daemon.binaryVersion}</span>}
      <div className="daemon-actions">
        {stopped && <button type="button" className="icon-action" title="Start Syncthing" disabled={busy || daemon?.phase === 'missingBinary'} onClick={onStart}><Play size={14} /></button>}
        {online && <button type="button" className="icon-action" title="Stop Syncthing" disabled={busy} onClick={onStop}><Square size={13} /></button>}
        <button type="button" className="icon-action" title="Restart Syncthing" disabled={busy || stopped} onClick={onRestart}><RotateCcw size={14} /></button>
      </div>
    </div>
    <div className="rail-footer">
      <span>local REST only</span>
      <span>no telemetry</span>
    </div>
  </aside>;
}
