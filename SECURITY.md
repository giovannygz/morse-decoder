# Security Policy

## Supported Versions

Only the latest version on the `main` branch (and deployed to GitHub Pages) receives security fixes.

| Version | Supported |
| ------- | --------- |
| `main` (latest) | Yes |
| Older commits | No |

## Privacy & Security Model

- The **WebAssembly** app processes all audio files, live microphone streams, and MP3/WAV exports **100% locally in your browser** — nothing is uploaded to any server.
- Audio file loading enforces a **100 MB** maximum (`MAX_AUDIO_BYTES`) to guard against out-of-memory conditions on malformed or oversized files.
- The WebAssembly build uses zero `unsafe` blocks in application code and pure safe Rust MP3 encoding (`sori-mp3-enc`, `#![forbid(unsafe_code)]`).

## Reporting a Vulnerability

Please **do not** open a public issue for security vulnerabilities.

Instead, report vulnerabilities privately through GitHub:
1. Open the [Security tab](https://github.com/giovannygz/morse-decoder/security/advisories).
2. Click **Report a vulnerability** to open a private security advisory.
3. Include steps to reproduce, affected target (CLI / Desktop / WebAssembly), and any relevant sample details.

You will receive an acknowledgment as soon as possible and updates until a fix is released.
