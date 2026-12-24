<p align="center"><img src="assets/logo.png" width="112" alt="Daytrace logo"></p>
<h1 align="center">Daytrace</h1>
<p align="center">Automatic, private time tracking for freelancers and consultants. It fills in your timesheet while you work, and nothing leaves your PC.</p>
<p align="center">
  <a href="https://github.com/fabwaseem/daytrace/actions/workflows/ci.yml"><img src="https://github.com/fabwaseem/daytrace/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/fabwaseem/daytrace/releases/latest"><img src="https://img.shields.io/github/v/release/fabwaseem/daytrace" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-AGPL--3.0--only-blue" alt="Licence: AGPL-3.0-only"></a>
</p>

![A day in Daytrace, grouped into blocks and assigned to projects](docs/screenshots/day.png)

Daytrace notes which program is in front and for how long, groups the day into blocks, and learns which project each block belongs to. You review the day from the keyboard. Then it finds finished work that is on no timesheet yet and drafts the timesheet.

There is no account, no telemetry, no screenshot and no keystroke recording. The names and figures in these pictures are invented.

## What it does

**Review a day block by block.** Enter accepts, a number picks a project, letters search, and 0 means not work.

![Reviewing one block at a time](docs/screenshots/review.png)

**Find work you have not billed.** Timesheets lists it by client, including work missed on earlier sheets. Descriptions are drafted from what was open, and private details are left out and listed for you. Read each draft before you send it.

![Unbilled work and a drafted timesheet](docs/screenshots/bill.png)

**See the week.** What you earned, what still waits for review, and what Daytrace found beyond your own memory.

![The week view](docs/screenshots/week.png)

Also included:

- Rules learned from what you assign, which you can read and edit
- Clients, projects, tasks, rates, budgets and rounding
- Reports as CSV, Excel or a PDF for your client ([sample](docs/sample-timesheet.pdf))
- Private programs, hidden words, automatic deletion and pause
- Focus sessions, break reminders and calendar import (.ics)

## Download

| System | Status |
|---|---|
| Windows 10 and 11, 64-bit | [Download the installer](https://github.com/fabwaseem/daytrace/releases/latest) |
| Linux | Not supported yet; contributions are welcome |
| macOS | Not supported yet; contributions are welcome |

The installer is not signed, so Windows will warn you. [The guide](docs/GUIDE.md#install) explains how to check your download.

Following the active window is Daytrace's main job, and each system does it differently. macOS needs the user's permission, and many Linux desktops do not allow it under Wayland.

This is a first release. It is tested with invented activity, but has not yet been proven in long daily use.

## Privacy

Your activity is stored in an encrypted database on your PC, and its key is kept in Windows Credential Manager. Daytrace makes no network calls by itself. Links under **Settings, About** open in your browser. [More about privacy](docs/GUIDE.md#privacy)

## Build from source

You need Windows, Node 24, pnpm and Rust with the MSVC tools.

```powershell
pnpm install
pnpm tauri dev
pnpm tauri build
```

`pnpm tauri dev` records your own windows. [The guide](docs/GUIDE.md#development) shows how to use invented activity instead.

## Contributing

Bug reports, ideas and code are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md). Report security problems as [SECURITY.md](SECURITY.md) describes.

## Licence

Made by [Waseem Anjum](https://fabwaseem.com/). Copyright © 2026 Waseem Anjum.

Daytrace is free software under the [GNU Affero General Public License, version 3 only](LICENSE). Bundled packages and fonts keep their own licences, listed in [THIRD-PARTY.txt](src-tauri/THIRD-PARTY.txt).
