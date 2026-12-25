# Whence

You downloaded a program. Is it the file its project published on GitHub, or has it been changed?
Whence compares the download with the GitHub release, checks who signed it and shows the answer on a small card.

![Two downloads with the same name and the same size, one of them was changed. Whence compares both with the SHA-256 on GitHub. The first gets a green card: original release file. The second gets a red card: it does not match the release, do not run it](docs/demo.gif)

[Download](https://github.com/AndryRoby/whence/releases/latest) · Windows 11 (Windows 10 untested) · x64 · MIT

- **Green** proves origin, not harmlessness. A malicious project can publish a malicious release. Whence never says a
  file is safe.
- **Red** needs a GitHub release to compare with, taken from the download address or from `--repo` and `--tag`. A file
  from any other site is **grey**, even when it carries the same name as a release file.
- Checked with the addresses Firefox records. **Real downloads with Chrome and Edge were not tested.** Chrome seems to
  leave out the release page: an original is then still green, but a changed file is **grey, not red**, until you name the
  release with `--repo` and `--tag`. See [Limitations](#limitations).
- Network: only `api.github.com`, and the certificate authority when you ask for a revocation check. The file, its hash
  and its path never leave your computer.

> **Like it?** Whence is free and open source. If it saves you some time, you can [buy us a coffee on Ko-fi](https://ko-fi.com/arling).

## Why Whence?

| You want ... | Whence ... |
| --- | --- |
| To know a download is the real release file | compares its SHA-256 with the digest GitHub publishes for the release file |
| To know who signed it | checks the Authenticode signature with `WinVerifyTrust` and shows the publisher |
| An answer without extra steps | watches your Downloads folder and shows a card when a program, installer or archive has finished downloading |
| An answer a script or an AI agent can use | `whence file.exe --json` prints one JSON object; exit code 0 original, 1 mismatch, 2 cannot compare, 3 error |
| Little traffic and no uploads | sends only the owner, the repository and the tag to `api.github.com` |
| A small native program | one exe written in Rust against the Win32 API, with no runtime, no browser engine and no third-party crates |

## The three answers

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/cards-dark.png">
  <img alt="Three Whence cards with invented data. Green: original release file. Red: does not match the release, do not run it. Grey: cannot be compared" src="docs/cards-light.png">
</picture>

**Details** on a card opens the whole analysis: which release it was compared with, the signature and where the file came
from.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/analysis-dark.png">
  <img alt="The Whence analysis window for a changed file with invented data: the digest from GitHub does not match and the signature is invalid because the file changed after it was signed" src="docs/analysis-light.png" width="620">
</picture>

The pictures are drawn by Whence itself (`--snapshot`). The project, the publisher and the hashes in them are invented,
and so are the two files in the animation.

## Install

Download the zip from [Releases](https://github.com/AndryRoby/whence/releases/latest), unpack it into a folder that stays
(not Downloads or Temp) and run `whence.exe`.

The exe is not code signed, so Windows SmartScreen may stop it once. Click "More info", then "Run anyway". To check the
download, compare `Get-FileHash` of the zip with the line in `SHA256SUMS` from the same release page. The C runtime is
linked in, so nothing else needs to be installed.

The first start opens a window that says what Whence does, lets you check a file you already have, and asks whether to
start with Windows:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/welcome-dark.png">
  <img alt="The Whence welcome window: Whence is watching your Downloads, what green, red and grey mean, a button to check a file, and the question whether to start with Windows with the buttons Not now and Yes" src="docs/welcome-light.png" width="620">
</picture>

- From then on Whence watches your Downloads folder in the background, until you sign out or turn it off. It has no tray
  icon.
- Only **Yes** adds one shortcut, `Whence.lnk`, to your Startup folder (`shell:startup`). With **Not now**, or when you
  just close the window, nothing is added. Whence writes nothing to the registry unless you add the
  [context menu](#context-menu).
- Start `whence.exe` again to open the settings. That also starts the watching again if it is turned on but not running.
- For a Start menu entry that does the same, run this once in PowerShell, in the folder with the exe:
  `.\whence.exe --shortcut "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Whence.lnk"`

To build it yourself: install Rust with rustup and run `cargo build --release` (the toolchain pinned in
`rust-toolchain.toml` is 1.93.0); the exe lands in `target\release`.

## Uninstall

1. Start `whence.exe` and turn off **Start with Windows** (or delete `Whence.lnk` in `shell:startup`). If you added the
   context menu, click **Remove** there (or run `whence.exe --remove-menu`).
2. Close the background card with `whence.exe --quit`.
3. Delete the folders `%APPDATA%\Whence` (settings) and `%LOCALAPPDATA%\Whence` (cache of GitHub answers and the list of
   publishers seen), the Start menu shortcut if you made one, and the folder with `whence.exe`.

## Use

```
whence <file> [--json] [--repo owner/repo] [--tag tag] [--asset name] [--revocation]
                                        check one file and print the result
whence                                  welcome window the first time, then settings; starts the background card
whence --analyze <file> [--revocation]  analysis window for one file
whence --settings                       settings window; starts the background card when watching is on
whence --background                     only the Downloads card, no window
whence --quit                           close the background card
whence --add-menu | --remove-menu       add or remove the Explorer context menu entry
whence --shortcut <file.lnk>            create a shortcut that starts whence without arguments
whence --icon <file.ico>                write the app icon to a file
whence --snapshot <scene> <file.png>    draw a card or a window with invented data to a PNG
whence --version | --help               version, and the list of all options
```

`--lang en` or `--lang sk` works with every line above. Without it the interface follows the Windows display language:
Slovak and Czech give Slovak, everything else English. Only the sentences change; JSON keys and values are the same.

### Exit codes

| Exit code | Meaning |
|---|---|
| 0 | Original release: the file matches the digest of the release file. |
| 1 | Does not match the release: a release file with the same name has a different digest. Do not run it. |
| 2 | Cannot be compared: no address and no `--repo`, an older release without a digest, no such file in the release, 404, rate limit, network outage, server error or an unreadable answer. When GitHub does not answer, a stored answer never turns the result red or green; the reason says what the stored answer would have shown. |
| 3 | Error: a missing or unreadable file, a folder, a device or a pipe (`CON`, `NUL`, `\\.\pipe\…`), an unknown option, an empty option value, `--asset` with a slash or a control character, or the file changed while it was being checked. |

### JSON

`--json` prints one object. Example (shortened, invented data):

```json
{
  "path": "C:\\Users\\you\\Downloads\\SampleNotes-Setup-x64.exe",
  "size": 7296664,
  "sha256": "567865a7772d17f9522809dbf3239319be04c153928c23d690823755a0cb4ada",
  "motw": { "zone": 3, "host_url": "https://release-assets.githubusercontent.com/github-production-release-asset/123456789/…", "referrer_url": "https://github.com/example-org/sample-notes/releases/tag/v2.4.1" },
  "signature": { "status": "valid", "publisher": "Example Publisher", "revocation": "not_checked", "new_publisher": false },
  "github": { "repo": "example-org/sample-notes", "tag": "v2.4.1", "asset": "SampleNotes-Setup-x64.exe", "digest": "sha256:567865a7…", "match": true, "reason": null, "source": "referrer_url", "from_cache": false },
  "verdict": { "code": 0, "status": "original", "message": "The file matches release example-org/sample-notes v2.4.1 byte for byte. That does not mean the program is safe.", "warning": null }
}
```

| Key | Values |
|---|---|
| `verdict.status` | `original`, `mismatch`, `cannot_compare`, `error` |
| `github.match` | `true`, `false`, `null` (not compared) |
| `github.source` | where the release came from: `referrer_url`, `host_url`, `repo_id`, `options`, `none` |
| `signature.status` | `valid`, `unsigned`, `invalid`, `untrusted`, `error` |
| `signature.revocation` | `not_checked`, `checked`, `revoked`, `unavailable` |
| `signature.new_publisher` | `true` when this computer sees a valid signature of this publisher for the first time, `false`, or `null` |
| `signature.windows_code` | the error code of `WinVerifyTrust`, for example `"0x800B0100"` for a file without a signature; left out for a valid signature |
| `signature.message` | one sentence about the signature |
| `github.name_on_disk` | the name of your file, only when the matching release file has another name |
| `github.repo_id` | the repository number, only when the storage address contains it |
| `github.cache` | a sentence about the stored answer, only when GitHub did not answer and one was stored |
| `github.note` | a sentence, only when the release differs from the page that linked to the file (another repository or another release) |

- `verdict.warning` is set only with exit code 2 and a signature that is invalid, not trusted or revoked. It says not to
  run the file, and the same sentence ends `verdict.message`. The exit code stays 2, because the file could not be
  compared with the release.
- With exit code 3 the object has only `path`, `error` and `verdict` (`code`, `status`, `message`).
- `signature.publisher` is filled in only for a valid signature. Otherwise it is `null` and the name from the certificate
  is in `signature.publisher_unverified`.
- Without `--revocation`, `signature.revocation` is always `not_checked`, even when Windows reports a revoked certificate
  from its local cache (then `signature.status` is `untrusted` and the message says so).
- `motw.host_url` and `motw.referrer_url` are printed without user name, password, query and fragment, only for `http`
  and `https`, and at most 2 KB long. The storage address still contains its path (repository id and a file UUID).
- Control characters and bidirectional formatting characters (U+202A to U+202E, U+2066 to U+2069 and similar) in file
  names or answers are escaped, so a name like `invoice<U+202E>exe.pdf` cannot pose as another name and a crafted file
  name cannot add a fake line to the output.

### Running from a terminal

`whence.exe` is a GUI program, so that the card runs without a console window. With a file it attaches to the console it
was started from when its output is not redirected.

- Git Bash and other shells that wait for the program: output and exit code work, also through a pipe
  (`whence.exe f.exe --json | head -1`).
- `cmd.exe` and PowerShell do not wait for GUI programs. In `cmd` use `start /wait whence.exe …`, in PowerShell pipe the
  output (`.\whence.exe f.exe --json | Out-String`) and then read `$LASTEXITCODE`.
- In a console the first line is green for an original, red for a mismatch and grey when it cannot be compared. Through a
  pipe or into a file there are no color codes. `NO_COLOR` turns colors off.
- With the environment variable `WHENCE_DEBUG` set, a file check also prints the requests to `api.github.com` to stderr:
  path, HTTP code, remaining rate limit and use of the cache.
- When stdout is redirected to a file in `cmd`, error sentences on stderr are lost; use `--json`, whose errors go to
  stdout.

## How it checks

1. **Mark of the Web.** Reads the `Zone.Identifier` stream of the file (zone, `HostUrl`, `ReferrerUrl`), where browsers
   record the download address.
2. **Release.** Works out the GitHub repository, the tag and the file name from that address:
   - `github.com/<owner>/<repo>/releases/download/<tag>/<file>`;
   - the redirected storage address `release-assets.githubusercontent.com/github-production-release-asset/<repo id>/…`
     (what Firefox records), with the file name from `response-content-disposition`;
   - the release page in `ReferrerUrl`. When the storage address carries a repository id, Whence checks that it belongs
     to the repository of that page, because a fork can link to files of another repository. If it does not, the
     repository of the id is used.
   - A tag known only from the page is not proof either: the page of release A can link to a file of release B with the
     same name. When the file does not match release A, Whence searches the 30 most recent releases. A match there is
     green with a note; no match is red only if release A is among them, otherwise grey.
   - `--repo`, `--tag` and `--asset` always win. If `--repo` names another repository than the address, the tag and the
     file name from the address are dropped.
3. **SHA-256** of the file with Windows CNG. The file is opened so that a browser still writing it is not blocked.
4. **Authenticode signature** with `WinVerifyTrust`, and the publisher name. Only embedded signatures are checked.
5. **Match.** Compares the SHA-256 with `assets[].digest` from the GitHub API. Without a tag (no release page, or
   `releases/latest/download`, whose target changes) it searches the 30 most recent releases and never says red.

Files saved by `curl`, `wget` or Git have **no Mark of the Web**. Name the release yourself:
`whence file.exe --repo owner/repo --tag v1.2.3`.

### The Downloads card

- Watches the top level of the Downloads folder (also when you moved it) for `.exe`, `.msi`, `.msix`, `.zip`, `.7z`,
  `.bat`, `.cmd`, `.ps1`, `.docm`, `.xlsm` and `.pptm`. A file is checked when its size and write time have not changed
  for 2 seconds and no `<name>.part` lies next to it.
- Green and grey cards close after 20 seconds; the timer waits while the mouse is over the card. A red card stays until
  you close it, and so does a grey card whose signature is invalid, not trusted or revoked. Up to three cards are
  stacked, more wait.
- Downloads is only read: nothing is moved, renamed or deleted. Only one card process runs at a time.
- When the Downloads folder cannot be opened, for example because its drive is not connected, Whence tries again every
  5 seconds. After 20 seconds a grey card says that nothing is being watched, and it closes by itself when the folder is
  back. If you move Downloads to another place, Whence follows within about 30 seconds.
- A finished download that cannot be read, for example because another program has locked it, is tried once more and then
  gets a grey card with the reason.

### Settings

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/settings-dark.png">
  <img alt="The Whence settings window: watch Downloads, watched types, revocation check, start with Windows and the context menu" src="docs/settings-light.png" width="600">
</picture>

Every click is saved at once and the background card picks it up. A click changes only its own value in the file, so an
edit you made by hand in the meantime stays. Tab, Space and Enter work in all windows, Esc closes them.

If watching is on but nothing is being watched, because the background card was closed or the Downloads folder cannot be
opened, the window says so next to the switch. When a change cannot be saved, the reason appears at the top of the window
and the switch and the Startup shortcut stay as they were.

The file is `%APPDATA%\Whence\settings.json` with `watch_downloads`, `types`, `revocation` and `start_with_windows`. The
background card reads it when it starts and then adds or removes its own Startup shortcut to match `start_with_windows`.
A damaged file counts as the defaults, the settings window says so, and the next change replaces the file. A Startup
shortcut you turned on stays: a damaged file, or one without `start_with_windows`, never removes it.

### Certificate revocation

By default Whence does **not** ask whether a certificate was revoked and contacts nobody about the signature. With
`--revocation`, or **Check revocation** in the analysis window, Windows checks the whole chain and **contacts the
certificate authority's servers** (CRL or OCSP). The `revocation` setting is for the Downloads card only; the command line
uses only `--revocation`, so a script does not depend on hidden state.

### Context menu

**Add** in the settings or `whence --add-menu` writes `HKCU\Software\Classes\*\shell\Whence` for the current user: the
entry "Check origin with Whence" that runs `whence.exe --analyze "%1"`. In Windows 11 it is under *Show more options*. The
entry points to the exe you added it from, so keep that folder in place.

## Privacy

- Only `api.github.com` is contacted, over HTTPS and without a token, with `User-Agent: Whence/<version>`. The request
  contains the owner, the repository and the tag (or a repository id). The file is never run, opened in another program,
  unpacked or uploaded.
- Answers are kept in `%LOCALAPPDATA%\Whence\cache\`. An answer younger than 10 minutes is used without a request, because
  GitHub allows only 60 anonymous requests per hour.
- Publishers seen with a valid signature are kept in `%LOCALAPPDATA%\Whence\publishers.json`, so that Whence can say that
  it sees one for the first time.
- HTTP uses WinHTTP with the system proxy settings. If automatic proxy detection is on in Windows, the WinHTTP service may
  look for a proxy (WPAD) on the local network; Windows does that, not Whence.
- No telemetry and no update check.

## Threats Whence does not cover

- **A compromised project** publishes compromised releases with correct digests. The card is then green.
- **Programs already running as you** can write to the cache folder and plant a green answer for 10 minutes. Whence is not
  a defence against malware that is already on the computer.
- **Catalog signatures** (Windows system files) are not checked; such files are reported as not signed.
- **Only GitHub releases** are compared. A file from any other site gets "cannot be compared", with its signature and
  origin.

## Performance

Measured on the 0.1.0 build on one busy Windows 11 PC on 25 December 2026. These are numbers for one PC, not a promise.

| | |
| --- | --- |
| Background card at rest, before the first card | 0.38 MB private working set |
| A card on screen | 1.71 MB private working set |
| Background card at rest, CPU | no measurable CPU time over 10 s |
| Whole check of a 1 GiB file (SHA-256 and signature), three runs | 3.8 to 4.2 s, while other programs kept the PC busy |

## Limitations

- Windows x64 only. Tested on Windows 11 only; on Windows 10 the fonts and the solid background are untested.
- **Real downloads from GitHub with Chrome and Edge are untested.** Whence was checked with the addresses Firefox writes
  into the Mark of the Web. Chrome 159 was tried only against a local test server that imitated GitHub's redirect: it wrote
  the storage address with the repository id, but only `https://github.com/` as the referrer, without the release page.
  From that Whence can find the repository, not the tag. A file that matches one of the 30 most recent releases is green;
  anything else is grey and never red, until you pass `--repo` and `--tag`. Edge was not tried at all.
- The card was tested with files renamed inside a watched folder with a made-up Mark of the Web. A real browser download into
  Downloads, with its temporary file, the rename and the 2 second wait, is covered by unit tests only.
- The card always opens on the main monitor. 125%, 150% and 200% scaling were checked with rendered pictures and position
  tests only.
- Whence draws its windows itself, so a screen reader cannot read them. The command line gives the same answer as text.
- A really revoked certificate was not available; that state is covered by unit tests only.
- GitHub allows 60 anonymous API requests per hour. Above that the result is grey.
- The exe is not code signed.

## How it is made

Whence was written by AI agents (Claude) at ARLing s. r. o.; a person decides what gets built and answers for what ships.
Every release is reviewed before it ships by a separate Claude agent that did not write the code. It scores usefulness,
quality, correctness, UX and honesty from 1 to 10, and the release ships only when every part scores at least 8. What was
not tested is listed above under Limitations.

## Build and test

Rust standard library only, Win32 through FFI (`user32`, `gdi32`, `dwmapi`, `shcore`, `shell32`, `comdlg32`, `ole32`,
`advapi32`, `kernel32`, `bcrypt`, `wintrust`, `crypt32`, `winhttp`). Names and comments in the source code are in Slovak.

```
cargo build --release
cargo test --release
```

The tests write only under `%TEMP%\whence-test`, including a private registry file for the context menu test, and need no
network: the release comparisons use prepared answers. They show no window. The variables `WHENCE_STARTUP_DIR`,
`WHENCE_DOWNLOADS_DIR`, `WHENCE_MUTEX` and `WHENCE_NO_WINDOW` keep them away from your real folders and a running card;
`WHENCE_NO_MICA` draws the windows with a solid background.

`whence --snapshot <scene> <file.png> [--theme light|dark] [--scale 1|1.25|1.5|2]` draws the pictures. Scenes:
`card-green`, `card-red`, `card-grey`, `card-grey-signature`, `card-no-folder`, `analysis-green`, `analysis-red`,
`analysis-grey`, `analysis-grey-signature`, `analysis-progress`, `settings`, `settings-revocation`, `welcome`.

## More small native tools

- [TrayHawk](https://github.com/AndryRoby/trayhawk): all your Claude Code sessions and accounts in a tray window
- [yieldwren](https://github.com/AndryRoby/yieldwren): your work first, AI agents and renders at full speed when you step
  away
- [dimlark](https://github.com/AndryRoby/dimlark): brightness for all your external monitors from the tray

## License

MIT, see [LICENSE](LICENSE). See also [CHANGELOG.md](CHANGELOG.md) and [SECURITY.md](SECURITY.md).

Not affiliated with GitHub.

Made by [ARLing s. r. o.](https://arling.sk/)
