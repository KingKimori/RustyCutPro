<p align="center">
  <img src="assets/icon.png" width="128" height="128" alt="Rusty Cut Pro Icon" />
</p>

<h1 align="center">Rusty Cut Pro</h1>

<p align="center">
  <strong>A fast, cross-platform Magnetic Timeline video editor built in pure Rust — with built-in local AI editing assistance.</strong><br/>
  Vibe-coded for fun to bring a snappy, modern magnetic-timeline workflow to <strong>Linux</strong>, <strong>Windows</strong>, and <strong>macOS</strong> without being locked to one OS.
</p>

---

## Why Rusty Cut Pro?

Most pro-feeling magnetic-timeline editors are either locked to macOS, weighed down by subscriptions, or slow to launch. **Rusty Cut Pro** is a lightweight native Rust app (`eframe`/`egui` + `FFmpeg`) built for quick, tactile editing:

| Feature | Rusty Cut Pro | Typical Free / Cross-Platform Editors |
| :--- | :--- | :--- |
| **Native Speed** | Pure Rust binary — launches in under a second | Often heavy Electron or multi-GB suites |
| **OS Freedom** | Runs on **Linux** (Arch/CachyOS, Debian/Ubuntu, Fedora), **Windows**, and **macOS** | Magnetic-timeline workflows are usually macOS-only |
| **Local AI Editor** | Built-in model selector (`3B`–`70B`), RAM auto-recommendation, local Ollama / LM Studio scan, **mandatory permission prompt before every edit** | Rarely built-in or requires paid cloud subscriptions |
| **Trackpad & Haptics** | Two-finger frame-by-frame scrubbing + pinch-to-zoom + macOS Force Touch haptics | Basic mouse-wheel scrolling |
| **Adaptive High Refresh** | Native **120 Hz / 240 Hz / 320 Hz+** VSync when active, drops to **1 Hz** when idle | Often locked to 60 Hz or wastes GPU when idle |
| **No Subscriptions** | Free, open-source, works offline | Watermarks, paywalls, or cloud logins |

---

## Key Features

- **Magnetic Timeline & Stacked Tracks** — Click-and-drag magnetic `Main` lane plus `+V` / `+A` buttons for stacking video overlays (`V1..Vn`) and audio layers (`A1..An`). Right-click any `V#`/`A#` track label to delete that track (with full **Undo** support).
- **Projects Home Screen (Multi-Video Switcher)** — Click **Projects** in the top toolbar to create (`+ New Video`), switch between, or delete separate video projects. Each project stores its own timeline (`project.rcp`) and its own Editing Agent memory (`agent_memory.json`), and deleting a project cleans up its memory and temp files to free storage.
- **One-Click Cut, Edge Trimming & Live Frame Clock** — Cut directly at the playhead (`Cmd/Ctrl+B`, toolbar **Cut** button, or right-click on the playhead line). Grab either edge handle on any clip to trim/resize down to 1 frame with snapping and live duration readouts. The `< 00:00:00:00 >` frame stepper shows the live playhead timecode.
- **Trackpad Scrubbing & Haptics** — Two-finger horizontal scrubbing previews frames live with macOS Force Touch haptics; pinch-to-zoom scales the timeline smoothly; vertical track scrolling stops cleanly at the topmost/bottommost track.
- **Audio Splitting** — Right-click any video clip and choose **Split / Detach Audio** (`Cmd/Ctrl+Shift+S`) to edit, mute, move, or delete audio independently.
- **Built-in Green Screen Keyer, Color Grading & Effects** — Chroma keying (with edge smoothness, hole fill, and spill suppression), exposure/contrast/saturation/temperature/tint, color wheels, LUT presets, transitions, and real-time scopes.
- **Permission-Gated Editing Agent** — Runs locally or connects to **Ollama**, **LM Studio**, or any **custom LAN/remote server IP**. Shows live **CPU**, **RAM**, **GPU**, **Best** model size recommendation (based on *actually free* RAM and CPU load), and a live **Token** window (`2K`–`32K`). Dropdown lists **only** models you add, import (`.gguf`/`.bin`, including external drives), or scan locally. Reviews pacing for YouTube, remembers per-video preferences, spills older context to a temporary disk buffer when RAM pressure hits `>= 80%` (auto-deleted on exit/project delete), and **always asks permission (`Allow` / `Deny`)** before changing your timeline.
- **Smart GPU Routing** — In **Settings → Basic**, assign **Auto (Smart)** or pick separate GPUs for **Video Editor / Export** vs. **Editing Agent** on multi-GPU rigs.
- **Custom Themes, OLED Black & Subtle Background Image** — Switch between **Rusty (Default)**, **OLED Black** (`#000000`), or **Custom** accent/surface colors, plus an optional low-opacity background image behind panels (never shown inside the Timeline).
- **Adaptive High Refresh Rate (1 Hz → 120 / 240 / 320 Hz+)** — Runs at your display's full native refresh rate via VSync while editing, scrolling, playing, or animating, and drops to **1 Hz** when idle to save CPU, GPU, and battery.
- **Hardware-Accelerated Export** — Exports via `FFmpeg` (H.264, HEVC, ProRes, AV1, VP9, GIF, WAV, MP3) with VideoToolbox, NVENC, AMF, QuickSync, or multi-core CPU rendering.
- **Undo / Redo & Non-Overlapping Responsive Layout** — Toolbar buttons for **Undo**, **Redo**, **Import**, **Export**, **Settings**, **Projects**, **Editing Agent**, and **Reset Layout**, with safe minimum window sizes so controls never crush together.
---

## System Requirements

### macOS
| | Minimum | Recommended |
| :--- | :--- | :--- |
| **OS** | macOS 12 Monterey | macOS 14 Sonoma / 15 Sequoia or newer |
| **CPU** | Intel (`x86_64`) or Apple Silicon (`M1`) | Apple Silicon (`M1` – latest) |
| **RAM** | 8 GB | 16 GB+ (32 GB+ for 4K / large local AI models) |
| **Storage** | 500 MB (plus space for media & cache) | SSD with 10 GB+ free |

> One **Universal `.dmg`** supports both Apple Silicon (`arm64`) and Intel (`x86_64`) Macs automatically.

### Windows
| | Minimum | Recommended |
| :--- | :--- | :--- |
| **OS** | Windows 10 (64-bit) | Windows 11 (64-bit) |
| **CPU** | Dual-core `x64` or `ARM64` | 6+ core `x64` / Snapdragon `ARM64` |
| **RAM** | 8 GB | 16 GB+ |
| **GPU** | DirectX 11 / Vulkan capable | Dedicated GPU with NVENC/AMF or Intel QuickSync |
| **Storage** | 500 MB (plus space for media & cache) | SSD with 10 GB+ free |

> **Why not Windows XP / 7 / 8?** Modern Rust toolchains, `wgpu`/`eframe` graphics drivers, and current `FFmpeg` builds require Windows 10 or newer for security and hardware-acceleration APIs.

### Linux (including CachyOS, Arch, Ubuntu/Debian, Fedora)
| | Minimum | Recommended |
| :--- | :--- | :--- |
| **Kernel** | Linux `5.4+` (LTS) / `glibc 2.31+` | Modern `6.x+` kernel (e.g. **CachyOS**, Arch, Fedora, Ubuntu 24.04+) |
| **Distros** | Debian 11+, Ubuntu 20.04+, Fedora 36+, Arch / CachyOS | **CachyOS** / Arch / Fedora Workstation / Ubuntu 24.04 |
| **CPU** | `x86_64` or `aarch64` (`arm64`) | Multi-core `x86_64` or `arm64` |
| **RAM** | 8 GB | 16 GB+ |
| **Dependencies** | `ffmpeg`, ALSA, Wayland or X11 | `ffmpeg` + GPU drivers (Mesa / NVIDIA) |

---

## Installation

### macOS (Drag to Applications)
1. Download `RustyCutPro-1.0.0-macOS-Universal.dmg` from Releases.
2. Open the `.dmg` and drag **Rusty Cut Pro** into your **Applications** folder.
3. Launch it from Applications or Spotlight (works natively on both Apple Silicon and Intel Macs).

### Linux (Automatic Distro & CPU Detection)
Run the automatic installer script — it detects your CPU (`x86_64` / `arm64` / `armv7` / `i686`) and distro family (Arch/CachyOS, Debian/Ubuntu, Fedora, openSUSE), lets you pick the **default OS drive** or a **custom location** (like an external SSD), and installs icons + launcher shortcuts so the icon shows up properly in your dock and task manager:
```bash
chmod +x scripts/install-linux.sh
./scripts/install-linux.sh
```

### Windows (Automatic CPU Detection & Custom Drive Support)
Run the installer bootstrapper (or download the matching `Setup.exe` directly). It auto-detects `x64` / `ARM64` / `x86` and lets you install to your **default OS drive** (`C:\Program Files\Rusty Cut Pro`) or any **custom folder** (like an external SSD):
```powershell
.\scripts\install-windows.ps1
```

---


---

## Keyboard Shortcuts

On Windows and Linux, use `Ctrl` instead of `Cmd` and `Alt` instead of `Opt`.

| Shortcut | Action |
| :--- | :--- |
| `Space` | Play / Pause |
| `J` / `K` / `L` | Shuttle Reverse / Stop / Forward (`-8x` to `+8x`) |
| `←` / `→` (`Shift` for 10 frames) | Step 1 frame backward / forward |
| `Home` | Jump to start of timeline |
| `E` / `W` / `Q` / `D` | Append / Insert / Connect / Overwrite selected asset |
| `A` / `T` / `P` / `R` / `B` / `Z` / `H` | Select / Trim / Position / Range / Blade / Zoom / Hand tool |
| `Cmd+B` / `Cmd+Shift+B` | Blade (cut) at playhead / Blade all tracks |
| `Opt+[` / `Opt+]` | Trim clip start / end to playhead |
| `,` / `.` | Nudge selected clip 1 frame left / right |
| `Cmd+C` / `Cmd+X` / `Cmd+V` | Copy / Cut / Paste clip |
| `Cmd+Shift+V` / `Cmd+D` | Paste clip attributes / Duplicate clip |
| `Cmd+Z` / `Cmd+Shift+Z` | Undo / Redo |
| `Cmd+Shift+S` | Detach / split audio from selected video clip |
| `Opt+S` / `Shift+S` / `S` | Solo clip / Audio skimming / Video skimming |
| `V` / `M` / `N` | Enable/Disable clip / Add marker / Toggle snapping |
| `F` / `I` / `O` / `Opt+X` | Mark Favorite / Set In / Set Out / Clear range |
| `Opt+W` | Insert gap at playhead |
| `Backspace` / `Shift+Backspace` | Ripple delete / Delete and leave gap |
| `Cmd+=` / `Cmd+-` / `Shift+Z` | Timeline Zoom In / Zoom Out / Zoom to Fit |
| `Cmd+I` / `Cmd+S` / `Cmd+E` | Import media / Save project / Export movie |
| `Cmd+4` / `Cmd+7` | Toggle Inspector / Toggle Video Scopes |
| `Shift+T` | Toggle Viewer Transform on-screen controls |

## Building from Source

```bash
# Run tests
cargo test

# Build & run locally
cargo run --release

# Build macOS Universal app / DMG (requires both rustup targets)
bash scripts/build_macos_dmg.sh universal
```

## Notes
- Rusty Cut Pro is an independent, fan-made open-source project built purely for fun. It is not affiliated with, endorsed by, or derived from Apple Inc. or Final Cut Pro.
