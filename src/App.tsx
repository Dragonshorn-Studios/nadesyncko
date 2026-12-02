import { useCallback, useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { api, isTauri } from './lib/ipc';
import { errorText } from './lib/format';
import type { ActivityItem, Bootstrap, DaemonStatus, EngineStatus, LogLine, ReleaseProgress, Settings, SyncSnapshot, UpdateInfo, UpdateProgress, View } from './types';
import { Titlebar } from './components/Titlebar';
import { Sidebar } from './components/Sidebar';
import { Dashboard } from './components/Dashboard';
import { Folders } from './components/Folders';
import { Transfers } from './components/Transfers';
import { Devices } from './components/Devices';
import { Activity } from './components/Activity';
import { SettingsPanel } from './components/SettingsPanel';
import { phaseLabel } from './components/ui';

export function App() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [engine, setEngine] = useState<EngineStatus | null>(null);
  const [daemon, setDaemon] = useState<DaemonStatus | null>(null);
  const [sync, setSync] = useState<SyncSnapshot | null>(null);
  const [activity, setActivity] = useState<ActivityItem[]>([]);
  const [logs, setLogs] = useState<LogLine[]>([]);
  const [releaseProgress, setReleaseProgress] = useState<ReleaseProgress | null>(null);
  const [view, setView] = useState<View>('dashboard');
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState('');
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgress | null>(null);
  const [updateInstalling, setUpdateInstalling] = useState(false);
  const [updateRestarting, setUpdateRestarting] = useState(false);

  const applyBootstrap = useCallback((boot: Bootstrap) => {
    setSettings(boot.settings);
    setEngine(boot.engine);
    setDaemon(boot.daemon);
    setSync(boot.sync);
    setActivity(boot.activity);
    setLogs(boot.logs);
  }, []);

  const refresh = useCallback(async () => {
    try {
      applyBootstrap(await api.getBootstrap());
      setError('');
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoading(false);
    }
  }, [applyBootstrap]);

  useEffect(() => { void refresh(); }, [refresh]);

  useEffect(() => {
    if (!isTauri()) return;
    const unlisteners: Array<Promise<() => void>> = [
      listen<DaemonStatus>('nadesyncko://daemon', (event) => setDaemon(event.payload)),
      listen<SyncSnapshot>('nadesyncko://sync', (event) => setSync(event.payload)),
      listen<ActivityItem>('nadesyncko://activity', (event) => setActivity((rows) => [...rows, event.payload].slice(-260))),
      listen<LogLine>('nadesyncko://log', (event) => setLogs((rows) => [...rows, event.payload].slice(-320))),
      listen<UpdateProgress>('nadesyncko://update-progress', (event) => setUpdateProgress(event.payload)),
      listen<ReleaseProgress>('nadesyncko://release', (event) => {
        setReleaseProgress(event.payload);
        if (event.payload.phase === 'done' || event.payload.phase === 'failed') void refresh();
      }),
    ];
    return () => { unlisteners.forEach((unlisten) => void unlisten.then((fn) => fn()).catch(() => undefined)); };
  }, [refresh]);


  useEffect(() => {
    let cancelled = false;
    const check = async () => {
      try {
        const info = await api.updateCheck();
        if (!cancelled) setUpdateInfo(info);
      } catch {
        if (!cancelled) setUpdateInfo(null);
      }
    };
    void check();
    const timer = window.setInterval(() => void check(), 30 * 60 * 1000);
    return () => { cancelled = true; window.clearInterval(timer); };
  }, []);

  const installUpdate = useCallback(async () => {
    if (updateInstalling || updateRestarting) return;
    setUpdateInstalling(true);
    setUpdateProgress(null);
    try {
      await api.updateInstall();
      setUpdateRestarting(true);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setUpdateInstalling(false);
      setUpdateProgress(null);
    }
  }, [updateInstalling, updateRestarting]);

  const daemonAction = useCallback(async (kind: 'start' | 'stop' | 'restart') => {
    setBusy(kind);
    try {
      if (kind === 'start') await api.daemonStart();
      if (kind === 'stop') await api.daemonStop();
      if (kind === 'restart') await api.daemonRestart();
      await refresh();
    } catch (err) {
      setError(errorText(err));
    } finally { setBusy(''); }
  }, [refresh]);

  if (loading || !settings || !engine || !daemon || !sync) {
    return <div className="window-frame"><Titlebar daemon={daemon} /><main className="loading-screen"><img src="/brand/nadesyncko-mark.png" alt="" /><span>Braiding the first threads…</span></main></div>;
  }

  return <div className="window-frame">
    <Titlebar daemon={daemon} updateInfo={updateInfo} updateProgress={updateProgress} updateInstalling={updateInstalling} updateRestarting={updateRestarting} onUpdateClick={() => void installUpdate()} />
    <div className="app-shell">
      <Sidebar view={view} onNavigate={setView} daemon={daemon} busy={Boolean(busy)} onStart={() => void daemonAction('start')} onStop={() => void daemonAction('stop')} onRestart={() => void daemonAction('restart')} />
      <main className="main-panel">
        {error && <button type="button" className="error-banner dismissible" onClick={() => setError('')} title="Dismiss error">{error}</button>}
        {view === 'dashboard' && <Dashboard engine={engine} daemon={daemon} sync={sync} releaseProgress={releaseProgress} refresh={refresh} onError={setError} />}
        {view === 'folders' && <Folders sync={sync} refresh={refresh} onError={setError} />}
        {view === 'transfers' && <Transfers sync={sync} />}
        {view === 'devices' && <Devices sync={sync} refresh={refresh} onError={setError} />}
        {view === 'activity' && <Activity activity={activity} logs={logs} />}
        {view === 'settings' && <SettingsPanel settings={settings} engine={engine} releaseProgress={releaseProgress} onSaved={setSettings} refresh={refresh} onError={setError} />}
        <footer className="app-footer"><span>Syncthing {daemon.binaryVersion ?? 'not installed'} · {phaseLabel(daemon.phase)}</span><span>API bound to 127.0.0.1:{settings.guiPort}</span></footer>
      </main>
    </div>
  </div>;
}
