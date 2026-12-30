//! Explicit Windows operations. Merely importing the library performs no OS writes.
use crate::{AppIdentity, Dpi, Palette, Theme::Color, ThemeMode};
use std::{
    marker::PhantomData,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    rc::Rc,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::Registry::*,
    UI::{Accessibility::*, WindowsAndMessaging::*},
};

pub fn Wide(Text: &str) -> Vec<u16> {
    Text.encode_utf16().chain(Some(0)).collect()
}
pub fn ResolvePalette(Mode: ThemeMode) -> Palette {
    unsafe {
        let mut Contrast: HIGHCONTRASTW = zeroed();
        Contrast.cbSize = size_of::<HIGHCONTRASTW>() as u32;
        if SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            Contrast.cbSize,
            (&mut Contrast as *mut HIGHCONTRASTW).cast(),
            0,
        ) != 0
            && Contrast.dwFlags & HCF_HIGHCONTRASTON != 0
        {
            let mut P = Palette::Standard(false);
            P.HighContrast = true;
            P.Background = Color::FromColorRef(GetSysColor(COLOR_WINDOW));
            P.Surface = Color::FromColorRef(GetSysColor(COLOR_BTNFACE));
            P.Text = Color::FromColorRef(GetSysColor(COLOR_WINDOWTEXT));
            P.Muted = Color::FromColorRef(GetSysColor(COLOR_GRAYTEXT));
            P.Border = P.Text;
            P.Selection = Color::FromColorRef(GetSysColor(COLOR_HIGHLIGHT));
            P.SelectionText = Color::FromColorRef(GetSysColor(COLOR_HIGHLIGHTTEXT));
            P.Focus = P.Text;
            return P;
        }
        let Dark = match Mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => {
                let mut Value = 1u32;
                let mut Size = 4;
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    Wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize").as_ptr(),
                    Wide("AppsUseLightTheme").as_ptr(),
                    RRF_RT_REG_DWORD,
                    null_mut(),
                    (&mut Value as *mut u32).cast(),
                    &mut Size,
                );
                Value == 0
            }
        };
        Palette::Standard(Dark)
    }
}
/// An owned font. UI resources are thread-affine and intentionally !Send / !Sync.
pub struct Font {
    Handle: HFONT,
    _Thread: PhantomData<Rc<()>>,
}
impl Font {
    pub fn New(Dpi: Dpi, LogicalHeight: i32, Weight: i32) -> Result<Self, String> {
        if !(6..=256).contains(&LogicalHeight) || !(0..=1000).contains(&Weight) {
            return Err("Font height or weight is outside its supported range.".into());
        }
        let Handle = unsafe {
            CreateFontW(
                -Dpi.Scale(LogicalHeight),
                0,
                0,
                0,
                Weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                Wide("Segoe UI").as_ptr(),
            )
        };
        if Handle.is_null() {
            return Err("Could not create a UI font.".into());
        }
        Ok(Self {
            Handle,
            _Thread: PhantomData,
        })
    }
    pub fn Handle(&self) -> HFONT {
        self.Handle
    }
}
impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.Handle);
        }
    }
}
pub struct Brush {
    Handle: HBRUSH,
    _Thread: PhantomData<Rc<()>>,
}
impl Brush {
    pub fn New(Color: Color) -> Result<Self, String> {
        let Handle = unsafe { CreateSolidBrush(Color.ColorRef()) };
        if Handle.is_null() {
            return Err("Could not create a UI brush.".into());
        }
        Ok(Self {
            Handle,
            _Thread: PhantomData,
        })
    }
    pub fn Handle(&self) -> HBRUSH {
        self.Handle
    }
}
impl Drop for Brush {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.Handle);
        }
    }
}

/// # Safety
/// Window must be a live HWND owned by the calling UI thread.
pub unsafe fn ApplyCaption(Window: HWND, P: Palette) {
    unsafe {
        let Dark = i32::from(P.Dark && !P.HighContrast);
        DwmSetWindowAttribute(
            Window,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&Dark as *const i32).cast(),
            4,
        );
    }
}
/// Queue every descendant, including hidden controls. Do not use RDW_UPDATENOW
/// while holding controller state: synchronous painting can reenter the app.
/// # Safety
/// Window must be live and belong to the calling UI thread.
pub unsafe fn Invalidate(Window: HWND) {
    unsafe extern "system" fn Child(Window: HWND, _: isize) -> i32 {
        unsafe {
            InvalidateRect(Window, null(), 1);
        }
        1
    }
    unsafe {
        InvalidateRect(Window, null(), 1);
        EnumChildWindows(Window, Some(Child), 0);
        RedrawWindow(
            Window,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN,
        );
    }
}
/// # Safety
/// Dc must be a live drawing DC. Rect must be in its current coordinate system.
pub unsafe fn Fill(Dc: HDC, Rect: &RECT, Color: Color) {
    unsafe {
        let Old = GetDCBrushColor(Dc);
        SetDCBrushColor(Dc, Color.ColorRef());
        FillRect(Dc, Rect, GetStockObject(DC_BRUSH) as HBRUSH);
        SetDCBrushColor(Dc, Old);
    }
}
/// Suppress Windows error dialogs for the current process.
pub fn QuietErrors(App: AppIdentity) {
    unsafe {
        use windows_sys::Win32::System::{Diagnostics::Debug::*, ErrorReporting::*};
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
        WerSetFlags(WER_FAULT_REPORTING_NO_UI);
    }
    std::panic::set_hook(Box::new(move |_| {
        if let Ok(Path) = App.DataDirectory() {
            let _ = crate::Storage::Log(
                &Path,
                App.Id(),
                "Application",
                "An unexpected error stopped the application.",
            );
        }
    }));
}
