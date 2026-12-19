# NrDesk

NrDesk is a native Windows 11 wallpaper player written in Rust. It displays animated landscapes and muted local videos behind desktop icons. The library includes frame-rate controls, screen fitting, optional GPU acceleration, and automatic pausing.

![Alpine dusk scene](preview.png)

## Download for Windows 11 x64

Download **NrDesk-0.2.0-windows-x64.zip** from [Releases](https://github.com/nemanjarajic67-hash/NrDesk/releases/latest). Compare the ZIP with the SHA-256 file on the release page. Extract the entire folder to a writable location you control, then run **NrDesk.exe** as a standard user. The portable build is unsigned.

The three built-in scenes work immediately. To import videos, add FFmpeg using the instructions below. Updating an existing copy? Exit NrDesk from the tray before replacing program files. Keep your Library, playback-cache and settings.txt.

## Video support

FFmpeg is a separate download. From the extracted folder, review and run the optional script in PowerShell if your local policy permits it.

```powershell
.\Install-FFmpeg.ps1
```

The script downloads the Windows x64 essentials archive from GyanD on GitHub, checks the pinned SHA-256 digest and extracts only ffmpeg.exe into tools. It refuses to overwrite an existing decoder. For manual installation or updates, use a trusted current Windows x64 build from the [FFmpeg download page](https://ffmpeg.org/download.html), verify its checksum and place the executable at `tools/ffmpeg.exe`. Only import trusted local MP4, MOV, M4V or WMV files.

## Build on Windows

Use a writable local folder that only you control. Install stable Rust for Windows x64 MSVC, Visual Studio C++ Build Tools and the Windows SDK. The Rust components rustfmt and clippy are used for checks.

Open the folder in VS Code and use **Terminal → Run Task → NrDesk: run**, or use PowerShell.

```powershell
./build.ps1 test
./build.ps1 run
```

The build script uses the locked dependencies and puts the release executable next to the assets. Building stops the running copy in this folder before replacing it. Running the executable inside target/release directly will use a different data directory.

## Controls

- Select **Add Live Wallpaper** to save a full copy under Library. Choose a thumbnail to switch wallpapers. The red trash button permanently removes the selected library copy, its preview and associated caches after confirmation. It leaves external originals alone.
- Choose 4, 8, 16 or 30 FPS. Fit shows the entire image, Fill crops centrally and Stretch changes its proportions. Multiple monitors share a virtual desktop.
- **Pause When Covered** pauses the shared wallpaper when a visible app fills a monitor or its work area, even if another window takes focus. Minimized and cloaked windows are ignored.
- **Playback Options** provides optional Direct2D hardware rendering. If rendering fails, NrDesk falls back to CPU rendering. GPU rendering can increase power use or memory use. Compare both modes on your machine.
- **Hardware video decoding** asks FFmpeg to use D3D11VA when building new caches. It has no effect on existing caches. If hardware decoding fails, NrDesk tries software decoding. Cached pixel updates still use the CPU in both rendering modes.
- **Pause when idle** stops animation after five minutes of inactivity. **Pause for 15 minutes** is a temporary break that can be cancelled with Resume. Other pause conditions still apply.
- **Clear unused cache** removes inactive NrDesk playback files after confirmation. Saved videos stay in the library. Reopening a cleared video takes additional preparation time.
- **Start with Windows** registers an optional per-user sign-in entry that opens the app in the tray. Turn this off before moving or uninstalling NrDesk.
- Close the window to continue in the tray. Click the icon to reopen or right-click to exit. Tab, Enter and Escape work in the window. Use `--tray` for background launch and `--quit` to stop.

## Performance and storage

The app prepares lossless 8-bit BGRA display frames at the desktop resolution, using Lanczos scaling. Original files stay unchanged. A reusable bitmap receives changed pixels directly, with AVX2 where supported and portable fallback code. Repeated frames extend the display timer. Pausing stops that timer.

Initial preparation and changes to fit, frame rate or display size can use substantial CPU and disk space. The playback-cache folder may be much larger than the source. A single cache is limited to 8 GiB. During import and preparation the app checks free space and aims to leave at least 1 GiB free. Older caches are trimmed toward 3 GiB in total, retaining the active file. You can remove the cache while stopped. Memory mapping lets Windows reuse resident pages. Physical reads may occur on a cold cache or under memory pressure. CPU usage depends on motion, hardware and window coverage.

The desktop layer relies on Explorer behavior that can change with Windows updates. NrDesk attempts to recreate the canvas if the desktop window disappears.

## Verification

Run `cargo fmt --check`, `cargo clippy --release --locked --all-targets -- -D warnings`, `cargo test --release --locked` and `cargo audit` with cargo-audit installed. For optional media tests set NRDESK_VIDEO and NRDESK_CACHE to a matching local source and 30 FPS Fit cache on the current display, then run `cargo test --release --locked -- --include-ignored --test-threads=1`. Optional tests require FFmpeg and a prepared cache.

## Third-party software

See [SECURITY.md](SECURITY.md) for limitations and reporting. Inter is loaded privately with the [SIL Open Font License](assets/fonts/LICENSE.txt). Dependency notices are in [notices](notices).
