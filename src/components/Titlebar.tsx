import { useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Copy, Download, Loader2, Minus, Square, X } from 'lucide-react';
import { isTauri } from '../lib/ipc';
import type { DaemonStatus, UpdateInfo, UpdateProgress } from '../types';
import { phaseLabel, phaseTone, StatusPill } from './ui';

export function Titlebar({ daemon, updateInfo, updateProgress, updateInstalling = false, updateRestarting = false, onUpdateClick }: {
  daemon: DaemonStatus | null;
  updateInfo?: UpdateInfo | null;
  updateProgress?: UpdateProgress | null;
  updateInstalling?: boolean;
  updateRestarting?: boolean;
  onUpdateClick?: () => void;
}) {
  const [maximized, setMaximized] = useState(false);
  const tauri = isTauri();
  const appWindow = tauri ? getCurrentWindow() : null;

  useEffect(() => {
    if (!appWindow) return;
    void appWindow.isMaximized().then(setMaximized).catch(() => undefined);
  }, [appWindow]);

  const toggleMaximize = () => {
    if (!appWindow) return;
    void appWindow.toggleMaximize().then(() => appWindow.isMaximized().then(setMaximized));
  };

  return <header className="titlebar" data-tauri-drag-region onDoubleClick={toggleMaximize}>
    <div className="titlebar-brand" data-tauri-drag-region>
      <img src="/brand/nadesyncko-mark.png" alt="" />
      <span>Nadesyncko</span>
    </div>
    {daemon && <div className="titlebar-status"><StatusPill tone={phaseTone(daemon.phase)} pulse={daemon.phase === 'starting' || daemon.phase === 'stopping'}>{phaseLabel(daemon.phase)}</StatusPill></div>}
    {updateInfo && (() => {
      const percent = updateProgress?.total ? Math.min(100, Math.round((updateProgress.received / updateProgress.total) * 100)) : null;
      const label = updateRestarting ? 'Restarting…' : updateInstalling ? (percent === null ? 'Downloading…' : `Downloading ${percent}%`) : `Update ${updateInfo.version}`;
      return <button type="button" className={`titlebar-update ${updateInstalling || updateRestarting ? 'installing' : ''}`} disabled={updateInstalling || updateRestarting} title={updateInstalling ? 'Downloading and installing the update…' : `Nadesyncko ${updateInfo.version} is available — download and install`} onClick={onUpdateClick}>
        {updateInstalling && <span className="titlebar-update-fill" style={{ width: `${percent ?? 6}%` }} />}
        {updateInstalling || updateRestarting ? <Loader2 size={12} className="spin" /> : <Download size={12} />}
        <span className="titlebar-update-label">{label}</span>
      </button>;
    })()}
    <div className="titlebar-drag-space" data-tauri-drag-region />
    <div className="window-controls">
      <button className="window-control" aria-label="Minimize window" disabled={!tauri} onClick={() => void appWindow?.minimize()}><Minus size={14} /></button>
      <button className="window-control" aria-label={maximized ? 'Restore window' : 'Maximize window'} disabled={!tauri} onClick={toggleMaximize}>{maximized ? <Copy size={12} /> : <Square size={12} />}</button>
      <button className="window-control close" aria-label="Close window" disabled={!tauri} onClick={() => void appWindow?.close()}><X size={15} /></button>
    </div>
  </header>;
}
