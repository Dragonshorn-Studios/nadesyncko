import { Activity as ActivityIcon, TerminalSquare } from 'lucide-react';
import { formatTime } from '../lib/format';
import type { ActivityItem, LogLine } from '../types';
import { EmptyState } from './ui';

export function Activity({ activity, logs }: { activity: ActivityItem[]; logs: LogLine[] }) {
  const orderedActivity = [...activity].reverse();
  const orderedLogs = [...logs].reverse();
  return <div className="page-fade">
    <header className="page-header"><div><p className="eyebrow">live journal</p><h1>Activity</h1><p className="subtle">Syncthing events, lifecycle transitions and daemon output. API keys are never rendered here.</p></div></header>
    <div className="activity-grid">
      <section className="panel activity-panel">
        <div className="panel-title-row"><div><p className="eyebrow">events</p><h2>Synchronization journal</h2></div><ActivityIcon size={16} className="muted-icon" /></div>
        {!orderedActivity.length && <EmptyState icon={<ActivityIcon size={22} />} title="Nothing has happened yet" />}
        <div className="timeline">{orderedActivity.map((item) => <div className={`timeline-row ${item.kind}`} key={item.id}><span className="timeline-time">{formatTime(item.atUnix)}</span><span className="timeline-kind">{item.kind}</span><p>{item.message}</p></div>)}</div>
      </section>
      <section className="panel log-panel">
        <div className="panel-title-row"><div><p className="eyebrow">process output</p><h2>Syncthing log</h2></div><TerminalSquare size={16} className="muted-icon" /></div>
        {!orderedLogs.length && <EmptyState icon={<TerminalSquare size={22} />} title="No process output" />}
        <div className="log-list">{orderedLogs.map((line, index) => <div className={`log-row ${line.stream}`} key={`${line.atUnix}-${index}`}><span>{formatTime(line.atUnix)}</span><code>{line.line}</code></div>)}</div>
      </section>
    </div>
  </div>;
}
