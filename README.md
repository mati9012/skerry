<p align="center"><img src="assets/icon.png" width="128" alt="Skerry icon"></p>

<h1 align="center">Skerry</h1>

<p align="center"><b>A Dynamic Island for the Mac, written in Rust.</b><br>
It lives in the notch, animates with Core Animation and sleeps when nothing happens.</p>

## What it does

- **Music**: cover, seeking, shuffle, repeat, like and synced lyrics, with any player that reports to macOS.
- **Calls**: time, microphone mute and a way back to the app.
- **Files**: drop them on the island, drag them out later, send them with AirDrop. Originals stay where they are.
- **Timer** and **calendar** with a Join button for the next meeting.
- **Volume and brightness**, charging, low power, Focus and headphones.
- **Clipboard history** (off by default, skips passwords, kept in memory only).
- **Claude Code approvals** (off by default): allow or deny a request from the island.
- **Lock screen** and **every display**.
- Tells you when a new version is out.

The interface is in Polish or English, following the system. Requires macOS 14.4 and Apple silicon.

## Install

Open the `.dmg` and drag Skerry to Applications. The app is not notarized, so macOS blocks the first start: allow it in System Settings → Privacy & Security → Open Anyway.

Everything works without permissions except these, which Skerry asks for only when you turn them on from its menu:

| Permission | Used for |
|---|---|
| Accessibility | brightness, and hiding the system volume bar |
| Calendar | your next meetings |
| Full Disk Access | reading which Focus is on |

Two features use the network: lyrics send the title and artist to [lrclib.net](https://lrclib.net), and the update check asks GitHub once a day. Both can be turned off.

## Build

```bash
./bundle.sh
```

`cargo test --release` runs the unit tests. `./e2e.sh` clicks through the real island and takes over the mouse for about 25 seconds.
