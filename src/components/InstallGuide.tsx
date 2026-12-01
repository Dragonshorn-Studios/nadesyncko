import { useState } from 'react';
import { Check, Copy, DownloadCloud, KeyRound, MonitorDown, ShieldCheck } from 'lucide-react';
import { Modal } from './ui';

type PlatformId = 'windows' | 'linux' | 'macos' | 'unraid' | 'docker';

interface InstallStep {
  title: string;
  body: string;
  command?: string;
}

interface PlatformGuide {
  id: PlatformId;
  label: string;
  tagline: string;
  steps: InstallStep[];
  note: string;
}

const linuxInstall = `sudo mkdir -p /etc/apt/keyrings
sudo curl -L -o /etc/apt/keyrings/syncthing-archive-keyring.gpg https://syncthing.net/release-key.gpg
echo "deb [signed-by=/etc/apt/keyrings/syncthing-archive-keyring.gpg] https://apt.syncthing.net/ syncthing stable-v2" | sudo tee /etc/apt/sources.list.d/syncthing.list
sudo apt-get update
sudo apt-get install syncthing`;

const dockerCompose = `services:
  syncthing:
    image: syncthing/syncthing:latest
    container_name: syncthing
    hostname: syncthing
    environment:
      - PUID=1000
      - PGID=1000
    volumes:
      - /srv/syncthing:/var/syncthing
    ports:
      - 8384:8384
      - 22000:22000/tcp
      - 22000:22000/udp
      - 21027:21027/udp
    restart: unless-stopped`;

const guides: PlatformGuide[] = [
  {
    id: 'windows',
    label: 'Windows',
    tagline: 'Best for another desktop, laptop, or home server running Windows.',
    steps: [
      {
        title: 'Install with winget',
        body: 'Open Windows Terminal, PowerShell, or Command Prompt on the other Windows machine and install the exact Syncthing package.',
        command: 'winget install -e --id Syncthing.Syncthing',
      },
      {
        title: 'Start Syncthing',
        body: 'Run Syncthing once. For a normal desktop, the Syncthing Windows Setup or SyncTrayzor integration from syncthing.net/downloads is friendlier because it provides autostart and tray behavior.',
        command: 'syncthing serve',
      },
      {
        title: 'Open its local GUI',
        body: 'On that machine, open the GUI at http://127.0.0.1:8384 and copy its device ID from Actions → Show ID.',
      },
    ],
    note: 'For an always-on Windows server, prefer a startup task or service-oriented integration rather than leaving a terminal window open.',
  },
  {
    id: 'linux',
    label: 'Linux',
    tagline: 'Debian and Ubuntu use Syncthing’s first-party stable-v2 APT repository.',
    steps: [
      {
        title: 'Install the repository and package',
        body: 'These commands are for Debian/Ubuntu. Other distributions can usually install syncthing from their own package manager, though the version may lag behind.',
        command: linuxInstall,
      },
      {
        title: 'Run it as your user',
        body: 'Most desktop and home-server installs can use the user service. This starts Syncthing after login without running it as root.',
        command: 'systemctl --user enable --now syncthing',
      },
      {
        title: 'Find the device ID',
        body: 'Open http://127.0.0.1:8384 on that Linux machine, or run the command below and copy the printed ID.',
        command: 'syncthing device-id',
      },
    ],
    note: 'For headless servers, read your distribution’s systemd notes before enabling lingering or system services. Do not expose the GUI beyond localhost without authentication.',
  },
  {
    id: 'macos',
    label: 'macOS',
    tagline: 'Use the native Syncthing.app bundle for desktops, or Homebrew for a service-style install.',
    steps: [
      {
        title: 'Install the native app',
        body: 'For a normal Mac, install the official Syncthing.app bundle. It provides the menu-bar integration, login startup, updates, and its own embedded Syncthing binary.',
        command: 'brew install --cask syncthing-app',
      },
      {
        title: 'Or install the command-line daemon',
        body: 'For a headless or terminal-oriented setup, install the Homebrew formula instead. Do not run both wrappers against the same default Syncthing configuration.',
        command: 'brew install syncthing',
      },
      {
        title: 'Start it automatically',
        body: 'Homebrew can register Syncthing as a user service. The GUI remains available at http://127.0.0.1:8384.',
        command: 'brew services start syncthing',
      },
    ],
    note: 'The native bundle needs a recent supported macOS release and manages its own instance; avoid running a second Syncthing wrapper at the same time.',
  },
  {
    id: 'unraid',
    label: 'Unraid',
    tagline: 'Use the Community Apps template backed by the LinuxServer.io image.',
    steps: [
      {
        title: 'Install from Apps',
        body: 'Open the Unraid WebGUI → Apps, search for Syncthing, and choose the LinuxServer.io repository template.',
      },
      {
        title: 'Map storage deliberately',
        body: 'Map /config to your appdata share, then map each Unraid share you want synchronized to a clear container path such as /data/media or /data/documents. Do not synchronize through vague overlapping mounts.',
      },
      {
        title: 'Keep the required ports',
        body: 'Keep 8384 for the WebUI, 22000 TCP and UDP for transfers, and 21027 UDP for local discovery unless you intentionally use custom ports.',
      },
      {
        title: 'Secure the WebUI',
        body: 'The container WebUI is reachable on the LAN at http://UNRAID-IP:8384. Open it, go to Actions → Settings → GUI, and set a strong username/password before doing anything else.',
      },
    ],
    note: 'Suggested template values: PUID 99, PGID 100, TZ set to your timezone. Verify ownership expectations for the shares you map.',
  },
  {
    id: 'docker',
    label: 'Docker / NAS',
    tagline: 'For generic Docker hosts and NAS appliances that support compose files.',
    steps: [
      {
        title: 'Create a compose file',
        body: 'This uses the official syncthing/syncthing image. Replace /srv/syncthing with a persistent host directory that the container user may write to.',
        command: dockerCompose,
      },
      {
        title: 'Start it',
        body: 'Start the container from the directory containing compose.yaml.',
        command: 'docker compose up -d',
      },
      {
        title: 'Prefer host networking on LANs',
        body: 'Bridge networking can weaken local discovery. On a trusted LAN, host networking often performs better, but then Syncthing controls the host ports directly.',
        command: 'docker run -d --network=host -v /srv/syncthing:/var/syncthing syncthing/syncthing:latest',
      },
    ],
    note: 'The container GUI listens broadly by default so it can be reached through Docker. Set GUI authentication and TLS before exposing it beyond localhost or a trusted LAN.',
  },
];

function CopyButton({ text, label = 'Copy' }: { text: string; label?: string }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    await navigator.clipboard?.writeText(text);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1400);
  };
  return <button type="button" className="ghost-button small copy-command" onClick={() => void copy()}>{copied ? <Check size={13} /> : <Copy size={13} />}{copied ? 'Copied' : label}</button>;
}

function CommandBlock({ command }: { command: string }) {
  return <div className="command-block"><pre>{command}</pre><CopyButton text={command} /></div>;
}

export function InstallGuide({ localDeviceId, onClose }: { localDeviceId: string; onClose: () => void }) {
  const [platform, setPlatform] = useState<PlatformId>('windows');
  const guide = guides.find((item) => item.id === platform) ?? guides[0];
  return <Modal title="Install Syncthing elsewhere" subtitle="Choose the target platform, then pair the two device IDs in both directions." onClose={onClose} wide>
    <div className="install-identity">
      <div><KeyRound size={15} /><span>This machine's device ID</span><code>{localDeviceId || 'Syncthing offline'}</code></div>
      {localDeviceId && <CopyButton text={localDeviceId} label="Copy ID" />}
    </div>
    <div className="install-layout">
      <nav className="install-tabs" aria-label="Installation platforms">
        {guides.map((item) => <button key={item.id} type="button" className={platform === item.id ? 'active' : ''} onClick={() => setPlatform(item.id)}>
          <MonitorDown size={14} /><span>{item.label}</span>
        </button>)}
      </nav>
      <section className="install-content">
        <p className="install-tagline">{guide.tagline}</p>
        {guide.steps.map((step, index) => <article className="install-step" key={step.title}>
          <span className="install-step-number">{index + 1}</span>
          <div><h3>{step.title}</h3><p>{step.body}</p>{step.command && <CommandBlock command={step.command} />}</div>
        </article>)}
        <div className="install-note"><ShieldCheck size={15} /><span>{guide.note}</span></div>
      </section>
    </div>
    <footer className="install-footer">
      <DownloadCloud size={15} />
      <span><strong>After installing:</strong> copy the new machine's device ID into Nadesyncko, and add this machine's ID on the new machine. Accept any pending introductions, then share folders only with the devices you trust.</span>
    </footer>
  </Modal>;
}
