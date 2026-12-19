//! Decode directly into the bitmap used for desktop presentation.
use std::{io, ptr::null_mut};
use windows_sys::Win32::Graphics::Gdi::*;
pub struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    original: HGDIOBJ,
    bits: *mut u8,
    size: usize,
    width: i32,
    height: i32,
}
impl Surface {
    pub fn new(width: i32, height: i32) -> io::Result<Self> {
        if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > 36_000_000 {
            return Err(io::Error::other("Invalid display size"));
        }
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as _,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..std::mem::zeroed()
            };
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return Err(io::Error::other("Unable to allocate frame"));
            }
            let original = SelectObject(dc, bitmap);
            if original.is_null() || bits.is_null() {
                DeleteDC(dc);
                DeleteObject(bitmap);
                return Err(io::Error::other("Unable to select bitmap"));
            }
            // Initialize the entire allocation before exposing any Rust slice.
            std::ptr::write_bytes(bits.cast::<u8>(), 0, (width * height * 4) as usize);
            Ok(Self {
                dc,
                bitmap,
                original,
                bits: bits.cast(),
                size: (width * height * 4) as usize,
                width,
                height,
            })
        }
    }
    pub fn pixels(&self) -> (&[u32], usize, usize) {
        // DIB sections are DWORD aligned. Callers finish GDI writes before reading.
        (
            unsafe { std::slice::from_raw_parts(self.bits.cast(), self.size / 4) },
            self.width as usize,
            self.height as usize,
        )
    }
    pub fn bytes(&mut self) -> &mut [u8] {
        // The 32-bit top-down DIB has exactly width*4 bytes per row. Present
        // flushes all GDI readers before the next exclusive borrow.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.size) }
    }
    pub unsafe fn present(&self, dest: HDC) {
        BitBlt(dest, 0, 0, self.width, self.height, self.dc, 0, 0, SRCCOPY);
        GdiFlush();
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.original);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
