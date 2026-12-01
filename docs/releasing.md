# Releasing Nadesyncko

Nadesyncko is released through the `Release app` GitHub workflow. Because installed updaters download release assets without GitHub credentials, the release repository must remain publicly readable; a private GitHub Releases endpoint is not a working updater channel. The workflow builds the Windows NSIS installer, signs it with the Tauri updater key, writes `latest.json`, and publishes both to GitHub Releases.

## Make a release

1. Set the version in every place that carries it:

   ```sh
   npm run bump -- app 0.1.1
   ```

   The script updates `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json`. Versions are semantic versions; `1.0.0-beta.1` is a pre-release.
2. Commit the version change and push it to `main`.
3. Create the matching GitHub release with tag `app-v0.1.1`, or push that tag directly.

The tag starts `Release app`. The workflow refuses to run when the tag does not match the version in the repository. It then builds `Nadesyncko_<version>_x64-setup.exe`, signs it, uploads it to the versioned release, and updates the shared `app-latest` release's `latest.json` manifest.

`app-latest` is not a downloadable app release. Do not delete it: installed copies read that fixed manifest address to discover updates. Only an equal or newer version replaces the shared manifest, so rerunning an older release cannot roll users back.

## Manual workflow run

The workflow can also be run from Actions. Without **Publish** checked it performs a rehearsal: build, sign, write the manifest, and attach the files to the workflow run without publishing a release. With **Publish** checked it creates the release for the current app version when needed and publishes the installer and manifest.

## Signing

The updater signature is separate from Windows code signing. Each installer is signed with the repository's Tauri updater keypair:

- private key: GitHub secret `TAURI_SIGNING_PRIVATE_KEY`
- key password: GitHub secret `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`
- public key: `src-tauri/tauri.conf.json` under `plugins.updater.pubkey`

The private key and password live locally in `.secrets/` and are ignored by git. Keep a backup outside this machine. If they are lost, existing installations cannot verify future updates and must be reinstalled once with an installer signed by a new keypair.

Create a local keypair with:

```sh
npm run gen:updater-key
```

With `--upload`, the same command stores the private key and password as repository secrets. Build a signed installer locally with:

```sh
npm run build:signed
```

The installer itself is unsigned for Windows SmartScreen; it still warns on first run. The updater signature protects only release downloads and version integrity.
