# Security

## Reporting

Please use GitHub private vulnerability reporting if enabled. Otherwise ask the maintainer for a private reporting channel before sharing sensitive details. Include the version, Windows build and a concise description of the impact. Do not attach personal wallpapers, credentials, settings files or untrusted samples to a public issue.

## Trust boundaries

- Run NrDesk as a standard user from a trusted, user-writable local directory. Anyone able to replace the executable, FFmpeg, fonts, cache, build scripts or application data may affect the process. The app does not isolate other processes running as your Windows account.
- The app has no built-in updater or network service. FFmpeg is run as a separate local process with a file-only protocol list, restricted input formats and an allocation limit. These restrictions do not sandbox native decoders or guarantee safe playback of malicious media. Use trusted inputs and keep Windows, FFmpeg, Rust and dependency versions current.
- Video preparation uses CPU, RAM and disk. A file can exhaust available space or take a long time to prepare. Avoid untrusted media and untrusted prebuilt caches.
- The optional sign-in switch manages the current user's NrDesk Run entry. The wallpaper canvas uses Explorer as a parent. The app requires no administrator access and does not install drivers or change device clocks, voltage, firmware or fan settings.
- Optional GPU rendering uses Direct2D. Video preparation can use the GPU through FFmpeg and the installed Windows graphics driver. If playback causes instability, disable both hardware options. The optional decoder installation script downloads a pinned archive and checks its SHA-256 digest before extracting the executable.
- Library, settings, cache and previews can contain private user data. Never upload a live installation. Use a source-only checkout. Release binaries should be built in a clean environment and scanned before distribution.

## Release checks

Review Cargo.lock with RustSec, review FFmpeg separately against [FFmpeg security updates](https://ffmpeg.org/security.html), test the release build, inspect the exact publishing file list for secrets and scan your artifacts. Enable GitHub private vulnerability reporting, dependency alerts and secret scanning where available. A passing check cannot rule out undisclosed issues.
