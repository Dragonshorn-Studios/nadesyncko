// @ts-nocheck
import { mkdtempSync, readFileSync, rmSync, writeFileSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { bump } from '../scripts/bump-version.mjs';
import { INSTALLER, newestInstaller } from '../scripts/installers.mjs';
import { buildManifest, mayReplace, releaseUrl, writeManifest } from '../scripts/release-manifest.mjs';
import { compareVersions, tagFor, versionOfTag } from '../scripts/semver.mjs';
import { signerArguments, signerEnvironment } from '../scripts/signing.mjs';

const temporary: string[] = [];
function tempDir() {
  const dir = mkdtempSync(join(tmpdir(), 'nadesyncko-release-scripts-'));
  temporary.push(dir);
  return dir;
}

afterEach(() => {
  while (temporary.length) rmSync(temporary.pop()!, { recursive: true, force: true });
});

describe('release versioning', () => {
  it('accepts semantic versions and compares pre-releases before plain releases', () => {
    expect(tagFor('app', '0.1.1')).toBe('app-v0.1.1');
    expect(versionOfTag('app', 'app-v0.1.1')).toBe('0.1.1');
    expect(compareVersions('0.1.1', '0.1.0')).toBe(1);
    expect(compareVersions('1.0.0-beta.1', '1.0.0')).toBe(-1);
    expect(compareVersions('1.0.0', '1.0.0')).toBe(0);
    expect(() => tagFor('app', '1.0.0+build')).toThrow(/Build metadata/);
  });

  it('updates every version-bearing file atomically enough for a release tag', () => {
    const root = tempDir();
    mkdirSync(join(root, 'src-tauri'), { recursive: true });
    writeFileSync(join(root, 'package.json'), '{\n  "version": "0.1.0"\n}\n');
    writeFileSync(join(root, 'package-lock.json'), '{\n  "packages": {\n    "": {\n      "name": "nadesyncko",\n      "version": "0.1.0"\n    }\n  }\n}\n');
    writeFileSync(join(root, 'src-tauri/tauri.conf.json'), '{\n  "version": "0.1.0"\n}\n');
    writeFileSync(join(root, 'src-tauri/Cargo.toml'), '[package]\nversion = "0.1.0"\n');
    writeFileSync(join(root, 'src-tauri/Cargo.lock'), '[[package]]\nname = "nadesyncko"\nversion = "0.1.0"\n');
    const result = bump(root, 'app', '0.1.1');
    expect(result.tag).toBe('app-v0.1.1');
    for (const file of ['package.json', 'package-lock.json', 'src-tauri/tauri.conf.json', 'src-tauri/Cargo.toml', 'src-tauri/Cargo.lock']) {
      expect(readFileSync(join(root, file), 'utf8')).toContain('0.1.1');
    }
  });
});

describe('installer and updater manifest helpers', () => {
  it('recognizes only Nadesyncko setup installers and chooses the newest one', () => {
    expect(INSTALLER.exec('Nadesyncko_0.1.1_x64-setup.exe')?.[1]).toBe('0.1.1');
    expect(INSTALLER.test('Maomao Desktop_0.1.1_x64-setup.exe')).toBe(false);
    expect(newestInstaller([
      { name: 'Nadesyncko_0.1.0_x64-setup.exe', written: 10 },
      { name: 'Nadesyncko_0.1.1_x64-setup.exe', written: 20 },
    ])?.version).toBe('0.1.1');
  });

  it('writes a Tauri updater manifest bound to the signed installer asset', () => {
    const root = tempDir();
    const installer = join(root, 'Nadesyncko_0.1.1_x64-setup.exe');
    const out = join(root, 'latest.json');
    writeFileSync(installer, 'fixture');
    writeFileSync(`${installer}.sig`, 'fixture-signature\n');
    const manifest = writeManifest({ installer, tag: 'app-v0.1.1', repo: 'Dragonshorn-Studios/nadesyncko', out });
    expect(manifest.version).toBe('0.1.1');
    expect(manifest.platforms['windows-x86_64'].signature).toBe('fixture-signature');
    expect(manifest.platforms['windows-x86_64'].url).toBe('https://github.com/Dragonshorn-Studios/nadesyncko/releases/download/app-v0.1.1/Nadesyncko_0.1.1_x64-setup.exe');
    expect(JSON.parse(readFileSync(out, 'utf8')).version).toBe('0.1.1');
  });

  it('never lets an older candidate replace the shared update manifest', () => {
    expect(mayReplace({ version: '0.2.0' }, { version: '0.1.9' })).toBe(false);
    expect(mayReplace({ version: '0.2.0' }, { version: '0.2.0' })).toBe(true);
    expect(mayReplace({ version: '0.2.0' }, { version: '0.2.1' })).toBe(true);
  });

  it('uses GitHub release asset URLs predictably', () => {
    expect(releaseUrl('owner/repo', 'app-v1.0.0', 'Nadesyncko_1.0.0_x64-setup.exe')).toBe('https://github.com/owner/repo/releases/download/app-v1.0.0/Nadesyncko_1.0.0_x64-setup.exe');
    expect(buildManifest({ version: '1.0.0', tag: 'app-v1.0.0', repo: 'owner/repo', installer: resolve('Nadesyncko_1.0.0_x64-setup.exe'), signature: 'sig' }).platforms['windows-x86_64'].signature).toBe('sig');
  });
});

describe('updater signing invocation', () => {
  it('passes the key by file and the password only through the environment', () => {
    expect(signerArguments({ keyPath: 'key', version: '0.1.1', installerPath: 'installer.exe' })).toEqual(['signer', 'sign', '--private-key-path', 'key', '--app-version', '0.1.1', 'installer.exe']);
    const env = signerEnvironment('secret', { TAURI_SIGNING_PRIVATE_KEY: 'must-not-leak-into-file-mode', PATH: 'path' });
    expect(env.TAURI_SIGNING_PRIVATE_KEY).toBeUndefined();
    expect(env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD).toBe('secret');
    expect(env.PATH).toBe('path');
  });
});
