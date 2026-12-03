# VoxKey

Hotkey dictation for macOS and Windows. Press a shortcut, talk, press it again: VoxKey transcribes your voice with a speech-to-text model on [OpenRouter](https://openrouter.ai), copies the text to the clipboard and pastes it where your cursor is.

You bring your own OpenRouter API key and pay OpenRouter's per-use price directly. `openai/gpt-4o-mini-transcribe` (the default) costs a fraction of a cent per minute of audio.

## Features

- Global hotkey, in **toggle** mode (press to start, press to stop) or **hold-to-talk** mode. Esc cancels a recording.
- Any OpenRouter speech-to-text model (`openai/gpt-4o-mini-transcribe`, `openai/gpt-4o-transcribe`, Whisper, and others). Click **Load list** to see what's currently available.
- Optional language and a vocabulary prompt for names and jargon.
- Copies to the clipboard and pastes at the cursor. Optionally restores your previous clipboard afterwards.
- Floating recording indicator with a level meter, start/stop sounds, tray/menu-bar icon.
- History of recent transcripts with search, copy and per-item cost.
- **Settings sync**: point VoxKey at a folder in iCloud Drive, OneDrive, Dropbox or Google Drive and every computer shares the same key, model, hotkey and vocabulary. Changes made on one computer apply on the others within seconds.
- Launch at login.

## Install

Download the latest installer from the [Releases](../../releases) page.

**Windows:** run `VoxKey_x.y.z_x64-setup.exe`. Windows SmartScreen may warn because the installer isn't code-signed; click **More info → Run anyway**.

**macOS:** open the `.dmg` and drag VoxKey to Applications. The app isn't notarized by Apple, so the first time:

1. Open VoxKey. macOS will say it can't verify the developer.
2. Go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway**.

   Or run this once in Terminal instead: `xattr -dr com.apple.quarantine /Applications/VoxKey.app`

3. When you first dictate, allow **Microphone** access, and turn on VoxKey under **Privacy & Security → Accessibility** so it can paste. After an update you may need to toggle Accessibility off and on again.

VoxKey lives in the menu bar (macOS) or system tray (Windows). Click its icon for Settings and History.

## Set up

1. Create an API key at [openrouter.ai/settings/keys](https://openrouter.ai/settings/keys) and paste it into Settings. Click **Test** to check it.
2. Pick your hotkey (default: `Cmd+Shift+Space` on Mac, `Ctrl+Shift+Space` on Windows).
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

**macOS: text is copied but not pasted**
VoxKey needs Accessibility permission to press Cmd+V for you: System Settings → Privacy & Security → Accessibility, turn on VoxKey. After installing an update, toggle it off and on again (or remove it with "−" and re-add it).

**Nothing happens when I press the hotkey**
Another app may own that shortcut; VoxKey shows a red banner in Settings if it couldn't register it. Pick a different one. Shortcuts need a modifier plus a key (or an F key alone); a modifier on its own, like Right Option or Fn, isn't supported.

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

The UI is plain HTML/JS in `ui/`. The Rust side (`src-tauri/src/`) handles the hotkey (`lib.rs`), audio capture and WAV encoding (`audio.rs`), the OpenRouter calls (`openrouter.rs`), pasting (`paste.rs`) and settings (`settings.rs`).

Releases: bump `version` in `src-tauri/tauri.conf.json`, then push `main` to the `release` branch (`git push origin main:release`). GitHub Actions builds the macOS (universal) and Windows installers and publishes them as release `v<version>`.

## License

MIT
