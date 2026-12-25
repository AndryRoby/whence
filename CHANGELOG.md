# Changelog

All notable changes to this project are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.1.0] - 2026-12-25

First public release.

### Added

- Downloads card: watches the top level of the Downloads folder and shows a green, red or grey card above the taskbar
  when a watched file type has finished downloading. Red cards, and grey cards with an invalid, untrusted or revoked
  signature, stay until closed. When the Downloads folder cannot be opened, Whence keeps trying and a grey card says so.
- Welcome window at the first start: what Whence does, what the three colors mean, a button to check a file, and the
  question whether to start with Windows. A shortcut in the Startup folder is created only after Yes.
- Command mode `whence <file>`: SHA-256, Mark of the Web, Authenticode signature and the match with the digest of the
  GitHub release file, as sentences or as one JSON object (`--json`), with exit codes 0 original, 1 does not match,
  2 cannot be compared, 3 error.
- Release detection from the download address: `releases/download`, the redirected
  `release-assets.githubusercontent.com` address and the release page in `ReferrerUrl`, with a check that the
  repository id belongs to the release page and a search of the 30 most recent releases. `--repo`, `--tag` and
  `--asset` for files without a Mark of the Web.
- Analysis window with Check revocation, Copy and Copy as JSON; settings window; optional Explorer context menu entry
  (`--add-menu`, `--remove-menu`). All windows work with the keyboard. The settings window says when watching is on but
  nothing is being watched.
- Certificate revocation check only on request (`--revocation`, Check revocation).
- Cache of GitHub answers with their ETag: an answer younger than 10 minutes is used without a request, and when GitHub
  does not answer, a stored answer can never turn the result green or red.
- English and Slovak interface, light and dark theme, per-monitor DPI.
- The C runtime is linked into `whence.exe`, so it does not need the Visual C++ Redistributable.
