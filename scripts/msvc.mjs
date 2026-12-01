// Runs a command inside the MSVC developer environment.
// Rust normally finds the Visual C++ tools itself; this keeps builds stable on
// machines with several Visual Studio installations.
import { execFileSync, spawnSync } from 'node:child_process';
import path from 'node:path';

if (process.platform !== 'win32') {
  const command = process.argv.slice(2).join(' ');
  const result = spawnSync(command, { stdio: 'inherit', shell: true });
  process.exit(result.status ?? 1);
}

const programFiles = process.env['ProgramFiles(x86)'] ?? 'C:\Program Files (x86)';
const vswhere = path.join(programFiles, 'Microsoft Visual Studio', 'Installer', 'vswhere.exe');

let installation;
try {
  installation = execFileSync(vswhere, [
    '-latest', '-products', '*', '-requires', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64',
    '-property', 'installationPath',
  ], { encoding: 'utf8' }).trim().split(/\r?\n/)[0];
} catch {
  installation = '';
}

if (!installation) {
  console.error('No Visual Studio installation with the C++ tools was found. Install the "Desktop development with C++" workload first.');
  process.exit(1);
}

const vcvars = path.join(installation, 'VC', 'Auxiliary', 'Build', 'vcvars64.bat');
const command = process.argv.slice(2).join(' ');
if (!command) {
  console.error('usage: node scripts/msvc.mjs <command> [...args]');
  process.exit(1);
}

const commandLine = `/d /s /c "call "${vcvars}" >nul && ${command}"`;
const result = spawnSync(process.env.ComSpec || 'cmd.exe', [commandLine], {
  stdio: 'inherit',
  windowsVerbatimArguments: true,
});
process.exit(result.status ?? 1);
