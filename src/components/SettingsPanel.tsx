import { useEffect, useState } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import { listen } from '@tauri-apps/api/event';
import { CloudDownload, FileSearch, RefreshCcw, Save, ShieldCheck } from 'lucide-react';
import { api, isTauri } from '../lib/ipc';
import { saveTheme } from '../lib/theme';
import { errorText, formatBytes } from '../lib/format';
import type { EngineStatus, ReleaseProgress, Settings, UpdateInfo, UpdateProgress } from '../types';
import { ProgressBar, StatusPill, Toggle } from './ui';

export function SettingsPanel({ settings, engine, releaseProgress, onSaved, refresh, onError }: {
  settings: Settings;
  engine: EngineStatus;
  releaseProgress: ReleaseProgress | null;
  onSaved: (settings: Settings) => void;
  refresh: () => Promise<void>;
  onError: (message: string) => void;
}) {
  const [draft, setDraft] = useState(settings);
  const [busy, setBusy] = useState('');
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [updateBusy, setUpdateBusy] = useState<'check' | 'install' | ''>('');
  const [updateMessage, setUpdateMessage] = useState('');
  const [updateProgress, setUpdateProgress] = useState<UpdateProgress | null>(null);
  const dirty = JSON.stringify(draft) !== JSON.stringify(settings);
  useEffect(() => setDraft(settings), [settings]);
  useEffect(() => {
    if (!isTauri()) return undefined;
    let unlisten: (() => void) | undefined;
    void listen<UpdateProgress>('nadesyncko://update-progress', (event) => setUpdateProgress(event.payload)).then((stop) => { unlisten = stop; });
    return () => unlisten?.();
  }, []);

  const act = async (name: string, action: () => Promise<unknown>) => {
    setBusy(name); try { await action(); await refresh(); } catch (error) { onError(errorText(error)); } finally { setBusy(''); }
  };
  const save = async () => {
    setBusy('save');
    try { onSaved(await api.saveSettings(draft)); } catch (error) { onError(errorText(error)); } finally { setBusy(''); }
  };
  const chooseBinary = async () => {
    if (!isTauri()) return;
    try {
      const picked = await open({ multiple: false, title: 'Choose a Syncthing executable', filters: [{ name: 'Syncthing executable', extensions: ['exe', ''] }] });
      if (typeof picked === 'string') setDraft((row) => ({ ...row, customBinaryPath: picked }));
    } catch (error) { onError(errorText(error)); }
  };
  const checkForUpdates = async () => {
    setUpdateBusy('check'); setUpdateMessage(''); setUpdateInfo(null);
    try {
      const info = await api.updateCheck();
      setUpdateInfo(info);
      setUpdateMessage(info ? `Nadesyncko ${info.version} is available.` : 'Nadesyncko is up to date.');
    } catch (error) { setUpdateMessage(errorText(error)); }
    finally { setUpdateBusy(''); }
  };
  const installUpdate = async () => {
    setUpdateBusy('install'); setUpdateMessage(''); setUpdateProgress(null);
    try {
      await api.updateInstall();
      setUpdateMessage('The signed installer is running; Nadesyncko will restart if the update completes. Syncthing is stopped gracefully during the restart.');
    } catch (error) { setUpdateMessage(errorText(error)); }
    finally { setUpdateBusy(''); }
  };
  const updatePercent = updateProgress?.total ? Math.min(100, Math.round((updateProgress.received / updateProgress.total) * 100)) : null;
  const downloadPercent = releaseProgress?.total ? (releaseProgress.received / releaseProgress.total) * 100 : null;

  return <div className="page-fade settings-page">
    <header className="page-header"><div><p className="eyebrow">local control</p><h1>Settings</h1><p className="subtle">Behavior is explicit: quitting Nadesyncko stops its child Syncthing process; closing to the tray only hides the window.</p></div><button type="button" className="primary-button" disabled={!dirty || busy === 'save'} onClick={() => void save()}><Save size={15} />{busy === 'save' ? 'Saving…' : 'Save changes'}</button></header>

    <div className="settings-grid">
      <section className="panel settings-panel">
        <div className="panel-title-row"><div><p className="eyebrow">behavior</p><h2>Application</h2></div></div>
        <div className="form-grid settings-form">
          <label>
            <span>Theme</span>
            <select defaultValue={document.documentElement.dataset.theme ?? 'dark'} onChange={(event) => {
              try { saveTheme(event.target.value === 'light' ? 'light' : 'dark'); }
              catch { onError('Theme applied for this session. Could not save it on this device.'); }
            }}>
              <option value="dark">Dark</option>
              <option value="light">Light</option>
            </select>
            <small>Changes immediately and saves on this device.</small>
          </label>
          <label><span>Loopback GUI/API port</span><input type="number" min={1024} max={65535} value={draft.guiPort} onChange={(event) => setDraft((row) => ({ ...row, guiPort: Number(event.target.value) }))} /><small>Changing the port applies on the next daemon start. If the default port is occupied, Nadesyncko automatically reserves the next free loopback port.</small></label>
          <Toggle checked={draft.autoStart} onChange={(autoStart) => setDraft((row) => ({ ...row, autoStart }))} label="Start Syncthing with Nadesyncko" description="The child process starts after the application shell is ready." />
          <Toggle checked={draft.closeToTray} onChange={(closeToTray) => setDraft((row) => ({ ...row, closeToTray }))} label="Close window to tray" description="Syncthing keeps running while hidden. Quit from the tray to stop it gracefully." />
          <Toggle checked={draft.launchMinimized} onChange={(launchMinimized) => setDraft((row) => ({ ...row, launchMinimized }))} label="Launch minimized" description="Start in the tray without showing the main window." />
          <Toggle checked={draft.startPaused} onChange={(startPaused) => setDraft((row) => ({ ...row, startPaused }))} label="Start synchronization paused" description="Passed to Syncthing at launch; individual folders and devices can be resumed later." />
          <Toggle checked={draft.checkBinaryUpdates} onChange={(checkBinaryUpdates) => setDraft((row) => ({ ...row, checkBinaryUpdates }))} label="Check for Syncthing updates" description="Checks GitHub metadata only. Downloads always require an explicit click." />
        </div>
      </section>

      <section className="panel settings-panel">
        <div className="panel-title-row"><div><p className="eyebrow">embedded engine</p><h2>Syncthing binary</h2></div>{engine.binary ? <StatusPill tone="good">{engine.binary.version ?? 'installed'}</StatusPill> : <StatusPill tone="warn">missing</StatusPill>}</div>
        <div className="engine-summary">
          <div><span>Active binary</span><code>{engine.binary?.path ?? 'not found'}</code></div>
          <div><span>Managed release</span><strong>{engine.managedVersion ?? 'none'}</strong></div>
          <div><span>Latest release</span><strong>{engine.latestVersion ?? 'not checked'}</strong></div>
          <div><span>Release asset</span><strong>{engine.platformAsset}</strong></div>
        </div>
        {engine.lastError && <div className="error-banner small">{engine.lastError}</div>}
        {releaseProgress && releaseProgress.phase !== 'done' && <div className="engine-progress"><span>{releaseProgress.phase}{downloadPercent != null ? ` · ${formatBytes(releaseProgress.received)} / ${formatBytes(releaseProgress.total)}` : ''}</span><ProgressBar value={downloadPercent ?? 12} /></div>}
        <div className="card-actions">
          <button type="button" className="primary-button" disabled={engine.busy || busy === 'install'} onClick={() => act('install', () => api.engineInstall())}><CloudDownload size={14} />{engine.binary ? (engine.updateAvailable ? `Install ${engine.updateAvailable}` : 'Reinstall latest') : 'Download Syncthing'}</button>
          <button type="button" className="ghost-button" disabled={busy === 'check'} onClick={() => act('check', () => api.engineCheckUpdates())}><RefreshCcw size={14} />Check updates</button>
        </div>
        <div className="custom-binary-box">
          <label><span>Custom executable (optional)</span><div className="input-action"><input value={draft.customBinaryPath ?? ''} onChange={(event) => setDraft((row) => ({ ...row, customBinaryPath: event.target.value || null }))} placeholder="Leave empty to use the managed download" /><button type="button" className="ghost-button small" onClick={() => void chooseBinary()}><FileSearch size={13} />Browse</button></div><small>Used instead of the managed copy when set. Updates never overwrite a custom executable.</small></label>
        </div>
      </section>

      <section className="panel settings-panel">
        <div className="panel-title-row"><div><p className="eyebrow">desktop shell</p><h2>Nadesyncko updates</h2></div><button type="button" className="ghost-button small" disabled={Boolean(updateBusy)} onClick={() => void checkForUpdates()}><RefreshCcw size={13} className={updateBusy === 'check' ? 'spin' : ''} />Check app</button></div>
        <p className="settings-copy">Checks the signed release manifest published by the Nadesyncko release workflow. This is separate from the embedded Syncthing engine download.</p>
        {updateMessage && <div className="settings-message">{updateMessage}</div>}
        {updateInfo && <div className="update-card"><div><strong>Version {updateInfo.version}</strong>{updateInfo.date && <span>{new Date(updateInfo.date).toLocaleString()}</span>}{updateInfo.notes && <p>{updateInfo.notes}</p>}</div><button type="button" className="primary-button" disabled={Boolean(updateBusy)} onClick={() => void installUpdate()}>{updateBusy === 'install' ? 'Installing…' : 'Install update'}</button></div>}
        {updateProgress && <div className="update-progress"><ProgressBar value={updatePercent ?? 8} /><span>{updatePercent === null ? 'Downloading update…' : `Downloading update · ${updatePercent}%`}</span></div>}
      </section>

      <section className="panel settings-panel trust-panel">
        <div className="panel-title-row"><div><p className="eyebrow">trust boundary</p><h2>What lives where</h2></div><ShieldCheck size={17} className="muted-icon" /></div>
        <ul className="trust-list">
          <li><strong>REST API</strong><span>Loopback only, authenticated by the API key generated inside Syncthing's private config.</span></li>
          <li><strong>Downloads</strong><span>GitHub release archives are SHA-256 verified against Syncthing's published checksum listing before extraction.</span></li>
          <li><strong>Process lifetime</strong><span>hiding keeps Syncthing alive; Quit or closing without tray gracefully asks it to shut down, with a bounded fallback kill.</span></li>
          <li><strong>Files</strong><span>Nadesyncko edits Syncthing configuration through REST. Removing a folder or device never deletes synchronized files.</span></li>
        </ul>
      </section>
    </div>
  </div>;
}
