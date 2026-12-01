import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { App } from './App';

afterEach(cleanup);

describe('browser shell fixture', () => {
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

});
