//! Cache the exact BGRA display frames. FFmpeg runs only during import.
use super::dir;
use std::{
    collections::hash_map::DefaultHasher,
    fs::{self, File},
    hash::{Hash, Hasher},
    io::{self, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Stdio},
    thread::{self, JoinHandle},
};
pub struct Job {
    hardware: bool,
    child: Child,
    writer: Option<JoinHandle<io::Result<()>>>,
    partial: PathBuf,
    pub output: PathBuf,
}
impl Drop for Job {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        if let Some(t) = self.writer.take() {
            let _ = t.join();
        }
        let _ = fs::remove_file(&self.partial);
    }
}
impl Job {
    pub fn poll(&mut self) -> io::Result<bool> {
        let Some(status) = self.child.try_wait()? else {
            return Ok(false);
        };
        let write = self
            .writer
            .take()
            .ok_or_else(|| io::Error::other("Job already complete"))?
            .join()
            .map_err(|_| io::Error::other("Cache worker stopped"))?;
        if !status.success()
            && self.hardware
            && write.as_ref().err().is_none_or(|e| {
                matches!(
                    e.kind(),
                    io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData
                )
            })
        {
            return Err(io::ErrorKind::Unsupported.into());
        }
        write?;
        if !status.success() {
            return Err(io::Error::other("Video conversion failed"));
        }
        fs::rename(&self.partial, &self.output)?;
        Ok(true)
    }
}
pub enum Source {
    Ready(PathBuf),
    Preparing(Job),
}
pub fn dimensions() -> (i32, i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        (
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}
pub(crate) fn filter(w: i32, h: i32, fit: usize, fps: u32) -> String {
    let mode = match fit {
        0 => format!(":force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:black"),
        1 => format!(":force_original_aspect_ratio=increase,crop={w}:{h}"),
        _ => String::new(),
    };
    format!("fps={fps},scale={w}:{h}:flags=lanczos+accurate_rnd+full_chroma_int:reset_sar=1{mode},format=bgra")
}
pub fn prepare(path: &Path, fps: u32, fit: usize, hardware: bool) -> io::Result<Source> {
    let folder = dir().join("playback-cache");
    super::storage::directory(&folder)?;
    super::storage::video(path)?;
    let (w, h) = dimensions();
    if !(1..=16384).contains(&w) || !(1..=8192).contains(&h) || w * h > 36000000 {
        return Err(io::Error::other("Unsupported desktop dimensions"));
    }
    let mut hash = DefaultHasher::new();
    let metadata = path.metadata()?;
    (
        5u32,
        path,
        w,
        h,
        fps,
        fit,
        metadata.len(),
        metadata.modified()?,
    )
        .hash(&mut hash);
    let key = hash.finish();
    let output = folder.join(format!("{}{key:016x}.nrd", prefix(path)));
    let old = folder.join(format!("loop-{key:016x}.nrd"));
    if !output.exists() && old.is_file() {
        fs::rename(old, &output)?;
    }

    if super::storage::regular(&output) {
        return Ok(Source::Ready(output));
    }
    if path.canonicalize()?.starts_with(folder.canonicalize()?) {
        return Err(io::Error::other(
            "Select the original video outside the playback cache",
        ));
    }
    let partial = folder.join(format!("preparing-{}.tmp", std::process::id()));
    super::storage::space(64 * 1024 * 1024)?;
    let mut decoder = super::storage::decoder()?;
    if hardware {
        decoder.args(["-hwaccel", "d3d11va"]);
    }
    let mut child = decoder
        .creation_flags(0x08000000 | 0x00004000)
        .args([
            "-nostdin",
            "-loglevel",
            "error",
            "-threads",
            "2",
            "-filter_threads",
            "2",
            "-i",
        ])
        .arg(path)
        .args([
            "-map",
            "0:V:0",
            "-an",
            "-sn",
            "-dn",
            "-vf",
            &filter(w, h, fit, fps),
            "-threads",
            "1",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let pipe = child.stdout.take().unwrap();
    let temp = match File::create_new(&partial) {
        Ok(t) => t,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
    };
    let writer = Some(thread::spawn(move || {
        encode(pipe, temp, (w * h * 4) as usize)
    }));
    Ok(Source::Preparing(Job {
        hardware,
        writer,
        child,
        partial,
        output,
    }))
}
// The first frame is independent. Later frames may contain sparse lossless pixel patches.
// Identical frames occupy just a zero-length marker and require no redraw.
fn encode(mut input: impl Read, mut file: impl Write, size: usize) -> io::Result<()> {
    let mut previous = vec![0u8; size];
    let mut current = previous.clone();
    let mut block = vec![0u8; unsafe { lz4_sys::LZ4_compressBound(size as i32) } as usize];
    let mut total = 0u64;
    let mut patch = Vec::with_capacity(size + size.div_ceil(32));
    while input.read(&mut current[..1])? != 0 {
        input.read_exact(&mut current[1..])?;
        if total > 0 {
            crate::patch::pack(&previous, &current, &mut patch);
        }
        let (tag, bytes) = if total > 0 && patch.len() == size.div_ceil(32) {
            (0, &[][..])
        } else if total > 0 && patch.len() < size {
            (crate::patch::TAG, &patch[..])
        } else {
            let n = unsafe {
                lz4_sys::LZ4_compress_default(
                    current.as_ptr().cast(),
                    block.as_mut_ptr().cast(),
                    size as _,
                    block.len() as _,
                )
            };
            if n <= 0 {
                return Err(io::Error::other("Frame compression failed"));
            }
            (0, &block[..n as usize])
        };
        let prev = total;
        total += 4 + bytes.len() as u64;
        if prev >> 26 != total >> 26 {
            super::storage::space(64 * 1024 * 1024 + bytes.len() as u64)?;
        }
        if total > 8 * 1024 * 1024 * 1024 {
            return Err(io::Error::other(
                "Lossless cache exceeds 8 GiB. Choose a shorter clip.",
            ));
        }
        file.write_all(&(tag | bytes.len() as u32).to_le_bytes())?;
        file.write_all(bytes)?;
        std::mem::swap(&mut previous, &mut current);
    }
    if total == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Empty video"));
    }
    file.flush()
}
pub fn prune(active: &Path, original: &Path) {
    let Some(parent) = active.parent() else {
        return;
    };
    let Ok(files) = fs::read_dir(parent) else {
        return;
    };
    let mut older = Vec::new();
    let mut total = active.metadata().map_or(0, |m| m.len());
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(active) {
        let _ = f.set_modified(std::time::SystemTime::now());
    }
    for file in files.flatten() {
        let path = file.path();
        let name = file.file_name();
        let Some(key) = name
            .to_str()
            .and_then(|n| n.strip_prefix("loop-"))
            .and_then(|n| n.strip_suffix(".nrd"))
        else {
            continue;
        };
        if (valid_key(key)
            || key
                .split_once('-')
                .is_some_and(|(a, b)| valid_key(a) && valid_key(b)))
            && path != active
            && path != original
        {
            if let Ok(meta) = file.metadata() {
                total += meta.len();
                older.push((meta.modified().ok(), path, meta.len()));
            }
        }
    }
    older.sort();
    for (_, path, size) in older {
        if total <= 3 * 1024 * 1024 * 1024 {
            break;
        }
        if fs::remove_file(path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}
#[test]
fn exact_pixels() {
    let mut input: Vec<u8> = (0..=255).collect();
    input.extend([17; 256]);
    input.extend([17; 256]);
    input.extend([65; 256]);
    let mut packed = vec![];
    encode(&input[..], &mut packed, 256).unwrap();
    let mut pixels = vec![0; 256];
    let mut cursor = &packed[..];
    for frame in input.as_chunks::<256>().0 {
        let mut len = [0; 4];
        cursor.read_exact(&mut len).unwrap();
        let len = u32::from_le_bytes(len) as usize;
        if len > 0 {
            let mut buf = vec![0; 256];
            assert_eq!(
                unsafe {
                    lz4_sys::LZ4_decompress_safe(
                        cursor.as_ptr().cast(),
                        buf.as_mut_ptr().cast(),
                        len as _,
                        256,
                    )
                },
                256
            );
            pixels.copy_from_slice(&buf);
            cursor = &cursor[len..];
        }
        assert_eq!(pixels, frame);
    }
}

fn digest(key: impl Hash) -> String {
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    format!("{:016x}", h.finish())
}
fn prefix(path: &Path) -> String {
    format!("loop-{}-", digest(path.file_name().unwrap()))
}
fn valid_key(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn owned(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|s| s.strip_suffix(".nrd"))
        .is_some_and(valid_key)
}
// Earlier cache names used an opaque hash of source metadata and settings.
// Reproduce those keys without opening or modifying any external video.
fn legacy(path: &Path, metadata: &fs::Metadata) -> io::Result<std::collections::HashSet<String>> {
    let mut keys = std::collections::HashSet::new();
    let mut aliases = vec![path.to_owned()];
    if let Some(home) = std::env::var_os("USERPROFILE") {
        aliases.push(
            PathBuf::from(home)
                .join("Desktop")
                .join(path.file_name().unwrap()),
        );
    }
    let (w, h) = dimensions();
    for source in aliases {
        for fps in [4u32, 8, 16, 30] {
            for fit in 0usize..3 {
                let len = metadata.len();
                let time = metadata.modified()?;
                for version in [3u32, 4, 5] {
                    let key = digest((version, &source, w, h, fps, fit, len, time));
                    keys.insert(format!("loop-{key}.nrd"));
                }
                for version in [1u32, 2] {
                    let key = digest((version, &source, fps, fit, len, time));
                    keys.insert(format!("loop-{key}.mp4"));
                }
            }
        }
    }
    Ok(keys)
}
pub fn remove_for(path: &Path) -> io::Result<()> {
    let folder = dir().join("playback-cache");
    if !folder.exists() {
        return Ok(());
    }
    super::storage::directory(&folder)?;
    let prefix = prefix(path);
    let keys = legacy(path, &path.metadata()?)?;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(n) = name.to_str() else { continue };
        if entry.file_type()?.is_file() && (owned(n, &prefix) || keys.contains(n)) {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}
#[test]
fn cache_ownership() {
    let a = prefix(Path::new("clip one.mp4"));
    let b = prefix(Path::new("clip two.mp4"));
    let name = format!("{a}1234567890abcdef.nrd");
    assert!(owned(&name, &a));
    assert!(!owned(&name, &b));
    assert!(!owned(&format!("{a}other.mp4"), &a));
}

#[test]
#[ignore = "set NRDESK_VIDEO to inspect legacy cache associations without deleting anything"]
fn inspect_legacy() {
    let path = PathBuf::from(std::env::var_os("NRDESK_VIDEO").unwrap());
    let names = legacy(&path, &path.metadata().unwrap()).unwrap();
    for entry in fs::read_dir("playback-cache").unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        println!(
            "{}: {}",
            name,
            names.contains(&name) || owned(&name, &prefix(&path))
        );
    }
}

pub fn clear_inactive(active: Option<&Path>) -> io::Result<u64> {
    let folder = dir().join("playback-cache");
    super::storage::directory(&folder)?;
    clear_from(&folder, active)
}
fn clear_from(folder: &Path, active: Option<&Path>) -> io::Result<u64> {
    let mut freed = 0;
    for entry in fs::read_dir(folder)? {
        let e = entry?;
        let path = e.path();
        if Some(path.as_path()) == active || !super::storage::regular(&path) {
            continue;
        }
        let name = e.file_name();
        let Some(key) = name
            .to_str()
            .and_then(|s| s.strip_prefix("loop-"))
            .and_then(|s| s.strip_suffix(".nrd"))
        else {
            continue;
        };
        if valid_key(key)
            || key
                .split_once('-')
                .is_some_and(|(a, b)| valid_key(a) && valid_key(b))
        {
            let n = e.metadata()?.len();
            fs::remove_file(&path)?;
            freed += n;
        }
    }
    Ok(freed)
}

#[test]
fn clear_keeps_active_and_unrelated_files() {
    let dir = super::dir().join(format!("cleanup-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let active = dir.join("loop-0123456789abcdef.nrd");
    let other = dir.join("loop-0123456789abcdef-0123456789abcdef.nrd");
    let personal = dir.join("notes.nrd");
    for f in [&active, &other, &personal] {
        fs::write(f, b"test").unwrap();
    }
    assert_eq!(clear_from(&dir, Some(&active)).unwrap(), 4);
    assert!(active.exists() && personal.exists() && !other.exists());
    fs::remove_file(active).unwrap();
    fs::remove_file(personal).unwrap();
    fs::remove_dir(dir).unwrap();
}
