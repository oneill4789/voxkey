<p align="center"><img src="src-tauri/icons/128x128@2x.png" width="96" alt="VoxKey icon"></p>

<h1 align="center">VoxKey</h1>

<p align="center"><b>Free, open source voice typing for macOS and Windows.</b><br>
Press a hotkey, talk, press it again. Your words are pasted wherever your cursor is.</p>

<p align="center">
  <a href="https://github.com/oneill4789/voxkey/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/oneill4789/voxkey"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <img alt="macOS and Windows" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows-lightgrey">
</p>

<p align="center"><img src="docs/overlay.png" width="220" alt="Recording indicator"></p>

VoxKey is a lightweight alternative to paid dictation apps like Spokenly, Wispr Flow, SuperWhisper and MacWhisper. There's no subscription: you bring your own [OpenRouter](https://openrouter.ai) API key and pay only for the audio you transcribe. With the default model (`openai/gpt-4o-mini-transcribe`) that's about **$0.003 per minute, roughly 17 cents per hour of talking**.

## Install

**macOS** (one line in Terminal, no security warnings, installs to Applications):

```sh
curl -fsSL https://raw.githubusercontent.com/oneill4789/voxkey/main/install.sh | bash
```

Prefer Homebrew?

```sh
brew tap oneill4789/voxkey https://github.com/oneill4789/voxkey
brew trust oneill4789/voxkey
brew install --cask voxkey
```

Recent versions of Homebrew only load casks from taps you've trusted, so the `brew trust` step is needed for any third-party tap like this one.

Or download [VoxKey-macOS.dmg](https://github.com/oneill4789/voxkey/releases/latest/download/VoxKey-macOS.dmg) and drag it to Applications. Because the app isn't notarized by Apple, the first launch shows "Apple could not verify..."; click **Done**, then **System Settings → Privacy & Security → Open Anyway**.

**Windows:** download [VoxKey-Windows-setup.exe](https://github.com/oneill4789/voxkey/releases/latest/download/VoxKey-Windows-setup.exe) and run it. If SmartScreen warns, click **More info → Run anyway**.

VoxKey lives in the menu bar (macOS) or system tray (Windows). It updates itself: when a new version is out you'll see a banner in Settings, or use **Check for updates** in the tray menu.

On macOS, allow **Microphone** access the first time you dictate, and turn on VoxKey under **System Settings → Privacy & Security → Accessibility** so it can paste.

## Features

- Global hotkey, in **toggle** mode (press to start, press to stop) or **hold-to-talk** mode. Esc cancels a recording.
- Use a single modifier key as the hotkey, such as **Right Command** or **Right Ctrl**, with left and right keys told apart. Tap it to start and stop, or hold it to talk. Using it in a normal shortcut like Cmd+C doesn't trigger dictation.
- Any OpenRouter speech-to-text model: GPT-4o Transcribe, Whisper, Deepgram Nova-3, ElevenLabs Scribe, Mistral Voxtral, Gemini and more, with the estimated price per hour shown for each.
- Optional language and a vocabulary prompt for names and jargon.
- Copies to the clipboard and pastes at the cursor. Optionally restores your previous clipboard afterwards.
- Floating recording indicator with a level meter, start/stop sounds, tray/menu-bar icon.
- History of recent transcripts with search, copy and the actual cost of each one.
- **Settings sync**: point VoxKey at a folder in iCloud Drive, OneDrive, Dropbox or Google Drive and every computer shares the same key, model, hotkey and vocabulary. Changes made on one computer apply on the others within seconds.
- Automatic updates and launch at login.

<p align="center"><img src="docs/screenshot.png" width="620" alt="VoxKey settings"></p>

## Set up

1. Create an API key at [openrouter.ai/settings/keys](https://openrouter.ai/settings/keys) and paste it into Settings. Click **Test** to check it.
2. Pick your hotkey (default: `Cmd+Shift+Space` on Mac, `Ctrl+Shift+Space` on Windows). Click the Shortcut box and press a combination, or press and release a single modifier like Right Command to use it on its own.
3. Choose a model from the dropdown. Models are sorted by estimated price per hour of audio; the line below the dropdown shows the per-minute estimate and, once you've dictated a few times, what you actually paid on average.
4. On each extra computer, click **Choose synced folder...** and pick the same synced folder. VoxKey creates a `VoxKey/voxkey-settings.json` file there.

## Troubleshooting

**"OpenRouter error 404: 0 endpoints ... ZDR violation (account settings)"**
Your OpenRouter account only allows providers with Zero Data Retention (ZDR), and the model you picked has none. Either:
- turn off the ZDR-only setting at [openrouter.ai/settings/privacy](https://openrouter.ai/settings/privacy). For OpenAI models this means OpenAI may keep the audio for up to 30 days for abuse monitoring, the same as using OpenAI directly; or
- keep ZDR on and pick a model that has a ZDR provider (for example the Mistral Voxtral Transcribe 3 models list a `mistral/zdr` endpoint).

**"OpenRouter rejected the API key" / "Out of OpenRouter credits"**
Click **Test** next to the key. Check the key at [openrouter.ai/settings/keys](https://openrouter.ai/settings/keys) and your balance at [openrouter.ai/settings/credits](https://openrouter.ai/settings/credits).

**macOS: "VoxKey.app Not Opened. Apple could not verify..."**
The app isn't notarized by Apple. Click **Done**, then System Settings → Privacy & Security → **Open Anyway**. Or run `xattr -dr com.apple.quarantine /Applications/VoxKey.app` once.

**Homebrew: "Refusing to load cask oneill4789/voxkey/voxkey from untrusted tap oneill4789/voxkey"**
The full message is: `Error: Refusing to load cask oneill4789/voxkey/voxkey from untrusted tap oneill4789/voxkey. Run brew trust --cask oneill4789/voxkey/voxkey or brew trust oneill4789/voxkey to trust it.` Newer Homebrew won't install from a third-party tap until you trust it. Run `brew trust oneill4789/voxkey` once, then `brew install --cask voxkey` again.

**macOS: text is copied but not pasted**
VoxKey needs Accessibility permission to press Cmd+V for you: System Settings → Privacy & Security → Accessibility, turn on VoxKey. On macOS 27 this list is called **Device Control and Data Access**. If it stops working after an update (likely only when moving from v0.1.x, which used a different signature), remove VoxKey from the list with "−" and add it again.

**macOS: "VoxKey.app would like to control this Mac and access your data" keeps appearing, but VoxKey is already turned on**
The switch in System Settings belongs to one specific copy and signature of VoxKey. If macOS keeps asking, the copy that is running is not the one that was approved. Common causes:
- **Another copy of VoxKey.app** (in Downloads, `~/Applications`, a mounted DMG, or a local `npm run build` in `src-tauri/target`) was the one you approved, or is the one running. VoxKey's error banner shows the path of the running copy.
- **App Translocation**: an app opened straight from Downloads or a DMG with the quarantine flag runs from a temporary read-only path, and its permission never sticks. Move it to Applications and run `xattr -dr com.apple.quarantine /Applications/VoxKey.app`.
- **A different signature**: release builds are signed with the "VoxKey Self-Signed" certificate. A local build is signed ad hoc, so each rebuild looks like a new app to macOS.

To check, run this in Terminal and look for more than one path, a path other than `/Applications/VoxKey.app`, a signature without `Authority=VoxKey Self-Signed`, or TCC log lines about a code requirement mismatch:

```sh
sw_vers -productVersion
mdfind "kMDItemCFBundleIdentifier == 'com.oneill4789.voxkey'"
ps -axo command | grep -i '[v]oxkey.app'
codesign -dvv /Applications/VoxKey.app 2>&1 | grep -E 'Authority|Signature|Identifier'
codesign -d -r- /Applications/VoxKey.app
log show --last 10m --style compact --predicate 'subsystem == "com.apple.TCC"' | grep -i voxkey | tail -20
```

To fix: quit VoxKey, delete every extra copy, then reset its permission and approve it again:

```sh
tccutil reset Accessibility com.oneill4789.voxkey
open /Applications/VoxKey.app
```

When macOS asks, click **Open System Settings** and turn VoxKey on (if it isn't listed, add `/Applications/VoxKey.app` with "+"). Since v0.2.3 VoxKey shows this dialog at most once per launch; before that it asked on every dictation.

**Nothing happens when I press the hotkey**
Another app may own that shortcut; VoxKey shows a red banner in Settings if it couldn't register it. Pick a different one. Shortcuts need a modifier plus a key, an F key alone, or a single modifier key on its own (like Right Command).

**My hotkey also does something else**
VoxKey listens without blocking the key, so if another app or a system shortcut uses the same key, both react. For example, Right Command alone is safe because macOS does nothing with it, but `Cmd+Space` also opens Spotlight. Settings warns about the common system shortcuts. Pick a key nothing else uses, or turn the other shortcut off. Key remappers like Karabiner-Elements change the key before VoxKey sees it, so record the hotkey after setting up your remaps.

**macOS: a single modifier hotkey (like Right Command) does nothing**
Single modifier hotkeys use the same Accessibility permission as pasting: System Settings → Privacy & Security → Accessibility (Device Control and Data Access on macOS 27), turn on VoxKey. If VoxKey is already on but it still shows a red banner, remove it with "−" and add it again. It starts working within a few seconds, no restart needed. In toggle mode, tap the key on its own; if you press another key while holding it (as in Cmd+C), it's treated as a normal shortcut and ignored.

**macOS: pressing F5 or F6 starts Apple Dictation (or Do Not Disturb) instead**
On Mac keyboards the top row runs system features by default, so VoxKey never sees the F key. Either:
- turn on **Use F1, F2, etc. keys as standard function keys** in System Settings → Keyboard → Keyboard Shortcuts → Function Keys (then hold fn for brightness, volume and so on), or
- hold fn while pressing the F key, or
- pick a different hotkey, such as Right Command on its own.
If you use the fn / 🌐 key as your hotkey, set **Press 🌐 key to** to **Do Nothing** in System Settings → Keyboard, and change **Dictation → Shortcut** there so it isn't the fn key. Otherwise macOS reacts to the key as well.

**Windows: the Start menu opens when I use the Windows key as the hotkey**
Windows opens Start when its key is tapped on its own. Use Right Ctrl or Right Alt instead.

**"Nothing heard"**
The recording was silent or under a third of a second. Check the microphone picked under **This computer** and the input level in your system sound settings.

## Where your data goes

- Your API key and settings are stored in `voxkey-settings.json`, either in your user config folder (`~/Library/Application Support/VoxKey` on macOS, `%APPDATA%\VoxKey` on Windows) or in the synced folder you chose. The file is plain text, so only sync it through storage you trust. **Nothing is ever stored in this repository.**
- Audio is recorded only while dictation is on, kept in memory, and sent to OpenRouter (`/api/v1/audio/transcriptions`) for transcription. It is never written to disk.
- Transcript history is kept locally on each computer.

## Develop

Requirements: Rust (stable), Node 18+, and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```sh
npm install
npm run dev      # run with hot reload
npm run build    # build an installer for the current OS
```

The UI is plain HTML/JS in `ui/`. The Rust side (`src-tauri/src/`) handles the hotkey (`lib.rs`, plus `modkey.rs` for single modifier keys), audio capture and WAV encoding (`audio.rs`), the OpenRouter calls (`openrouter.rs`), pasting (`paste.rs`) and settings (`settings.rs`).

Releases: bump `version` in `src-tauri/tauri.conf.json`, `package.json` and `src-tauri/Cargo.toml`, then push `main` to the `release` branch (`git push origin main:release`). GitHub Actions builds the macOS (universal) and Windows installers, publishes release `v<version>` with stable download names, and uploads `latest.json` for the in-app updater. Pushing to `test-build` builds without publishing.

The workflow uses two optional repository secrets (Settings → Secrets and variables → Actions):
- `TAURI_SIGNING_PRIVATE_KEY`: the [Tauri updater](https://v2.tauri.app/plugin/updater/) private key matching the `pubkey` in `tauri.conf.json`. Without it, builds skip update artifacts. Forks must generate their own (`npx tauri signer generate`) and replace the `pubkey`.
- `MACOS_CERTIFICATE_P12`: a base64 self-signed code-signing certificate named "VoxKey Self-Signed" (p12 password `voxkey`). Signing every build with the same certificate lets macOS keep the Microphone and Accessibility permissions across updates. Without it, builds are ad-hoc signed.

## License

MIT
