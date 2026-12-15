<div align="center">

<img src="design/logo/d-app.svg" alt="Reko logo" width="96">

# Reko

**A free, open-source teleprompter that follows your voice.**

It floats over your other windows, sits right under your webcam, and runs entirely on your computer.<br>
For Linux, macOS and Windows.

[![CI](https://github.com/shashwat558/reko/actions/workflows/ci.yml/badge.svg)](https://github.com/shashwat558/reko/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows-555)

<img src="docs/screenshots/main.png" alt="Reko's main window: a script library on the left, the script editor in the middle, and prompter settings on the right" width="860">

</div>

## Why Reko

The things that make a teleprompter pleasant to use, like scrolling that follows your voice, a phone remote, and staying hidden in screen shares, are usually locked behind a subscription. Reko does all of that for free, without an account, and without sending your voice or your scripts anywhere.

- **It listens, it doesn't upload.** Speech recognition runs on your own CPU. After a one-time model download, voice follow works with no internet at all.
- **It stays out of the way.** The prompter is a small, see-through strip that stays on top of every window and parks right under your camera, so your eyes stay near the lens.
- **It's yours.** MIT licensed, no telemetry, scripts stored in a single file on your disk.

<p align="center">
  <img src="docs/screenshots/prompter.png" alt="The prompter mid-scroll: large text, an amber reading-line marker on the left, and lines already read dimmed" width="640">
</p>

## Contents

- [Features](#features)
- [Install](#install)
- [Getting started](#getting-started)
- [Scroll modes](#scroll-modes)
- [Writing scripts](#writing-scripts)
- [Controls](#controls)
- [Scripts from the terminal](#scripts-from-the-terminal)
- [Phone remote](#phone-remote)
- [Recording yourself](#recording-yourself)
- [Rehearsal stats](#rehearsal-stats)
- [Rewrite with Claude](#rewrite-with-claude)
- [Voice languages](#voice-languages)
- [Platform support](#platform-support)
- [Privacy](#privacy)
- [Troubleshooting](#troubleshooting)
- [Building from source](#building-from-source)
- [Roadmap](#roadmap)
- [Contributing](#contributing)

## Features

**Reading**
- Smooth scrolling with eased starts and stops, a countdown, and fine speed control
- A reading line, with text you've already read dimmed so your place is obvious
- Click any word to read from there; scroll by hand at any time
- Mirror horizontally or vertically for beam-splitter glass rigs
- Full screen on any display, with the prompter's position remembered for each display
- Lock mode, so clicks pass through the prompter to the app behind it

**Following you**
- **Voice follow:** scrolls word by word as you speak and waits when you pause. It copes with ad-libs, misheard words, skipped sentences and going back. English is tested; other languages are experimental
- **Sound mode:** scrolls only while you're talking, in any language, with no speech model needed
- **Voice commands:** "go back", "go next", "go to the top", "go to the end"

**On camera**
- Snap under the camera with one click, or dock flush to the top edge of the screen. On MacBooks the docked prompter wraps around the notch
- Hidden from screen sharing and recordings on Windows, and from most capture apps on macOS (see [Platform support](#platform-support))
- Shows on every desktop or workspace, and on macOS it also floats over full-screen apps

**Control**
- Global shortcuts that work while another app is focused
- Bluetooth presentation clickers (Page Up / Page Down)
- [Phone remote](#phone-remote): scan a QR code and your phone becomes a remote, with nothing to install
- Game controllers: Xbox, PlayStation, Switch Pro, 8BitDo and others

**Recording**
- [Record yourself on camera](#recording-yourself) while the prompter runs under the lens: the countdown and a recording light show on the prompter, and it scrolls with the recording
- Saved straight to your Videos folder, linked to the rehearsal take

**Writing and practice**
- Script library with search and autosave
- Import Word (`.docx`), OpenDocument (`.odt`), PDF, Markdown and text files, with a button or by dropping them on the window
- Simple [markup](#writing-scripts) for sections, emphasis, notes and pauses
- [Rehearsal stats](#rehearsal-stats): time, pace, coverage and skipped passages for every take
- Optional [rewriting with Claude](#rewrite-with-claude) using your own API key
- The [script library from the terminal](#scripts-from-the-terminal), for shell scripts and coding agents such as Claude Code

## Install

Download for your system (or see [all releases](https://github.com/shashwat558/reko/releases)):

| System | Download (always the latest version) | Updates itself |
|---|---|---|
| macOS 11+, Apple Silicon | [Reko_macOS_AppleSilicon.dmg](https://github.com/shashwat558/reko/releases/latest/download/Reko_macOS_AppleSilicon.dmg) | Yes |
| macOS 11+, Intel | [Reko_macOS_Intel.dmg](https://github.com/shashwat558/reko/releases/latest/download/Reko_macOS_Intel.dmg) | Yes |
| Windows 10/11 | [Reko_Windows_Setup.exe](https://github.com/shashwat558/reko/releases/latest/download/Reko_Windows_Setup.exe) or [.msi](https://github.com/shashwat558/reko/releases/latest/download/Reko_Windows.msi) | Yes |
| Ubuntu, Debian, Mint, Pop!_OS | [Reko_Linux_amd64.deb](https://github.com/shashwat558/reko/releases/latest/download/Reko_Linux_amd64.deb) | No: install the new `.deb` |
| Fedora, openSUSE | [Reko_Linux_x86_64.rpm](https://github.com/shashwat558/reko/releases/latest/download/Reko_Linux_x86_64.rpm) | No: install the new `.rpm` |
| Any Linux | [Reko_Linux_x86_64.AppImage](https://github.com/shashwat558/reko/releases/latest/download/Reko_Linux_x86_64.AppImage) (make it executable, then run it) | Yes, but [can't record yet](#platform-support) |

Reko checks GitHub for a new version a little after it starts and twice a day (turn this off under Tray → Check for updates). Updates are signed, and Reko checks the signature before installing anything.

**The installers aren't code-signed yet**, because that needs paid Apple and Microsoft certificates:
- **macOS** says Reko “can't be opened” or “is damaged”. Right-click Reko in Applications and choose **Open**, or run `xattr -cr /Applications/Reko.app` once.
- **Windows** SmartScreen says “Windows protected your PC”. Click **More info → Run anyway**.

## Getting started

1. **Write or import a script.** Paste text into the editor, click **Import**, or drop a document onto the window.
2. **Pick a scroll mode** in the panel on the right: Constant, Voice, or Sound.
3. **Press Ctrl+Enter** (or **Start prompter**). The prompter opens under your camera.
4. **Press Space** to start. Drag the prompter wherever you like, and resize it from any edge.
5. **Use the shortcuts** to control it while you're in another app, such as your recorder or video call.

The first time you choose Voice mode, Reko downloads the speech model for your language (about 120 MB for English). After that it works offline.

## Scroll modes

| Mode | What it does | Best for |
|---|---|---|
| **Constant** | Scrolls at a speed you set, with a countdown | Practised reads, fixed-length recordings |
| **Voice** | Listens and keeps the line you're reading on the reading line | Natural delivery, ad-libbing, live talks |
| **Sound** | Scrolls while it hears you talking and stops when you stop | Any language, or slower computers |

Switch modes in the app, from the prompter's toolbar, or with **Ctrl+Alt+M**.

## Writing scripts

Reko understands a few bits of Markdown-style markup:

| Write | You get |
|---|---|
| `# Opening` | A section marker, shown small, so you always know where you are |
| `**really**` | Emphasised words |
| `[smile]` | A note to yourself, shown dimmed. Voice follow doesn't wait for you to say it |
| `[pause]` on its own line | Scrolling stops there until you continue (constant and sound modes) |
| `[picture: /path/to/slide.png]` on its own line | That image stays up in a panel under the text while the part it stands in is read. Under a `#` heading it belongs to that section. For reading a talk with the slide in view |
| `---` | A divider |

Imported Word documents keep their headings and bold. PDFs come in as clean paragraphs, with broken lines joined and page numbers removed.

## Controls

### Shortcuts that work anywhere

| Keys | Action |
|---|---|
| Ctrl+Alt+Space | Play / pause |
| Ctrl+Alt+= / Ctrl+Alt+− | Faster / slower |
| Ctrl+Alt+PgUp / PgDn | Jump back / forward |
| Ctrl+Alt+Home | Back to start |
| Ctrl+Alt+H | Show / hide the prompter |
| Ctrl+Alt+L | Lock / unlock the prompter |
| Ctrl+Alt+M | Switch scroll mode |
| Ctrl+Alt+R | Start / stop recording (opens the recorder the first time) |

Change them under the keyboard icon in the title bar. On GNOME on Wayland, apps can't listen for keys in the background, so Reko can add them as GNOME custom shortcuts for you. Turn that on in the same dialog.

### In the prompter window

| Keys | Action |
|---|---|
| Space, Enter, B, . | Play / pause (some presentation clickers send B or .) |
| ↑ / ↓ | Faster / slower |
| ← / →, Page Up / Page Down | Jump back / forward |
| Home / End | Start / end |
| + / − | Bigger / smaller text |
| M | Mirror |
| F | Full screen |
| L | Lock (unlock with Ctrl+Alt+L, since clicks pass through) |
| Esc | Leave full screen, or pause |

### In the editor

Ctrl+Enter starts the prompter, Ctrl+R opens the recorder, Ctrl+N makes a new script, Ctrl+S saves (it also saves as you type), and Ctrl+K opens Rewrite.

### Game controller

| Button | Action |
|---|---|
| A / Cross, Start | Play / pause |
| D-pad up / down | Faster / slower |
| D-pad left / right, LB / RB | Jump back / forward |
| B / Circle | Back to start |
| Y / Triangle | Show / hide the prompter |
| Select / Back | Switch scroll mode |

### From scripts

Every shortcut is also a command: `reko --action toggle` (or `faster`, `slower`, `back`, `forward`, `restart`, `visibility`, `lock`, `mode`, `dock`, `record`, `recorder`). Use them from a Stream Deck, a window manager binding, or any script.

## Scripts from the terminal

Everything in the script library can be read and changed with `reko script`, so a shell script or a coding agent (Claude Code, for example) can write and edit your scripts for you. The commands use the same library as the app. Reko doesn't have to be running; if it is, the window shows a change within a second.

| Command | What it does |
|---|---|
| `reko script list` | Every script: id, word count, last change, title |
| `reko script show <script>` | Print a script's text |
| `reko script new <title> [<file>\|-]` | Add a script, with text from a file, or `-` to read standard input |
| `reko script set <script> [<file>\|-] [--title <title>]` | Replace a script's text, rename it, or both |
| `reko script rm <script>` | Delete a script and its rehearsals |
| `reko script open <script>` | Show a script in the prompter, starting Reko if it isn't running |
| `reko script takes <script>` | [Rehearsal stats](#rehearsal-stats) for a script, as JSON |

`<script>` is an id from `list` (or the first few characters of one), or a title (or a part of a title that only one script has). Add `--json` to `list`, `show`, `new` or `set` for output a program can read. A file can be text or Markdown, or a `.docx`, `.odt` or `.pdf`, which is imported as in the app.

```sh
reko script new "Launch talk" notes.md          # add a script from a file
reko script show "launch talk" > talk.md        # get it out, edit talk.md ...
reko script set "launch talk" talk.md           # ... and put it back
echo "Thanks for coming." | reko script new "Closing" -
reko script open closing                        # put it on the prompter
```

The terminal has no undo, so before `set` replaces a script's text or `rm` deletes a script, the old text is copied to a `backups` folder next to the library (see [Privacy](#privacy) for where that is; the newest 200 are kept), and the command prints the file's name. `set` won't replace a script with empty text unless you add `--empty`. If you're typing in a script in the app at the moment it is changed from the terminal, the app keeps what you typed.

For Claude Code there is a skill in [`.claude/skills/reko`](.claude/skills/reko/SKILL.md) that explains these commands and the script markup. Copy that folder to `~/.claude/skills/` to have it in every session.

## Phone remote

<img align="right" src="docs/screenshots/phone.png" alt="The phone remote: the script in step with the prompter, with big play, jump, speed and text-size controls" width="260">

Click the phone icon in the title bar and scan the QR code. Your phone's browser opens a remote, with nothing to install.

- Play and pause, jump, change speed and text size, switch mode, mirror
- The script scrolls on your phone in step with the prompter. Tap a line to jump there

The remote only works on your local network, and the link carries a private code, so other people on the same Wi-Fi can't take control. The phone and computer need to be on the same network.

<br clear="right">

## Recording yourself

Click the red button next to **Start prompter** (or press Ctrl+R). The prompter opens on your script and the recorder opens beside it.

- Pick a camera and microphone, 720p or 1080p, and check your level on the meter
- Press **R** or the record button. The countdown shows on the prompter, where you're looking, then the prompter starts scrolling with the recording and stops when you stop
- A red light and timer on the prompter tell you you're recording; the phone remote has a Rec button too
- Recordings are saved to `Videos/Reko`, named after the script, and linked to that take in Rehearsals

The preview is mirrored like a mirror (you can turn that off); the recording itself never is. Recordings are MP4 (H.264), or WebM where the system can't make MP4.

## Rehearsal stats

Every time you run through a script, Reko records the take. Click the chart icon above the editor to see:

- **Time**, and whether you read to the end
- **Pace**: your real speaking pace in voice mode (charted over the take), compared with your target
- **Coverage**: how much of the script you actually read
- **Skipped passages**, quoted, so you can see exactly what you missed
- How often you went back

<p align="center">
  <img src="docs/screenshots/stats.png" alt="The Rehearsals dialog: a list of takes, with time, pace and coverage for the selected one" width="760">
</p>

## Rewrite with Claude

Optional. Bring your own [Anthropic API key](https://console.anthropic.com/) and Reko can help edit a script. Select a passage first to change only that part, or leave nothing selected to work on the whole script.

| Task | What it does |
|---|---|
| Make it sound spoken | Shorter sentences, everyday words, a natural rhythm |
| Tighten | Cuts filler and repetition, about a third shorter |
| Fit to a time | Shortens or expands to fill a time slot at your pace |
| Simplify | Plain words, one idea per sentence |
| Fix typos and grammar | Corrections only, no rewording |
| Add sections, stress and pauses | Adds `#` headings, `**bold**` and `[pause]` |
| Write from notes | Turns bullet points into a script, without inventing facts |
| Your own instruction | Anything else you ask for |

The result streams into a preview. Nothing changes until you click **Replace**, and **Undo** puts the original back.

- **Your key** is stored in your system keychain (macOS Keychain, Windows Credential Manager, or a Secret Service keyring such as GNOME Keyring or KWallet), with a private file as a fallback where no keychain is running. The key never reaches the app's interface.
- **Your text** goes to Anthropic only when you click Rewrite, and nowhere else.
- **Models:** Claude Opus 5.5 by default for the best writing; Claude Sonnet 5.5 and Claude Haiku 5.5 are faster and cheaper. A typical script costs a few cents.

<p align="center">
  <img src="docs/screenshots/ai.png" alt="The Rewrite dialog listing the eight rewrite tasks" width="760">
</p>

## Voice languages

Pick a language under Scroll mode → Voice. Each model downloads once and then works offline. Models run through [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx).

> **Only English has been tested with voice follow so far.** The other languages are experimental: the speech models run, but following a script in them hasn't been verified with real speech. Known gaps: Thai scripts (no spaces between words) probably won't follow; Chinese and Japanese follow a phrase at a time rather than word by word; Arabic is shown left-to-right; voice commands and spoken numbers are English only. If you try another language, please [report how it goes](https://github.com/shashwat558/reko/issues). For any language, Sound mode is a reliable alternative.

| Language | Status | Model | Size | License |
|---|---|---|---|---|
| English (default) | Tested | Zipformer 20M | 121 MB | Apache-2.0 |
| English, most accurate (needs a fast CPU) | Tested | NVIDIA NeMo FastConformer 80 ms | 98 MB | CC-BY-4.0 |
| Spanish, French, German | Experimental | Kroko ASR by Banafo | 54–118 MB | CC-BY-SA |
| Russian, Bengali | Experimental | Vosk by Alpha Cephei | 22–83 MB | Apache-2.0 |
| Chinese, Korean | Experimental | Zipformer | 70–398 MB | Apache-2.0 |
| Arabic, Indonesian, Japanese, Russian, Thai, Vietnamese, Chinese + English | Experimental | Zipformer | 247 MB | Apache-2.0 |

Sound mode works in every language. It uses the Silero voice detector (MIT, 2 MB), plus a noise-floor tracker that copes with noisy microphones.

## Platform support

| | Linux | macOS | Windows |
|---|:-:|:-:|:-:|
| Floating prompter, always on top | ✓ | ✓ | ✓ |
| Voice follow, sound mode | ✓ | ✓ | ✓ |
| Global shortcuts | ✓ ¹ | ✓ | ✓ |
| Hidden from screen sharing | ✗ ² | Partly ³ | ✓ |
| Floats over full-screen apps | — | ✓ | — |
| Dock around the camera notch | — | ✓ | — |
| Phone remote, controllers, clickers | ✓ | ✓ | ✓ |
| Recording yourself | ✓ ⁴ | ✓ | ✓ |

1. On GNOME on Wayland, through GNOME custom shortcuts (one click to set up).
2. Linux has no way to hide one window from capture. Share a single window or another screen, or hide the prompter with Ctrl+Alt+H.
3. Hidden from most apps, but on macOS 15 and later some apps that use ScreenCaptureKit can still see it. Share a single window to be safe.
4. Use the `.deb` or `.rpm` to record: they install GStreamer's good and bad plugin sets. Recording doesn't work in the AppImage yet: its bundled GStreamer clashes with the system's, and takes come out empty. Reko keeps recording for two seconds after you press Stop, because Linux's web engine damages the very end of the file's audio.

Reko is developed and tested day to day on Ubuntu. The macOS and Windows builds compile and pass the tests in CI on every change. Reports from real Macs and Windows PCs are very welcome.

## Privacy

- No account, no telemetry, no analytics.
- Speech recognition runs locally. Audio never leaves your computer.
- Recordings are saved only to your Videos folder.
- Scripts, settings and rehearsal stats live in one SQLite file:
  - Linux: `~/.local/share/reko/`
  - macOS: `~/Library/Application Support/reko/`
  - Windows: `%APPDATA%\reko\`
- Network access happens only when you download a speech model (from GitHub), check for updates (GitHub, can be turned off), use the phone remote (your local network only), or run a rewrite (Anthropic, with your key).

## Troubleshooting

<details>
<summary><b>Voice mode doesn't follow me</b></summary>

Check the microphone choice under Scroll mode → Voice, and watch the level meter in the prompter's toolbar while you talk. Make sure the language matches the script. On a slower computer, use the default English model rather than the "most accurate" one, or use Sound mode.
</details>

<details>
<summary><b>The recorder says the camera didn't respond, or is busy</b></summary>

Close other apps that use the camera (video calls, OBS) and click <b>Try again</b>. On Linux, camera capture needs GStreamer's plugins: <code>sudo apt install gstreamer1.0-plugins-good gstreamer1.0-plugins-bad</code> (Fedora: <code>gstreamer1-plugins-good gstreamer1-plugins-bad-free</code>). On macOS, allow Reko under System Settings → Privacy &amp; Security → Camera and Microphone.
</details>

<details>
<summary><b>Global shortcuts don't work on Linux</b></summary>

On GNOME on Wayland, open the Shortcuts dialog (keyboard icon) and click <b>Add to GNOME</b>. Other desktops work directly. If a shortcut is already used by your desktop, pick a different one in the same dialog.
</details>

<details>
<summary><b>My phone can't connect to the remote</b></summary>

The phone and the computer must be on the same network, and guest Wi-Fi networks often block devices from reaching each other. A firewall may also block port 7789 (Reko picks another port if that one is busy). Allow it, or try another network.
</details>

<details>
<summary><b>The prompter shows up in my screen share</b></summary>

On Linux, no app can prevent that, so share a single window instead of the whole screen. On macOS 15 and later, some apps ignore the setting, and the same advice applies. On Windows, check that <b>Hide from screen sharing</b> is on in the inspector.
</details>

<details>
<summary><b>The prompter doesn't stay on top on Wayland</b></summary>

Reko runs through XWayland so it can stay on top. If you set <code>REKO_NATIVE_WAYLAND=1</code>, staying on top depends on your compositor.
</details>

## Building from source

You need [Rust](https://rustup.rs/), Node 20 or newer, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system. On Debian or Ubuntu:

```sh
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
  libasound2-dev libudev-dev libssl-dev build-essential
```

Then:

```sh
git clone https://github.com/shashwat558/reko.git
cd reko
npm install
npm run tauri dev      # run it
npm run tauri build    # build installers: .deb/.rpm/AppImage, .dmg, .msi
```

### How it's built

| Part | Technology |
|---|---|
| App shell | [Tauri 2](https://tauri.app/) (Rust) |
| Interface | Svelte 5 and TypeScript |
| Speech recognition | [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) streaming models, Silero VAD |
| Audio | cpal |
| Storage | SQLite |
| Phone remote | axum web server with WebSockets |
| Controllers | gilrs |
| Recording | the web view's camera capture and MediaRecorder |
| Updates | Tauri updater, GitHub Releases |

```
src/                    Interface (Svelte)
  windows/Main.svelte     Library, editor, inspector
  windows/Prompter.svelte The prompter
  windows/Recorder.svelte The recorder
  lib/                    Script parsing, settings, rehearsal tracking
src-tauri/src/          Rust
  voice.rs                Microphone, speech recognition, sound gate
  follow.rs               Matching what you say to the script
  prompter.rs             Prompter window: placement, docking, capture hiding
  remote.rs, remote.html  Phone remote
  import.rs               .docx / .odt / .pdf import
  ai.rs                   Claude rewrites
  cli.rs                  `reko script`: the library from the terminal
  recorder.rs             Recorder window, writing recordings to disk
  updater.rs              Checking for and installing updates
  hotkeys.rs              Global shortcuts, GNOME integration
```

### Checks

```sh
npm run check                   # type-check the interface
cd src-tauri && cargo test      # Rust tests (script follower, import, sound gate, …)
```

Command-line tools for testing without the interface:

| Command | What it does |
|---|---|
| `reko --voice-test <model> <file.wav> "script"` | Runs voice follow on a recording and prints where it thinks you are |
| `reko --mic-test [seconds]` | Shows your mic level and the talking/quiet decisions live |
| `reko --install-model <id>` | Downloads a speech model |
| `reko --import-test <file>` | Shows what importing a document produces |
| `ANTHROPIC_API_KEY=… reko --ai <task> <file> [model]` | Runs a rewrite in the terminal |

To try `reko script` without touching your own library, point it at another folder: `XDG_DATA_HOME=/tmp/reko-test reko script list` (Linux).

## Roadmap

- [x] Core prompter: library, editor, floating prompter, shortcuts, mirror
- [x] Voice follow, sound mode, voice commands
- [x] Hidden from screen sharing, top-edge and notch docking, phone remote, game controllers
- [x] Document import, rehearsal stats, rewriting with Claude
- [x] Record yourself on camera with the script on screen
- [x] Installers for every platform and auto-update
- [ ] Code-signed installers for macOS and Windows
- [ ] Verified voice follow in more languages

## Contributing

Bug reports, feature ideas and pull requests are welcome. It's especially helpful to hear how Reko behaves on macOS, on Windows, and on Linux desktops other than GNOME. When you open an issue, include your OS and version, and the scroll mode you were using.

For code changes, run `npm run check` and `cargo test` before opening a pull request.

## Credits

Speech recognition by [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (k2-fsa). Speech models by the Next-gen Kaldi team, NVIDIA NeMo, Banafo (Kroko ASR) and Alpha Cephei (Vosk), under the licenses listed in [Voice languages](#voice-languages). Voice detection by [Silero VAD](https://github.com/snakers4/silero-vad).

## License

[MIT](LICENSE)
