<div align="center">

<img src="ui/icon.png" alt="AurPlayer icon" width="120" />

# AurPlayer

**A simple, light desktop app for YouTube Music, rebuilt in Rust.**

[![Download for Windows](https://img.shields.io/badge/Download_for_Windows-E60A5A?style=for-the-badge)](https://github.com/nubsuki/AurPlayer-Rust/releases/latest)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy_Me_a_Coffee-FFDD00?style=for-the-badge&logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/nubsuki)

[![Release](https://img.shields.io/github/v/release/nubsuki/AurPlayer-Rust?style=flat-square&color=E60A5A)](https://github.com/nubsuki/AurPlayer-Rust/releases)
[![Downloads](https://img.shields.io/github/downloads/nubsuki/AurPlayer-Rust/total?style=flat-square&color=E60A5A)](https://github.com/nubsuki/AurPlayer-Rust/releases)
[![Stars](https://img.shields.io/github/stars/nubsuki/AurPlayer-Rust?style=flat-square&color=E60A5A)](https://github.com/nubsuki/AurPlayer-Rust/stargazers)
[![License](https://img.shields.io/github/license/nubsuki/AurPlayer-Rust?style=flat-square&color=E60A5A)](LICENSE)

[Features](#features) · [Performance](#performance) · [Screenshots](#screenshots) · [Plugins](#plugins) · [Download](#download)

<img src="docs/home.png" alt="YouTube Music in AurPlayer" width="800" />

</div>

This is the Rust version of [AurPlayer](https://github.com/nubsuki/AurPlayer), which was made with Electron. It is a full rewrite with [Tauri](https://tauri.app), and the goal is to use less memory and CPU. The build was made with help of Claude.

## Features

- **Mini player**: a small player with 8 themes that shows while the app is in the tray.
- **Listen Along**: host a party, or join an open one, and hear the same music at the same time. You can also see the open parties at [aurplayer.nubsuki.xyz](https://aurplayer.nubsuki.xyz).
- **Discord Rich Presence**: shows your current song on your Discord profile.
- **Plugins**: drag a plugin's zip or folder into the app to install it.
- **System tray**: keeps the music playing when you close the window.
- **Start with system**: opens the app when you log in.

You can set all of this up in **Options**.

## Performance

Compared with the Electron version. Memory and CPU were measured while playing a song (1 minute reading):

<table>
  <tr>
    <th></th>
    <th></th>
    <th>Electron</th>
    <th>Rust</th>
    <th>Difference</th>
  </tr>
  <tr>
    <th align="left">Size</th>
    <td colspan="3">Setup file and installed app</td>
    <td align="right"><strong>over 95% less</strong></td>
  </tr>
  <tr>
    <th rowspan="2" align="left">Memory</th>
    <td>Main window</td>
    <td align="right">443 MB</td>
    <td align="right">362 MB</td>
    <td align="right"><strong>18% less</strong></td>
  </tr>
  <tr>
    <td>Mini player</td>
    <td align="right">478 MB</td>
    <td align="right">315 MB</td>
    <td align="right"><strong>34% less</strong></td>
  </tr>
  <tr>
    <th rowspan="2" align="left">CPU</th>
    <td>Main window</td>
    <td align="right">0.76%</td>
    <td align="right">0.50%</td>
    <td align="right"><strong>34% less</strong></td>
  </tr>
  <tr>
    <td>Mini player</td>
    <td align="right">0.30%</td>
    <td align="right">0.17%</td>
    <td align="right"><strong>43% less</strong></td>
  </tr>
</table>

<sub>Each memory and CPU number is the average of one reading of about 1 minute, on Windows 11 with a Ryzen 7 5700X. It includes all of the app's processes. Your results may differ.</sub>

## Screenshots

<div align="center">
  <img src="docs/mini-player.png" alt="The mini player" width="340" />
  <p><em>The mini player</em></p>
  <img src="docs/listen-along-join.png" alt="Open parties in Listen Along" width="800" />
  <p><em>Listen Along: join an open party</em></p>
  <img src="docs/listen-along-host.png" alt="Hosting a party in Listen Along" width="800" />
  <p><em>Listen Along: host your own</em></p>
  <img src="docs/options.png" alt="The mini player options" width="800" />
  <p><em>Options, with the mini player's themes</em></p>
</div>

## Plugins

AurPlayer comes without plugins. You can find optional ones in [AurPlayer-Plugins](https://github.com/nubsuki/AurPlayer-Plugins), and choose which to install yourself.

> [!WARNING]
> Only install plugins you trust, because they can see and change your YouTube Music page.

## Download

Get the latest version from [Releases](https://github.com/nubsuki/AurPlayer-Rust/releases/latest). For now, it is only tested on Windows.

## Disclaimer

This is an independent open-source project and is not affiliated with, endorsed by, or sponsored by YouTube, Google LLC, or Alphabet Inc.

## License

AurPlayer uses the [Apache License 2.0](LICENSE).
