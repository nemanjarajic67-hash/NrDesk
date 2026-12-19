//! All managed directories are children of the trusted installation folder.
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::windows::fs::MetadataExt,
    path::{Component, Path, Prefix},
    process::Command,
};
use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
fn plain(m: &fs::Metadata) -> bool {
    m.file_attributes() & 0x400 == 0
}
pub fn directory(p: &Path) -> io::Result<()> {
    match fs::create_dir(p) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let m = p.symlink_metadata()?;
    if !m.is_dir() || !plain(&m) {
        return Err(io::Error::other("Expected a regular app directory"));
    }
    Ok(())
}
pub fn regular(p: &Path) -> bool {
    p.symlink_metadata().is_ok_and(|m| m.is_file() && plain(&m))
}
pub fn bounded(p: &Path, max: usize) -> io::Result<Vec<u8>> {
    if !regular(p) {
        return Err(io::Error::other("Invalid app file"));
    }
    let mut bytes = Vec::new();
    File::open(p)?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(io::Error::other("App file too large"));
    }
    Ok(bytes)
}
pub fn replace(p: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = p.with_added_extension(format!("{}.tmp", std::process::id()));
    let mut f = File::create_new(&tmp)?;
    let written = f.write_all(bytes);
    drop(f);
    let result = written.and_then(|_| fs::rename(&tmp, p));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub fn video(p: &Path) -> io::Result<()> {
    let local = matches!(p.components().next(),Some(Component::Prefix(prefix)) if matches!(prefix.kind(),Prefix::Disk(_)));
    if !local
        || !p.is_absolute()
        || p.components().skip(1).any(|c| {
            matches!(c, Component::ParentDir) || c.as_os_str().to_string_lossy().contains(':')
        })
    {
        return Err(io::Error::other("Choose a local video file"));
    }
    let root = super::wide(&format!("{}:\\", &p.to_string_lossy()[..1]));
    if unsafe { GetDriveTypeW(root.as_ptr()) } == 4
        || !regular(p)
        || !p.extension().is_some_and(|v| {
            matches!(
                v.to_string_lossy().to_ascii_lowercase().as_str(),
                "mp4" | "mov" | "m4v" | "wmv"
            )
        })
    {
        return Err(io::Error::other(
            "Choose a local MP4, MOV, M4V or WMV video",
        ));
    }
    Ok(())
}
pub fn decoder() -> io::Result<Command> {
    let tool = super::dir().join("tools/ffmpeg.exe");
    if !regular(&tool) {
        return Err(io::Error::other(
            "Install a trusted Windows FFmpeg build in tools/ffmpeg.exe",
        ));
    }
    let mut cmd = Command::new(tool);
    cmd.current_dir(super::dir()).env_remove("FFREPORT").args([
        "-max_alloc",
        "268435456",
        "-format_whitelist",
        "mov,asf",
        "-protocol_whitelist",
        "file",
    ]);
    Ok(cmd)
}
#[test]
fn rejects_invalid_sources() {
    for name in [
        r"\\example.invalid\share\test.mp4",
        r"C:\temp\..\clip.mp4",
        "https://example.invalid/movie.mp4",
        r"C:\test.mp4:extra.mp4",
        "movie.mp4",
    ] {
        assert!(video(Path::new(name)).is_err())
    }
}

pub fn space(additional: u64) -> io::Result<()> {
    let folder = crate::wide(&super::dir().to_string_lossy());
    let mut available = 0;
    if unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            folder.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if available.saturating_sub(additional) < 1024 * 1024 * 1024 {
        return Err(io::Error::other(
            "Not enough disk space to leave 1 GiB free",
        ));
    }
    Ok(())
}
