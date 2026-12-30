use super::*;
use qck_native_app::Storage;
use std::path::Path;

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub X: i32,
    pub Y: i32,
    pub Width: i32,
    pub Height: i32,
}

fn Size(LogicalWidth: i32, LogicalHeight: i32, D: Dpi) -> (i32, i32) {
    let mut Area = R(0, 0, LogicalWidth, LogicalHeight).Physical(D);
    unsafe {
        AdjustWindowRectExForDpi(&mut Area, WINDOW_STYLE, 0, WS_EX_CONTROLPARENT, D.Value());
    }
    (Area.right - Area.left, Area.bottom - Area.top)
}

pub(super) fn Initial(Directory: &Path, Restore: bool) -> Result<Bounds, String> {
    let D = Dpi::New(unsafe { GetDpiForSystem() }.max(96))?;
    let (W, H) = Size(764, 586, D);
    let Default = Bounds {
        X: CW_USEDEFAULT,
        Y: CW_USEDEFAULT,
        Width: W,
        Height: H,
    };
    if !Restore {
        return Ok(Default);
    }
    let Some(Bytes) = Storage::ReadBounded(&Directory.join("Window.json"), 1024)
        .ok()
        .flatten()
    else {
        return Ok(Default);
    };
    let Ok([X, Y, Width, Height]) = serde_json::from_slice::<[i32; 4]>(&Bytes) else {
        return Ok(Default);
    };
    if !(-100000..=100000).contains(&X)
        || !(-100000..=100000).contains(&Y)
        || !(505..=8192).contains(&Width)
        || !(367..=8192).contains(&Height)
    {
        return Ok(Default);
    }
    unsafe {
        let Probe = RECT {
            left: X,
            top: Y,
            right: X + D.Scale(Width),
            bottom: Y + D.Scale(Height),
        };
        let Monitor = MonitorFromRect(&Probe, MONITOR_DEFAULTTONULL);
        let mut Info: MONITORINFO = zeroed();
        Info.cbSize = size_of::<MONITORINFO>() as u32;
        if Monitor.is_null() || GetMonitorInfoW(Monitor, &mut Info) == 0 {
            return Ok(Default);
        }
        let mut Horizontal = 0;
        let mut Vertical = 0;
        let D = if GetDpiForMonitor(Monitor, MDT_EFFECTIVE_DPI, &mut Horizontal, &mut Vertical) == 0 {
            Dpi::New(Horizontal.max(96))?
        } else {
            D
        };
        let (W, H) = Size(Width.max(508), Height.max(370), D);
        Ok(Fit(
            Bounds {
                X,
                Y,
                Width: W,
                Height: H,
            },
            Info.rcWork,
        ))
    }
}

fn Fit(B: Bounds, Work: RECT) -> Bounds {
    let Width = B.Width.min(Work.right - Work.left);
    let Height = B.Height.min(Work.bottom - Work.top);
    Bounds {
        X: B.X.clamp(Work.left, Work.right - Width),
        Y: B.Y.clamp(Work.top, Work.bottom - Height),
        Width,
        Height,
    }
}

pub(super) fn Read(W: HWND) -> Option<Bounds> {
    unsafe {
        if IsZoomed(W) != 0 || IsIconic(W) != 0 || IsWindowVisible(W) == 0 {
            return None;
        }
        let mut Win = zeroed();
        let mut Client: RECT = zeroed();
        if GetWindowRect(W, &mut Win) == 0 || GetClientRect(W, &mut Client) == 0 {
            return None;
        }
        let D = GetDpiForWindow(W).max(96) as i32;
        let Logical = |Value: i32| (Value * 96 + D / 2) / D;
        Some(Bounds {
            X: Win.left,
            Y: Win.top,
            Width: Logical(Client.right),
            Height: Logical(Client.bottom),
        })
    }
}

pub(super) fn Save(Directory: &Path, Enabled: bool, Area: Option<Bounds>) -> Result<(), String> {
    let File = Directory.join("Window.json");
    if !Enabled {
        if File.is_file() {
            std::fs::remove_file(File).map_err(|_| "Could not remove saved window position.")?;
        }
    } else if let Some(B) = Area {
        Storage::AtomicWrite(
            &File,
            serde_json::json!([B.X, B.Y, B.Width, B.Height]).to_string().as_bytes(),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn MonitorAboveOrLeftAndSmallerScreens() {
        let Work = RECT {
            left: -1600,
            top: -260,
            right: 0,
            bottom: 600,
        };
        let B = Fit(
            Bounds {
                X: -560,
                Y: -500,
                Width: 880,
                Height: 950,
            },
            Work,
        );
        assert_eq!((B.X, B.Y, B.Width, B.Height), (-880, -260, 880, 860));
    }
}
