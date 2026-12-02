# Agent notes

## Verification commands

- Frontend typecheck: `npm run typecheck`
- Frontend tests: `npm test`
- Frontend production build: `npm run build`
- Rust tests on Windows: `npm run test:rust`
- Full application bundle on Windows: `npm run build:app`
- Signed installer rehearsal: `npm run build:signed`
- Release version bump: `npm run bump -- app <version>`

Rust commands must run through `npm run msvc -- ...` on Windows because this machine can otherwise select a Visual Studio installation without the correct CRT import libraries.

## Project constraints

- Syncthing API access belongs in the Rust backend; the React frontend must never receive the API key.
- Keep the GUI/API listener loopback-only.
- `syncthing` is a child process tree. Closing to the tray leaves it running; quitting Nadesyncko must intentionally stop it gracefully. On Windows it must remain in the kill-on-close job object; spawn it suspended, assign the job, then resume it so Syncthing's monitor cannot create an unprotected worker process.
- Removing folders/devices through the UI changes configuration only and must never delete synchronized files.
- CSS colors belong in the design tokens at the top of `src/styles.css`.
- Never commit `.secrets/`; it contains the Tauri updater private key and password. Release workflow details are in `docs/releasing.md`.
- Before app-update installation, the backend must stop the managed Syncthing child process so the Windows installer cannot orphan it.
