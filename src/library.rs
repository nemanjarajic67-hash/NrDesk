use super::dir;
use std::{
    fs::{self, File},
    io::{self, Read},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
};

pub fn root() -> PathBuf {
    dir().join("Library")
}
pub fn list() -> Vec<PathBuf> {
    let mut items = vec![];
    if super::storage::directory(&root()).is_err()
        || super::storage::directory(&root().join("Previews")).is_err()
    {
        return items;
    }
    if let Ok(entries) = fs::read_dir(root()) {
        for e in entries.flatten() {
            let p = e.path();
            if super::storage::regular(&p)
                && p.extension().is_some_and(|ext| {
                    matches!(
                        ext.to_string_lossy().to_ascii_lowercase().as_str(),
                        "mp4" | "wmv" | "m4v" | "mov"
                    )
                })
            {
                items.push(p)
            }
        }
    }
    items.sort_by_cached_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.created()).ok()));
    items
}
pub fn poster(p: &Path) -> PathBuf {
    root()
        .join("Previews")
        .join(p.file_name().unwrap())
        .with_added_extension("bgra")
}
pub const POSTER_BYTES: usize = 640 * 360 * 4;
fn same(a: &Path, b: &Path) -> io::Result<bool> {
    let mut left = File::open(a)?;
    let mut right = File::open(b)?;
    if left.metadata()?.len() != right.metadata()?.len() {
        return Ok(false);
    }
    let mut x = vec![0; 65536];
    let mut y = vec![0; 65536];
    loop {
        let n = left.read(&mut x)?;
        if n == 0 {
            return Ok(true);
        }
        right.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
    }
}
pub fn import(p: PathBuf) -> io::Result<PathBuf> {
    let base = root();
    super::storage::video(&p)?;
    super::storage::directory(&base)?;
    super::storage::directory(&base.join("Previews"))?;
    let mut dest = base.join(
        p.file_name()
            .ok_or_else(|| io::Error::other("Missing filename"))?,
    );
    let mut i = 1;
    while dest.exists() && p != dest && (!super::storage::regular(&dest) || !same(&p, &dest)?) {
        i += 1;
        dest = base.join(format!(
            "{} ({i}).{}",
            p.file_stem().unwrap().to_string_lossy(),
            p.extension().unwrap_or_default().to_string_lossy()
        ))
    }
    let thumb = poster(&dest);
    if !dest.exists()
        || thumb
            .metadata()
            .map_or(true, |m| m.len() != POSTER_BYTES as u64)
    {
        let output = super::storage::decoder()?
            .stderr(std::process::Stdio::null())
            .creation_flags(0x08004000)
            .args(["-nostdin","-loglevel","error","-threads","2","-filter_threads","1","-i"])
            .arg(&p)
            .args(["-map","0:V:0","-an","-frames:v","1","-vf",
                   "scale=640:360:force_original_aspect_ratio=increase:reset_sar=1,crop=640:360,format=bgra",
                   "-threads","1","-f","rawvideo","pipe:1"])
            .output()?;
        if !output.status.success() || output.stdout.len() != POSTER_BYTES {
            return Err(io::Error::other("Unable to read video preview"));
        }
        if !dest.exists() {
            super::storage::space(p.metadata()?.len())?;
            let tmp = base.join(format!("import-{}.part", std::process::id()));
            let mut input = File::open(&p)?;
            let mut file = File::create_new(&tmp)?;
            let size = input.metadata()?.len();
            let copied = io::copy(&mut input.by_ref().take(size), &mut file).and_then(|n| {
                if n == size {
                    Ok(())
                } else {
                    Err(io::Error::other("Video changed during import"))
                }
            });
            drop(file);
            if let Err(err) = copied.and_then(|_| fs::rename(&tmp, &dest)) {
                let _ = fs::remove_file(tmp);
                return Err(err);
            }
        }
        super::storage::replace(&thumb, &output.stdout)?;
    }
    Ok(dest)
}
pub fn title(p: &Path) -> String {
    let name = p.file_stem().unwrap_or_default().to_string_lossy();
    let s = name.strip_suffix("-wallsflow-com").unwrap_or(&name);
    s.split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            let first = chars.next().unwrap().to_uppercase();
            format!("{first}{}", chars.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ")
}
/// Only a direct library entry may be removed. Never follow the original path.
pub fn delete(p: &Path) -> io::Result<()> {
    if p.parent() != Some(root().as_path()) || !list().iter().any(|entry| entry == p) {
        return Err(io::Error::other("This file is outside the library."));
    }
    super::cache::remove_for(p)?;
    let thumbnail = poster(p);
    if thumbnail.is_file() {
        fs::remove_file(thumbnail)?;
    }
    fs::remove_file(p)
}
