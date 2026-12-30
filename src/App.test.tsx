import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { applyTheme, loadTheme } from './lib/theme';
import { App } from './App';

import { api } from './lib/ipc';
import type { CaseResolution } from './types';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe('browser shell fixture', () => {
  it('applies the theme immediately and remembers it across launches', async () => {
    const store = new Map<string, string>();
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => store.set(key, value),
    });
    try {
      expect(loadTheme()).toBe('dark');
      render(<App />);
      fireEvent.click(await screen.findByRole('button', { name: /^settings$/i }));
      const select = screen.getByRole('combobox', { name: /theme/i });
      fireEvent.change(select, { target: { value: 'light' } });
      expect(document.documentElement.dataset.theme).toBe('light');
      applyTheme('dark');
      applyTheme(loadTheme());
      expect(document.documentElement.dataset.theme).toBe('light');
      fireEvent.change(select, { target: { value: 'dark' } });
      expect(loadTheme()).toBe('dark');
    } finally {
      vi.unstubAllGlobals();
      delete document.documentElement.dataset.theme;
    }
  });

  it('renders the dashboard demo state outside Tauri', async () => {
    render(<App />);
    expect(await screen.findByRole('heading', { name: /your files, braided together/i })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /dashboard/i })).toHaveClass('active');
    expect(screen.getAllByText(/online/i).length).toBeGreaterThan(0);
    expect(screen.getByText(/Family photos/i)).toBeInTheDocument();
  });

  it('navigates to folders and devices in browser preview mode', async () => {
    render(<App />);
    await screen.findByRole('heading', { name: /your files, braided together/i });
    fireEvent.click(screen.getByRole('button', { name: /folders/i }));
    expect(screen.getByRole('heading', { name: 'Folders' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /add folder/i })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /devices/i }));
    expect(screen.getByRole('heading', { name: 'Devices' })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText(/Nanami workstation/i)).toBeInTheDocument());
  });

  it('opens the removal confirmation from a device card', async () => {
    render(<App />);
    await screen.findByRole('heading', { name: /your files, braided together/i });
    fireEvent.click(screen.getByRole('button', { name: /devices/i }));
    await screen.findByRole('heading', { name: 'Devices' });
    fireEvent.click(screen.getAllByRole('button', { name: /remove/i })[0]);
    expect(await screen.findByRole('dialog')).toBeInTheDocument();
    expect(screen.getByText(/remove remote device/i)).toBeInTheDocument();
  });


  it('shows global incoming and remote transfer progress', async () => {
    render(<App />);
    await screen.findByRole('heading', { name: /your files, braided together/i });
    fireEvent.click(screen.getByRole('button', { name: /transfers/i }));
    expect(await screen.findByRole('heading', { name: 'Transfers' })).toBeInTheDocument();
    expect(await screen.findByText(/downloading here/i)).toBeInTheDocument();
    expect(screen.getByText(/remote devices pulling/i)).toBeInTheDocument();
    expect(screen.getByText('inbox/syncthing-release-notes.md')).toBeInTheDocument();
    expect(screen.getByText('reference/manual.pdf')).toBeInTheDocument();
    expect(screen.getByText(/blocks may come from any peer/i)).toBeInTheDocument();
  });

  it('opens platform installation guidance from devices', async () => {
    render(<App />);
    await screen.findByRole('heading', { name: /your files, braided together/i });
    fireEvent.click(screen.getByRole('button', { name: /^devices$/i }));
    await screen.findByRole('heading', { name: 'Devices' });
    fireEvent.click(screen.getByRole('button', { name: /install elsewhere/i }));
    expect(await screen.findByRole('dialog')).toBeInTheDocument();
    expect(screen.getByText(/install syncthing elsewhere/i)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /unraid/i }));
    expect(screen.getAllByText(/linuxserver\.io/i).length).toBeGreaterThan(0);
    fireEvent.click(screen.getByRole('button', { name: /docker \/ nas/i }));
    expect(screen.getByText(/official syncthing\/syncthing image/i)).toBeInTheDocument();
  });


  it('shows discovered network devices and prefill quick add', async () => {
    render(<App />);
    await screen.findByRole('heading', { name: /your files, braided together/i });
    fireEvent.click(screen.getByRole('button', { name: /^devices$/i }));
    expect(await screen.findByText(/seen on the network/i)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /add discovered device/i }));
    expect(await screen.findByRole('dialog')).toBeInTheDocument();
    expect(screen.getByPlaceholderText(/AAAAAAA/i)).toHaveValue('KZE4W5A-2XEXAMP-LEQA7VJ-XD5M2MG-TIMGL3B-XNPQ6W5-BMTBBZ4-TJXZWIC');
  });

  it('shows folder invitations and opens the acceptance flow', async () => {
    render(<App />);
    await screen.findByRole('heading', { name: /your files, braided together/i });
    fireEvent.click(screen.getByRole('button', { name: /folders/i }));
    expect(await screen.findByText(/folder invitations/i)).toBeInTheDocument();
    expect(screen.getByText('Unraid media')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /accept…/i }));
    expect(await screen.findByRole('dialog')).toBeInTheDocument();
    expect(screen.getByText(/accept shared folder/i)).toBeInTheDocument();
    expect(screen.getByDisplayValue('unraid-media')).toBeInTheDocument();
    expect(screen.getByText(/a calm setup, in four steps/i)).toBeInTheDocument();
  });

  it('keeps one case batch running across views and reports partial failures', async () => {
    const items = ['cats', 'dogs'].map((localPath) => ({ localPath, remotePath: localPath.toUpperCase() }));
    const conflicts = vi.spyOn(api, 'caseConflicts').mockResolvedValue(
      items.map(item => ({ ...item, key: item.localPath, errorCount: 2, affectedPaths: [] })),
    );
    let finish!: (result: CaseResolution) => void;
    const run = vi.spyOn(api, 'resolveCaseConflicts').mockReturnValue(new Promise(resolve => { finish = resolve; }));
    render(<App />);
    const openFolder = async () => {
      fireEvent.click(await screen.findByRole('button', { name: /^folders$/i }));
      fireEvent.click(screen.getAllByRole('button', { name: /^details$/i })[0]);
    };
    await openFolder();
    fireEvent.click(await screen.findByRole('button', { name: /match all 2 remote names/i }));
    expect(run).toHaveBeenCalledWith('family-photos', items);
    fireEvent.click(screen.getByRole('tab', { name: 'Files' }));
    fireEvent.click(screen.getByRole('button', { name: /^dashboard$/i }));
    expect(screen.getByText(/matching 2 local names in the background/i)).toBeInTheDocument();
    await openFolder();
    expect(await screen.findByRole('button', { name: /match all 2 remote names/i })).toBeDisabled();
    conflicts.mockResolvedValue([]);
    finish({ renamed: 1, failures: ['dogs is locked'], rescanWarning: 'Rescan unavailable' });
    expect(await screen.findByText(/renamed 1 of 2/i)).toBeInTheDocument();
    expect(screen.getByText('dogs is locked')).toBeInTheDocument();
    expect(screen.getByText('Rescan unavailable')).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(/match all 2/i)).toBeNull());
    expect(run).toHaveBeenCalledTimes(1);
  });

  it('opens folder detail with friendly case-conflict resolution and file browsing', async () => {
    render(<App />);
    await screen.findByRole('heading', { name: /your files, braided together/i });
    fireEvent.click(screen.getByRole('button', { name: /folders/i }));
    await screen.findByRole('heading', { name: 'Folders' });
    fireEvent.click(screen.getAllByRole('button', { name: /^details$/i })[0]);
    expect(await screen.findByText(/name casing conflict/i)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /match remote name/i })).toBeInTheDocument();
    expect(screen.queryByText(/change the casing on either side/i)).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('tab', { name: /files/i }));
    expect(await screen.findByText(/files syncthing knows about/i)).toBeInTheDocument();
    expect(await screen.findByText('notes.md')).toBeInTheDocument();
  });

});
