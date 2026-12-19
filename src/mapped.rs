//! Expose only a small, read-only window of the cache. The OS can reuse
//! resident pages across loops without copying every frame through ReadFile.
use std::{
    fs::File,
    io,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
    ptr::null,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::Memory::*,
};
pub struct Input {
    mapping: HANDLE,
    _file: File,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    base: u64,
    span: usize,
    cursor: u64,
    pub len: u64,
}
impl Input {
    pub fn open(path: &Path) -> io::Result<Self> {
        // Only other readers may open this file until the player drops its view.
        let file = File::options().read(true).share_mode(1).open(path)?;
        let len = file.metadata()?.len();
        if len == 0 || len > 8 * 1024 * 1024 * 1024 {
            return Err(io::Error::other("Invalid playback cache size"));
        }
        let mapping = unsafe {
            CreateFileMappingW(file.as_raw_handle(), null(), PAGE_READONLY, 0, 0, null())
        };
        if mapping.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            mapping,
            _file: file,
            view: MEMORY_MAPPED_VIEW_ADDRESS {
                Value: std::ptr::null_mut(),
            },
            base: 0,
            span: 0,
            cursor: 0,
            len,
        })
    }
    pub fn rewind(&mut self) {
        self.cursor = 0
    }
    pub fn take(&mut self, size: usize) -> io::Result<&[u8]> {
        let end = self.cursor + size as u64;
        if end > self.len {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if self.cursor < self.base || end > self.base + self.span as u64 {
            // Windows mapping offsets must be allocation-granularity aligned.
            let base = self.cursor & !65535;
            let span = (self.len - base).min((end - base).max(12 * 1024 * 1024)) as usize;
            unsafe {
                let next = MapViewOfFile(
                    self.mapping,
                    FILE_MAP_READ,
                    (base >> 32) as u32,
                    base as u32,
                    span,
                );
                if next.Value.is_null() {
                    return Err(io::Error::last_os_error());
                }
                if !self.view.Value.is_null() {
                    UnmapViewOfFile(self.view);
                }
                self.view = next;
            }
            self.base = base;
            self.span = span;
        }
        if size == 0 {
            return Ok(&[]);
        }
        let offset = (self.cursor - self.base) as usize;
        self.cursor = end;
        // The bounds check and view selection cover this exact range. The
        // borrowed slice cannot outlive the view or be held across a remap.
        Ok(unsafe { std::slice::from_raw_parts(self.view.Value.cast::<u8>().add(offset), size) })
    }
    pub fn header(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
}
impl Drop for Input {
    fn drop(&mut self) {
        unsafe {
            if !self.view.Value.is_null() {
                UnmapViewOfFile(self.view);
            }
            CloseHandle(self.mapping);
        }
    }
}
