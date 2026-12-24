<div align="center">
  <img src="ui/icon.png" alt="AurPlayer icon" width="110" />
  <h1>AurPlayer</h1>
  <p>A simple desktop app for <strong>YouTube Music</strong>, rebuilt in Rust.</p>

[![Downloads](https://img.shields.io/github/downloads/nubsuki/AurPlayer-Rust/total?style=for-the-badge&logo=github&logoColor=white&color=238636)](https://github.com/nubsuki/AurPlayer-Rust/releases)
[![Release](https://img.shields.io/github/v/release/nubsuki/AurPlayer-Rust?style=for-the-badge&logo=github&logoColor=white&color=238636)](https://github.com/nubsuki/AurPlayer-Rust/releases)
[![Windows Available](https://img.shields.io/badge/Windows-Available-238636?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/nubsuki/AurPlayer-Rust/releases)
[![License](https://img.shields.io/github/license/nubsuki/AurPlayer-Rust?style=for-the-badge&logo=apache&logoColor=white&color=238636)](LICENSE)
[![Stars](https://img.shields.io/github/stars/nubsuki/AurPlayer-Rust?style=for-the-badge&logo=github&logoColor=white&color=238636)](https://github.com/nubsuki/AurPlayer-Rust)
[![BuyMeACoffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-Donate-FFDD00?style=for-the-badge&logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/nubsuki)

</div>

This is the Rust version of [AurPlayer](https://github.com/nubsuki/AurPlayer), which was made with Electron. It is a full rewrite with [Tauri](https://tauri.app), and the goal is to use less memory and CPU. The build was made with help of Claude.

## Screenshots

<div align="center">
  <img src="docs/home.png" alt="YouTube Music in AurPlayer" width="800" />
  <p>The main window</p>
  <img src="docs/options.png" alt="The mini player options" width="800" />
  <p>Options, with the mini player's themes</p>
  <img src="docs/mini-player.png" alt="The mini player" width="340" />
  <p>The mini player</p>
</div>

## Features

- **Mini player**: a small player with 8 themes that shows while the app is in the tray.
- **Listen Along**: host a party, or join an open one, and hear the same music at the same time. You can also see the open parties at [aurplayer.nubsuki.xyz](https://aurplayer.nubsuki.xyz).
- **Discord Rich Presence**: shows your current song on your Discord profile.
- **Plugins**: drag a plugin's folder into the app to install it. Only install plugins you trust, because they can see and change your YouTube Music page.
- **System tray**: keeps the music playing when you close the window.
- **Start with system**: opens the app when you log in.

You can set all of this up in **Options**.

## Plugins

AurPlayer comes without plugins. You can find optional ones in [AurPlayer-Plugins](https://github.com/nubsuki/AurPlayer-Plugins), and choose which to install yourself.

## Download

Get the latest version from [Releases](https://github.com/nubsuki/AurPlayer-Rust/releases). For now, it is only tested on Windows.

## Disclaimer

This is an independent open-source project and is not affiliated with, endorsed by, or sponsored by YouTube, Google LLC, or Alphabet Inc.

## License

AurPlayer uses the [Apache License 2.0](LICENSE).
