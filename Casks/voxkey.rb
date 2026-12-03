cask "voxkey" do
  version :latest
  sha256 :no_check

  url "https://github.com/oneill4789/voxkey/releases/latest/download/VoxKey-macOS.dmg"
  name "VoxKey"
  desc "Hotkey dictation using OpenRouter speech-to-text"
  homepage "https://github.com/oneill4789/voxkey"

  auto_updates true

  app "VoxKey.app"

  # The app isn't notarized; remove the download quarantine so it opens
  # without the "Apple could not verify" prompt.
  postflight do
    system_command "/usr/bin/xattr",
                   args: ["-dr", "com.apple.quarantine", "#{appdir}/VoxKey.app"]
  end

  uninstall quit: "com.oneill4789.voxkey"

  zap trash: [
    "~/Library/Application Support/VoxKey",
    "~/Library/Application Support/com.oneill4789.voxkey",
    "~/Library/LaunchAgents/VoxKey.plist",
  ]
end
