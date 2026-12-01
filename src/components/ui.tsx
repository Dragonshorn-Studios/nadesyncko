import type { ReactNode } from 'react';
import { AlertTriangle, X } from 'lucide-react';
import type { DaemonPhase } from '../types';

export function phaseTone(phase: DaemonPhase): 'good' | 'warn' | 'bad' | 'muted' | 'info' {
  if (phase === 'online') return 'good';
  if (phase === 'starting' || phase === 'stopping') return 'info';
  if (phase === 'unhealthy' || phase === 'exited') return 'bad';
  if (phase === 'missingBinary') return 'warn';
  return 'muted';
}

export function phaseLabel(phase: DaemonPhase): string {
  return {
    missingBinary: 'not installed', stopped: 'stopped', starting: 'starting', online: 'online', unhealthy: 'unhealthy', stopping: 'stopping', exited: 'exited',
  }[phase];
}

export function StatusPill({ tone = 'muted', children, pulse = false }: { tone?: 'good' | 'warn' | 'bad' | 'muted' | 'info'; children: ReactNode; pulse?: boolean }) {
  return <span className={`status-pill ${tone} ${pulse ? 'pulse' : ''}`}><span className="status-dot" />{children}</span>;
}

export function ProgressBar({ value, tone = 'accent', label }: { value: number; tone?: 'accent' | 'good' | 'warn' | 'bad'; label?: string }) {
  const width = Math.max(0, Math.min(100, value));
  return <div className={`progress-track ${tone}`} role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(width)} aria-label={label}>
    <span style={{ width: `${width}%` }} />
  </div>;
}

export function EmptyState({ icon, title, children }: { icon: ReactNode; title: string; children?: ReactNode }) {
  return <div className="empty-state"><div className="empty-icon">{icon}</div><h2>{title}</h2>{children && <p>{children}</p>}</div>;
}

export function Modal({ title, subtitle, children, onClose, wide = false }: { title: string; subtitle?: string; children: ReactNode; onClose: () => void; wide?: boolean }) {
  return <div className="modal-backdrop" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
    <section className={`modal-card ${wide ? 'wide' : ''}`} role="dialog" aria-modal="true" aria-labelledby="modal-title">
      <header className="modal-header">
        <div><h2 id="modal-title">{title}</h2>{subtitle && <p>{subtitle}</p>}</div>
        <button type="button" className="icon-button" aria-label="Close dialog" onClick={onClose}><X size={15} /></button>
      </header>
      {children}
    </section>
  </div>;
}

export function ConfirmDialog({ title, message, confirmLabel, danger = false, busy = false, onConfirm, onCancel }: {
  title: string; message: ReactNode; confirmLabel: string; danger?: boolean; busy?: boolean; onConfirm: () => void; onCancel: () => void;
}) {
  return <Modal title={title} onClose={onCancel}>
    <div className="confirm-body"><AlertTriangle size={20} className={danger ? 'danger-text' : 'warning-text'} /><div className="confirm-message">{message}</div></div>
    <footer className="modal-actions">
      <button type="button" className="ghost-button" onClick={onCancel}>Cancel</button>
      <button type="button" className={danger ? 'danger-solid-button' : 'primary-button'} disabled={busy} onClick={onConfirm}>{busy ? 'Working…' : confirmLabel}</button>
    </footer>
  </Modal>;
}

export function Toggle({ checked, onChange, label, description, disabled = false }: { checked: boolean; onChange: (checked: boolean) => void; label: string; description?: string; disabled?: boolean }) {
  return <label className={`toggle-row ${disabled ? 'disabled' : ''}`}>
    <input type="checkbox" checked={checked} disabled={disabled} onChange={(event) => onChange(event.target.checked)} />
    <span className="toggle-visual" aria-hidden="true" />
    <span><strong>{label}</strong>{description && <small>{description}</small>}</span>
  </label>;
}
