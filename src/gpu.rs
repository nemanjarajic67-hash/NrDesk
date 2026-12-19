//! Optional Direct2D hardware presentation. All COM objects stay on the UI thread.
use super::*;
use winapi::{
    shared::dxgiformat::DXGI_FORMAT_B8G8R8A8_UNORM,
    um::{
        d2d1::*,
        dcommon::{D2D1_ALPHA_MODE_IGNORE, D2D1_PIXEL_FORMAT},
    },
    Interface,
};
struct Target {
    hwnd: HWND,
    dims: (usize, usize, i32, i32),
    target: *mut ID2D1HwndRenderTarget,
    bitmap: *mut ID2D1Bitmap,
}
impl Drop for Target {
    fn drop(&mut self) {
        unsafe {
            if !self.bitmap.is_null() {
                (*self.bitmap).Release();
            }
            if !self.target.is_null() {
                (*self.target).Release();
            }
        }
    }
}
impl Target {
    unsafe fn open(hwnd: HWND, dims: (usize, usize, i32, i32)) -> Option<Self> {
        let (w, h, dw, dh) = dims;
        let mut factory: *mut ID2D1Factory = null_mut();
        if D2D1CreateFactory(
            D2D1_FACTORY_TYPE_SINGLE_THREADED,
            &ID2D1Factory::uuidof(),
            null(),
            (&mut factory as *mut *mut ID2D1Factory).cast(),
        ) < 0
        {
            return None;
        }
        let mut out = Self {
            hwnd,
            dims,
            target: null_mut(),
            bitmap: null_mut(),
        };
        let format = D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        };
        let prop = D2D1_RENDER_TARGET_PROPERTIES {
            _type: D2D1_RENDER_TARGET_TYPE_HARDWARE,
            pixelFormat: format,
            dpiX: 96.,
            dpiY: 96.,
            ..zeroed()
        };
        let window = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: hwnd.cast(),
            pixelSize: D2D1_SIZE_U {
                width: dw as _,
                height: dh as _,
            },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        let result = (*factory).CreateHwndRenderTarget(&prop, &window, &mut out.target);
        (*factory).Release();
        if result < 0 {
            return None;
        }
        let bitmap = D2D1_BITMAP_PROPERTIES {
            pixelFormat: format,
            dpiX: 96.,
            dpiY: 96.,
        };
        if (*out.target).CreateBitmap(
            D2D1_SIZE_U {
                width: w as _,
                height: h as _,
            },
            null(),
            0,
            &bitmap,
            &mut out.bitmap,
        ) < 0
        {
            return None;
        }
        Some(out)
    }
    unsafe fn paint(&self, pixels: &[u32]) -> bool {
        let (w, h, dw, dh) = self.dims;
        if pixels.len() != w * h
            || (*self.bitmap).CopyFromMemory(null(), pixels.as_ptr().cast(), (w * 4) as u32) < 0
        {
            return false;
        }
        let rect = D2D1_RECT_F {
            left: 0.,
            top: 0.,
            right: dw as f32,
            bottom: dh as f32,
        };
        let t = &*self.target;
        t.BeginDraw();
        t.DrawBitmap(
            self.bitmap,
            &rect,
            1.,
            D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            null(),
        );
        t.EndDraw(null_mut(), null_mut()) >= 0
    }
}
thread_local! {
    static TARGET:RefCell<Option<Target>>=const{RefCell::new(None)};
    static ENABLED:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}
pub fn reset(enabled: bool) {
    TARGET.set(None);
    ENABLED.set(enabled);
}
pub fn enabled() -> bool {
    ENABLED.get()
}
pub unsafe fn paint(hwnd: HWND, r: RECT, (pixels, w, h): (&[u32], usize, usize)) -> bool {
    if !enabled() || r.right <= 0 || r.bottom <= 0 {
        return false;
    }
    let dims = (w, h, r.right, r.bottom);
    let ok = TARGET.with_borrow_mut(|slot| {
        if slot
            .as_ref()
            .is_none_or(|t| t.hwnd != hwnd || t.dims != dims)
        {
            *slot = Target::open(hwnd, dims)
        }
        slot.as_ref().is_some_and(|t| t.paint(pixels))
    });
    if !ok {
        reset(false);
    }
    ok
}
