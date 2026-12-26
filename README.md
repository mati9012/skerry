<p align="center"><img src="assets/icon.png" width="128" alt="Skerry icon"></p>

<h1 align="center">Skerry</h1>

<p align="center"><b>A Dynamic Island for the Mac, written in Rust.</b><br>
1.5 MB on disk, about 17 MB of memory, and asleep when nothing happens.</p>

<p align="center"><a href="https://github.com/mati9012/skerry/releases/latest">Download</a> · <a href="README.pl.md">Polski</a></p>

| Music | Files |
|---|---|
| ![Music](docs/en/music.jpg) | ![Files](docs/en/shelf.jpg) |
| **Calendar** | **Timer** |
| ![Calendar](docs/en/calendar.jpg) | ![Timer](docs/en/timer.jpg) |
| **Calls and volume** | **Claude Code approvals** |
| ![Calls and volume](docs/en/closed.jpg) | ![Claude Code approvals](docs/en/claude.jpg) |

The songs, meetings and files in the screenshots are made up.

## What it does

- **Music** from any player that reports to macOS: cover, seeking, shuffle, repeat, like and synced lyrics. Swipe on the island to change the song.
- **Calls**: how long you have been talking, microphone mute, and a way back to the app.
- **Two things at once**: during a call the music moves to a small bubble next to the island.
- **Files**: drop them on the island, drag them out later, or send them with AirDrop. The originals stay where they are.
- **Calendar**: your next meetings from Apple Calendar, a reminder five minutes before, and a Join button for Meet, Zoom, Teams, Webex and Whereby.
- **Timer** with presets.
- **Volume and brightness**, charging, low battery, Low Power Mode, Focus and headphones.
- **Lock screen**: music and calls stay visible. Files, clipboard and meeting titles do not.
- **Every display**, with or without a notch.
- **Clipboard history**: off by default, kept only in memory, skips passwords marked by password managers.
- **Claude Code approvals**: off by default. Allow or deny a request from the island. If a command is too long to show in full, there is no Allow button.
- **Updates**: Skerry tells you when a new version is out and gives you a button. It never installs anything by itself.

The interface is in English or Polish, following the system.

## The numbers

Measured on a MacBook with an Apple M5 and macOS 27.2.1, version 0.2.1, on 26 December 2026. Both Skerry processes are counted together.

|  | Idle | Music playing |
|---|---|---|
| Processor | 0.07% of one core | 0.03% of one core |
| Memory | 16.6 MB | 18.0 MB |
| Wakeups per second | 0.1 | 0.6 |

|  | Skerry 0.2.1 | boring.notch 2.7.3 |
|---|---|---|
| App size | 1.5 MB | 19.5 MB |
| Memory | about 17 MB | 72 MB |

These are single measurements of 18 to 30 seconds on one Mac, so treat them as a guide. Drawing the animations is done by the macOS window server and is not included in the processor figure.

### Why it is this light

- **Rust, no runtime**: one small native program, with link-time optimization. No Electron, no web view, no SwiftUI.
- **Nothing polls**: music, power, calls, volume and files all arrive as system events. The one exception is clipboard history, which macOS cannot announce, and it is off by default.
- **The window server animates**: springs, blur and the equalizer are handed to Core Animation once, so the app sleeps while they play.
- **Few parts**: about 7,000 lines including tests, and no dependencies beyond Apple bindings and a JSON parser.

## How it compares

According to the makers' websites on 26 December 2026. "Not stated" means the page did not say, not that the feature is missing.

|  | Price | Music | Files | Lock screen | Calls |
|---|---|---|---|---|---|
| **Skerry** | free | yes, with lyrics | yes, AirDrop | yes | yes |
| [NotchNook Pro](https://lo.cafe/notchnook) | $15 on sale (usually $19) or $3 a month | yes, with lyrics | yes, AirDrop and converter | not stated | not stated |
| [Alcove 1.7](https://tryalcove.com) | $12.99 | not stated on the main page | not stated | yes | not stated |
| [DynamicLake 2](https://www.dynamiclake.com) | paid | yes | yes, AirDrop and converter | not stated | yes |
| [boring.notch](https://github.com/TheBoredTeam/boring.notch) | free, open source | yes | yes, AirDrop | planned | not stated |

What Skerry does not have: a file converter, a camera mirror, notes, and notifications from other apps.

## Install

Requires macOS 14.4 or newer and Apple silicon.

1. Download the `.dmg` from the [latest release](https://github.com/mati9012/skerry/releases/latest).
2. Open it and drag Skerry to Applications.
3. Open Skerry. macOS will block it, because the app is not notarized by Apple.
4. Go to System Settings → Privacy & Security, scroll down and click **Open Anyway**.
5. Allow the calendar if you want to see your meetings.

Hover over the notch to open the island. The gear opens the settings, including Open at Login.

To update, download the new version and replace the old one. macOS may ask for the permissions again.

## Permissions and privacy

| Permission | Used for | When |
|---|---|---|
| Calendar | your next meetings | asked at the first start |
| Accessibility | brightness keys, hiding the system volume bar | only if you turn it on |
| Full Disk Access | reading which Focus is on | only if you turn it on |

There is no account, analytics or tracking. Two features use the network, and both can be turned off:

- **Lyrics** send the title and artist of the song to [lrclib.net](https://lrclib.net) when you open the music view.
- **The update check** asks GitHub for the latest version once a day.

Skerry uses private macOS interfaces for the lock screen and for what is playing, so a macOS update can break them.

## Build it yourself

```bash
./bundle.sh
```

The app lands in `dist/Skerry.app`. `cargo test --release` runs the unit tests. `./e2e.sh` clicks through the real island and takes over the mouse for about 25 seconds.
