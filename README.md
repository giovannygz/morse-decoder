<a id="readme-top"></a>

<div align="center">

  [![CI][ci-shield]][ci-url]
  [![Deploy to GitHub Pages][deploy-shield]][deploy-url]
  [![License: GPL-3.0][license-shield]][license-url]
  [![Rust][rust-shield]][rust-url]
  [![WebAssembly][wasm-shield]][wasm-url]

  <br />
  <br />
  <a href="https://giovannygz.github.io/morse-decoder/">
    <img src="assets/social-preview.png" alt="Morse Decoder Studio" width="760" />
  </a>

  <h1 align="center">Morse Decoder Studio</h1>

  <p align="center">
    A real-time Morse code audio decoder, visualizer, and MP3/WAV synthesizer built in pure Rust — runs in the browser (WebAssembly), as a desktop app, and as a CLI.
    <br />
    <br />
    <a href="https://giovannygz.github.io/morse-decoder/"><strong>Launch Live Web App »</strong></a>
    &middot;
    <a href="https://github.com/giovannygz/morse-decoder/issues/new?labels=bug">Report Bug</a>
    &middot;
    <a href="https://github.com/giovannygz/morse-decoder/issues/new?labels=enhancement">Request Feature</a>
  </p>
</div>

<details>
  <summary>Table of Contents</summary>
  <ol>
    <li>
      <a href="#about-the-project">About The Project</a>
      <ul>
        <li><a href="#key-features">Key Features</a></li>
        <li><a href="#built-with">Built With</a></li>
      </ul>
    </li>
    <li>
      <a href="#getting-started">Getting Started</a>
      <ul>
        <li><a href="#prerequisites">Prerequisites</a></li>
        <li><a href="#installation--build">Installation &amp; Build</a></li>
      </ul>
    </li>
    <li>
      <a href="#usage">Usage</a>
      <ul>
        <li><a href="#web-app-webassembly">Web App (WebAssembly)</a></li>
        <li><a href="#desktop-gui">Desktop GUI</a></li>
        <li><a href="#cli">CLI</a></li>
      </ul>
    </li>
    <li><a href="#privacy--security">Privacy &amp; Security</a></li>
    <li><a href="#running-tests">Running Tests</a></li>
    <li><a href="#license">License</a></li>
  </ol>
</details>

## About The Project

**Morse Decoder Studio** decodes Morse code from live microphone input or audio files and converts text back into playable, downloadable Morse audio — all powered by a single Rust codebase targeting **WebAssembly**, **native desktop GUI (`eframe`/`egui`)**, and **CLI**.

### Key Features

- **Live Microphone Decoder:**
  - Real-time synchronized 3-band scope: waveform + Hann-windowed Goertzel envelope (300–1200 Hz), debounced binary ON/OFF pulse, and aligned dots/dashes/letters.
  - Adjustable graph time scale (5–60 s) with slider and `−` / `+` buttons.
  - Automatic frequency locking, 1D adaptive WPM clustering (2-means), and acoustic pulse-stretch bias compensation.
  - 2-line live translation output (`Morse:` / `Text:`) with one-click copy buttons.
- **Audio File Decoder:**
  - Multi-format decoding via `symphonia` (no FFmpeg required): **MP3, WAV, OGG, FLAC, and M4A/AAC**.
  - **Drag-and-drop** file loading across both web and desktop.
  - Built-in audio playback with an interactive timeline/scrub bar and a synchronized vertical playhead cursor on the signal graph.
- **Text-to-Morse Studio (MP3 / WAV):**
  - 450 ms debounced live Morse preview supporting `A–Z`, `0–9`, Spanish `Ñ` (`--.--`), accented vowels, and common punctuation.
  - **Synchronized playback spotlight animation** in the browser: inactive letters dim while the active letter and exact sounding dot or dash glow brightly, with click-to-seek, auto-scroll, and a **Follow playback** toggle (automatically pauses when scrolling manually).
  - Pure safe Rust MP3 encoding via [`sori-mp3-enc`](https://crates.io/crates/sori-mp3-enc) (zero C FFI, zero `unsafe`) plus 16-bit PCM WAV export.
- **Web Experience:**
  - Default **English** UI with instant **ES / EN** language switcher.
  - **Dark / Light** theme toggle and persistent preferences (`localStorage`) for language, theme, and preferred audio input device.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

### Built With

- [![Rust][rust-badge]][rust-url]
- [![WebAssembly][wasm-badge]][wasm-url]
- [![egui/eframe][egui-badge]][egui-url]
- [![Trunk][trunk-badge]][trunk-url]
- [![GitHub Actions][gha-badge]][gha-url]

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Getting Started

### Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) (stable toolchain with `cargo` and `rustup`)
- For the WebAssembly build only:
  ```powershell
  rustup target add wasm32-unknown-unknown
  cargo install --locked trunk
  ```

### Installation & Build

Clone the repository and build either the native binary or the WebAssembly bundle:

```powershell
git clone https://github.com/giovannygz/morse-decoder.git
cd morse-decoder

# Native desktop GUI + CLI release build
cargo build --release

# WebAssembly development server (http://127.0.0.1:8080)
trunk serve --release

# WebAssembly production bundle (outputs to dist/)
trunk build --release
```

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Usage

### Web App (WebAssembly)

Open the hosted version directly — no installation required:

**https://giovannygz.github.io/morse-decoder/**

> **Note:** Browser microphone capture requires **HTTPS** (provided automatically by GitHub Pages) or `localhost` / `127.0.0.1`.

### Desktop GUI

Launch without arguments or with the `gui` subcommand:

```powershell
.\target\release\morse-decoder.exe
# or
.\target\release\morse-decoder.exe gui
```

### CLI

Decode an audio file (MP3, WAV, OGG, FLAC, M4A):

```powershell
.\target\release\morse-decoder.exe file path\to\audio.mp3 --show-morse --verbose
```

List available audio input devices:

```powershell
.\target\release\morse-decoder.exe devices
```

Decode live microphone input with 2-line Morse/text output and calibration meter:

```powershell
.\target\release\morse-decoder.exe live --show-morse --meter
```

Generate a Morse audio file (MP3 or WAV depending on extension):

```powershell
.\target\release\morse-decoder.exe generate "HELLO WORLD SOS" -o sample.mp3 --wpm 20 --freq 700
.\target\release\morse-decoder.exe generate "HELLO WORLD SOS" -o sample.wav --wpm 20 --freq 700 --noise 0.05
```

> **Windows tip:** If long dashes (`---`) break up during live capture, disable *Audio Enhancements* (noise suppression / echo cancellation / AGC) in *Settings → System → Sound → Input → Microphone properties*.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Privacy & Security

- **100% client-side in WebAssembly:** audio files, microphone streams, and generated MP3/WAV exports are processed locally in your browser and never uploaded to any server.
- **No external runtime dependencies:** the bundled `dist/` output loads zero third-party scripts, fonts, or CDNs.
- **Memory safety:** `MAX_AUDIO_BYTES` caps uploaded audio at 100 MB, and the WASM build compiles with zero `unsafe` code in application sources (`sori-mp3-enc` enforces `#![forbid(unsafe_code)]`).
- See [`SECURITY.md`](SECURITY.md) for how to report security vulnerabilities privately.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Running Tests

Run all unit and integration tests (including round-trip MP3 encoding/decoding and timing regression tests):

```powershell
cargo test
```

## Contributing

Contributions are welcome! Please read [`CONTRIBUTING.md`](CONTRIBUTING.md) for our GitFlow workflow (`feature/*` → `develop` → `main`) and local verification commands.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## License

Distributed under the **GNU General Public License v3.0 (`GPL-3.0-only`)**. See [`LICENSE`](LICENSE) for the full license text.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<!-- Markdown link & image definitions -->
[ci-shield]: https://github.com/giovannygz/morse-decoder/actions/workflows/ci.yml/badge.svg
[ci-url]: https://github.com/giovannygz/morse-decoder/actions/workflows/ci.yml
[deploy-shield]: https://github.com/giovannygz/morse-decoder/actions/workflows/deploy.yml/badge.svg
[deploy-url]: https://github.com/giovannygz/morse-decoder/actions/workflows/deploy.yml
[license-shield]: https://img.shields.io/badge/License-GPL--3.0-blue.svg
[license-url]: https://github.com/giovannygz/morse-decoder/blob/main/LICENSE
[rust-shield]: https://img.shields.io/badge/Rust-stable-orange.svg?logo=rust
[rust-url]: https://www.rust-lang.org/
[wasm-shield]: https://img.shields.io/badge/Target-WebAssembly-654FF0.svg?logo=webassembly&logoColor=white
[wasm-url]: https://webassembly.org/
[rust-badge]: https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white
[wasm-badge]: https://img.shields.io/badge/WebAssembly-654FF0?style=for-the-badge&logo=webassembly&logoColor=white
[egui-badge]: https://img.shields.io/badge/egui%20%2F%20eframe-0.31-1E88E5?style=for-the-badge
[egui-url]: https://github.com/emilk/egui
[trunk-badge]: https://img.shields.io/badge/Trunk-WASM%20Bundler-38BDF8?style=for-the-badge
[trunk-url]: https://trunkrs.dev/
[gha-badge]: https://img.shields.io/badge/GitHub%20Actions-Pages-2088FF?style=for-the-badge&logo=githubactions&logoColor=white
[gha-url]: https://github.com/giovannygz/morse-decoder/actions
