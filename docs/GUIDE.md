# Daytrace guide

## Install

1. Download `Daytrace_0.1.0_x64-setup.exe` and `SHA256SUMS.txt` from the [latest release](https://github.com/fabwaseem/daytrace/releases/latest).
2. Check the download. The result must match the line in `SHA256SUMS.txt`:

   ```powershell
   Get-FileHash .\Daytrace_0.1.0_x64-setup.exe
   ```

3. Open the installer. It is not signed, so Windows may show "Windows protected your PC". If the checksum matches, choose **More info**, then **Run anyway**.

Daytrace installs for your user only. It needs WebView2, which is part of Windows 11; the installer downloads it from Microsoft if it is missing.

## Use

1. Answer the welcome screen. Nothing is recorded before that.
2. Add your clients and projects under **Projects**, with rates if you bill by the hour.
3. Work as usual. You can close the window; recording goes on in the tray.
4. Open **Review** at the end of the day and go through the blocks. Daytrace learns rules from your answers.
5. Open **Timesheets** to see finished work that is on no sheet yet. Read the drafted descriptions, then save the PDF. That marks the time as sent.

To look around first, choose **Settings, Data, Look at sample data**. The sample stays separate from your own data.

Press <kbd>?</kbd> for all shortcuts and <kbd>Ctrl K</kbd> for commands. To stop recording completely, choose **Quit and stop recording** in the tray menu.

### How time is counted

- **Idle:** after the limit without input, the time since your last input becomes a break. Programs marked "count as active" are exempt.
- **Lock and sleep** end the activity at once.
- **Clock changes:** an hour that comes round again is not counted twice, and skipped time is not counted.
- **Time zones:** days are shown in your system's current time zone. After travelling, past days are cut by the new zone.

## Privacy

- The database is encrypted with AES-256 (SQLCipher) and stored in `%LOCALAPPDATA%\app.daytrace.desktop` unless you move it. Its key is in Windows Credential Manager. This protects a copied file or a lost disk, but not against a program that runs as you.
- Save the recovery key under **Settings, Data**. Without it, data cannot be opened on another PC.
- Website names are off by default. When on, only the site's name is kept, never the full address or the page.
- Browser windows that say they are private are kept as private time only. This relies on how the browser names such windows.
- Making a program private or hiding a word also cleans what was recorded before.
- **Export all data** writes a readable file that is not encrypted.
- Daytrace makes no network calls by itself and has no automatic updates.

## Questions

**Can it see what I type or what is on my screen?** No. It reads the program's name and window title, whether there was recent input, and the site's name if you allow that.

**Do I need to check the drafted descriptions?** Yes. They are keywords from window titles, and Daytrace does not recognise people's names.

**How do I update?** Install the newer release over the old one. Your data stays.

**How do I remove everything?** Uninstall Daytrace, then delete `%LOCALAPPDATA%\app.daytrace.desktop` and the Daytrace entries in Credential Manager. This cannot be undone.

## Development

The app is Rust with Tauri in `src-tauri` and React with TypeScript in `src`. Run `cargo` inside the project folder, because `.cargo/config.toml` holds the settings that link the encryption.

To develop with invented activity and separate data, set these first:

| Variable | Effect |
|---|---|
| `DAYTRACE_DATA_DIR` | Uses this folder and its own entries in Credential Manager |
| `DAYTRACE_SOURCE` | `synthetic` for invented activity, `none` for no recording |
| `DAYTRACE_FILES_DIR` | Replaces file dialogs with this folder |
| `DAYTRACE_ONLY_PIDS` | Ignores windows of all other processes |

Checks:

```powershell
pnpm typecheck
pnpm lint
pnpm test
pnpm e2e
cargo test --manifest-path src-tauri/Cargo.toml
```

`pnpm e2e` drives the real app with invented data. Quit your own copy of Daytrace first, since only one can run.

- `src-tauri/src/core/engine.rs` counts time. It never reads a clock itself, so tests control time.
- `src/lib/ipc.ts` mirrors the Rust types by hand. Change both sides together.
- Activity comes from a Rust trait with a Windows version. A Linux or macOS version would start there.
- Run `node scripts/notices.mjs` after changing dependencies.
