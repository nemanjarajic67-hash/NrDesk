use super::cache;
use std::{io, path::Path};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};
pub struct Player {
    input: crate::mapped::Input,
    remaining: u64,
    next_header: Option<u32>,
    surface: crate::surface::Surface,
}
impl Player {
    pub fn open(path: &Path) -> io::Result<Self> {
        let (width, height) = cache::dimensions();

        let mut p = Self {
            input: crate::mapped::Input::open(path)?,
            remaining: 0,
            next_header: None,
            surface: crate::surface::Surface::new(width, height)?,
        };
        p.advance()?;
        Ok(p)
    }
    // Fold consecutive duplicate records into the timer delay, avoiding unnecessary wakeups.
    pub fn hold(&mut self) -> u32 {
        let mut ticks = 1;
        while self.next_header.is_none() && self.remaining >= 4 && ticks < 300 {
            let Ok(record) = self.input.header() else {
                self.remaining = 0;
                break;
            };
            if record != 0 {
                self.next_header = Some(record);
                break;
            }
            self.remaining -= 4;
            ticks += 1;
        }
        ticks
    }
    pub fn advance(&mut self) -> io::Result<bool> {
        let first = self.remaining == 0;
        if first {
            self.input.rewind();
            self.remaining = self.input.len;
        }
        let record = if let Some(header) = self.next_header.take() {
            header
        } else {
            self.input.header()?
        };
        let patch = record & crate::patch::TAG != 0;
        let n = (record & !crate::patch::TAG) as usize;
        if n > unsafe { lz4_sys::LZ4_compressBound(self.surface.bytes().len() as i32) } as usize
            || self.remaining < n as u64 + 4
            || (first && (n == 0 || patch))
        {
            return Err(io::Error::other("Invalid frame length"));
        }
        self.remaining -= n as u64 + 4;
        if n == 0 {
            return Ok(false);
        }
        let block = self.input.take(n)?;
        if patch {
            crate::patch::apply(self.surface.bytes(), block)?;
            return Ok(true);
        }
        let target = self.surface.bytes();
        let len = unsafe {
            lz4_sys::LZ4_decompress_safe(
                block.as_ptr().cast(),
                target.as_mut_ptr().cast(),
                n as _,
                target.len() as _,
            )
        };
        if len != target.len() as i32 {
            return Err(io::Error::other("Invalid frame"));
        }

        Ok(true)
    }
    pub fn pixels(&self) -> (&[u32], usize, usize) {
        self.surface.pixels()
    }
    pub unsafe fn draw(&self, dc: HDC, _r: RECT) {
        self.surface.present(dc);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    #[test]
    #[ignore = "set NRDESK_VIDEO and NRDESK_CACHE to check a 30 fps Fit cache against its source"]
    fn reference_frames() {
        let path = std::env::var_os("NRDESK_CACHE").unwrap();
        let src = std::env::var_os("NRDESK_VIDEO").unwrap();
        let (width, height) = cache::dimensions();
        let mut player = Player::open(Path::new(&path)).unwrap();
        let mut child = std::process::Command::new("tools/ffmpeg.exe")
            .args([
                "-loglevel",
                "error",
                "-threads",
                "2",
                "-filter_threads",
                "2",
                "-i",
            ])
            .arg(src)
            .args([
                "-map",
                "0:V:0",
                "-an",
                "-vf",
                &cache::filter(width, height, 0, 30),
                "-frames:v",
                "10",
                "-threads",
                "1",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut buf = vec![0; player.surface.bytes().len()];
        let mut ticks = 0;
        for i in 0..10 {
            if ticks == 0 {
                if i > 0 {
                    player.advance().unwrap();
                }
                ticks = player.hold();
            }
            ticks -= 1;
            child.stdout.as_mut().unwrap().read_exact(&mut buf).unwrap();
            assert!(buf == player.surface.bytes(), "Frame {i} differs");
        }
        assert!(child.wait().unwrap().success());
        while player.remaining > 0 {
            player.advance().unwrap();
        }
        player.advance().unwrap();
        assert!(Player::open(Path::new(&path)).unwrap().surface.bytes() == player.surface.bytes());
    }
}

#[test]
#[ignore = "set NRDESK_CACHE to a prepared wallpaper to time frame decoding"]
fn benchmark() {
    let path = std::env::var_os("NRDESK_CACHE").unwrap();
    let mut p = Player::open(Path::new(&path)).unwrap();
    let mut samples = Vec::new();
    for pass in 0..4 {
        loop {
            let t = std::time::Instant::now();
            let changed = p.advance().unwrap();
            if changed && pass > 0 {
                samples.push(t.elapsed().as_micros());
            }
            if p.remaining == 0 {
                break;
            }
        }
    }
    samples.sort_unstable();
    println!(
        "{} changes, mean {} us, p95 {} us, p99 {} us, max {} us",
        samples.len(),
        samples.iter().sum::<u128>() / samples.len() as u128,
        samples[samples.len() * 95 / 100],
        samples[samples.len() * 99 / 100],
        samples.last().unwrap()
    );
}
