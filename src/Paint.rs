use crate::{Mark, Protocol::Player};
use qck_native_app::{
    Dpi, Palette,
    Theme::Color,
    Windows::{self, Brush, Font, Wide},
};
use std::{mem::zeroed, path::Path, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{RECT, SIZE},
    Graphics::Gdi::*,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub X: i32,
    pub Y: i32,
    pub W: i32,
    pub H: i32,
}
pub fn R(X: i32, Y: i32, W: i32, H: i32) -> Rect {
    Rect { X, Y, W, H }
}
impl Rect {
    pub fn End(self) -> i32 {
        self.X + self.W
    }
    pub fn Bottom(self) -> i32 {
        self.Y + self.H
    }
    pub fn Inset(self, K: i32) -> Rect {
        R(self.X + K, self.Y + K, self.W - 2 * K, self.H - 2 * K)
    }
    pub fn Clip(self, Other: Rect) -> Option<Rect> {
        let X = self.X.max(Other.X);
        let Y = self.Y.max(Other.Y);
        let W = self.End().min(Other.End()) - X;
        let H = self.Bottom().min(Other.Bottom()) - Y;
        (W > 0 && H > 0).then_some(R(X, Y, W, H))
    }
    pub fn Physical(self, D: Dpi) -> RECT {
        RECT {
            left: D.Scale(self.X),
            top: D.Scale(self.Y),
            right: D.Scale(self.End()),
            bottom: D.Scale(self.Bottom()),
        }
    }
}

pub fn C(Rgb: u32) -> Color {
    Color::Rgb((Rgb >> 16) as u8, (Rgb >> 8) as u8, Rgb as u8)
}
pub fn Mix(A: Color, B: Color, P: u32) -> Color {
    let Part = |X: u8, Y: u8| ((X as u32 * (100 - P) + Y as u32 * P) / 100) as u8;
    Color::Rgb(Part(A.R, B.R), Part(A.G, B.G), Part(A.B, B.B))
}

#[derive(Clone, Copy)]
pub enum Type {
    Tiny,
    Small,
    Strong,
    Body,
    Bold,
    Heading,
    Title,
    Number,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

pub struct Style {
    pub D: Dpi,
    pub P: Palette,
    Fonts: Vec<Font>,
    pub Surface: Brush,
}
impl Style {
    pub fn New(D: Dpi, P: Palette) -> Result<Self, String> {
        let Fonts = [
            (13, 600),
            (14, 400),
            (14, 600),
            (16, 400),
            (16, 600),
            (20, 600),
            (25, 700),
            (22, 600),
        ]
        .into_iter()
        .map(|(H, W)| Font::New(D, H, W))
        .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            D,
            P,
            Fonts,
            Surface: Brush::New(P.Surface)?,
        })
    }
    pub fn Font(&self, F: Type) -> HFONT {
        self.Fonts[F as usize].Handle()
    }
    pub fn Accent(&self, Dark: u32, Light: u32) -> Color {
        if self.P.HighContrast {
            self.P.Text
        } else if self.P.Dark {
            C(Dark)
        } else {
            C(Light)
        }
    }
    pub fn Good(&self) -> Color {
        self.Accent(0x69dbb1, 0x127456)
    }
    pub fn Warm(&self) -> Color {
        self.Accent(0xf6bf6a, 0x8f5314)
    }
    pub fn Line(&self) -> Color {
        if self.P.HighContrast {
            self.P.Border
        } else {
            Mix(self.P.Surface, self.P.Border, 52)
        }
    }
    pub fn Team(&self, I: usize) -> Color {
        let Light = [
            0xc33647, 0x1d64cc, 0x168647, 0x976700, 0x047c88, 0x64768c, 0xb92e80, 0x636977, 0x707783,
        ];
        let Dark = [
            0xff747f, 0x72a5ff, 0x61d99a, 0xf5cb59, 0x51d4e4, 0xe1e8ef, 0xf399de, 0x99a3b2, 0x8293a7,
        ];
        self.Accent(Dark[I], Light[I])
    }
    pub fn Fill(&self, A: Color, B: Color, P: u32) -> Color {
        if self.P.HighContrast {
            A
        } else {
            Mix(A, B, P)
        }
    }
}

/// A complete, immutable-after-layout backing store. Native button children
/// blit the same pixels as the parent, preserving accessible Win32 button names.
pub struct Layer {
    pub Dc: HDC,
    Bitmap: HBITMAP,
    Previous: HGDIOBJ,
    Pixels: *mut u8,
    pub Width: i32,
    pub Height: i32,
}
impl Layer {
    pub fn New(Width: i32, Height: i32) -> Result<Self, String> {
        if Width < 1 || Height < 1 || i64::from(Width) * i64::from(Height) > 48_000_000 {
            return Err("Invalid surface size.".into());
        }
        unsafe {
            let Dc = CreateCompatibleDC(null_mut());
            if Dc.is_null() {
                return Err("Could not create the drawing surface.".into());
            }
            let mut Info: BITMAPINFO = zeroed();
            Info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            Info.bmiHeader.biWidth = Width;
            Info.bmiHeader.biHeight = -Height;
            Info.bmiHeader.biPlanes = 1;
            Info.bmiHeader.biBitCount = 32;
            let mut Data = null_mut();
            let Bitmap = CreateDIBSection(Dc, &Info, DIB_RGB_COLORS, &mut Data, null_mut(), 0);
            if Bitmap.is_null() {
                DeleteDC(Dc);
                return Err("Could not allocate the drawing surface.".into());
            }
            let Previous = SelectObject(Dc, Bitmap);
            SetBkMode(Dc, TRANSPARENT as i32);
            SetStretchBltMode(Dc, COLORONCOLOR);
            Ok(Self {
                Dc,
                Bitmap,
                Previous,
                Pixels: Data.cast(),
                Width,
                Height,
            })
        }
    }
    pub fn Copy(&self, Target: HDC, Source: &RECT) {
        unsafe {
            BitBlt(
                Target,
                0,
                0,
                Source.right - Source.left,
                Source.bottom - Source.top,
                self.Dc,
                Source.left,
                Source.top,
                SRCCOPY,
            );
        }
    }
    pub fn Paint(&self, Target: HDC) {
        unsafe {
            BitBlt(Target, 0, 0, self.Width, self.Height, self.Dc, 0, 0, SRCCOPY);
        }
    }
    pub fn Capture(&self, File: &Path) -> Result<(), String> {
        use std::io::Write;
        unsafe {
            GdiFlush();
        }
        let Bytes = unsafe { std::slice::from_raw_parts(self.Pixels, (self.Width * self.Height * 4) as usize) };
        let mut F = std::fs::File::create(File).map_err(|_| "Could not create QA output.")?;
        F.write_all(&self.Width.to_le_bytes())
            .and_then(|_| F.write_all(&self.Height.to_le_bytes()))
            .and_then(|_| F.write_all(Bytes))
            .map_err(|_| "Could not save QA pixels.".into())
    }
}
impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.Dc, self.Previous);
            DeleteObject(self.Bitmap);
            DeleteDC(self.Dc);
        }
    }
}

pub struct Draw<'a> {
    pub Layer: &'a Layer,
    pub S: &'a Style,
}
impl Draw<'_> {
    pub fn Box(&self, B: Rect, Color: Color) {
        if B.W <= 0 || B.H <= 0 {
            return;
        }
        unsafe {
            Windows::Fill(self.Layer.Dc, &B.Physical(self.S.D), Color);
        }
    }
    pub fn Panel(&self, B: Rect, Color: Color, Edge: Color, Radius: i32) {
        if B.W <= 0 || B.H <= 0 {
            return;
        }
        let D = self.S.D;
        let T = B.Physical(D);
        let Dc = self.Layer.Dc;
        unsafe {
            let Brush = SelectObject(Dc, GetStockObject(DC_BRUSH));
            let Pen = SelectObject(Dc, GetStockObject(DC_PEN));
            SetDCBrushColor(Dc, Color.ColorRef());
            SetDCPenColor(Dc, Edge.ColorRef());
            RoundRect(
                Dc,
                T.left,
                T.top,
                T.right,
                T.bottom,
                D.Scale(Radius * 2),
                D.Scale(Radius * 2),
            );
            SelectObject(Dc, Pen);
            SelectObject(Dc, Brush);
        }
    }
    pub fn Dot(&self, X: i32, Y: i32, Size: i32, Color: Color) {
        self.Panel(R(X, Y, Size, Size), Color, Color, Size / 2);
    }
    pub fn Measure(&self, T: &str, F: Type) -> i32 {
        let Wide = Wide(T);
        let Dc = self.Layer.Dc;
        unsafe {
            let Old = SelectObject(Dc, self.S.Font(F));
            let mut Size: SIZE = zeroed();
            GetTextExtentPoint32W(Dc, Wide.as_ptr(), (Wide.len() - 1) as i32, &mut Size);
            SelectObject(Dc, Old);
            (Size.cx * 96 + self.S.D.Value() as i32 - 1) / self.S.D.Value() as i32
        }
    }
    pub fn PlayerName(&self, Area: Rect, Name: &str, Font: Type, Normal: Color, Align: Align, Flagged: bool) {
        if !Flagged || self.S.P.HighContrast {
            self.Text(Area, Name, Font, Normal, Align);
            return;
        }
        // A small dark backing keeps bright yellow readable in the light theme.
        if !self.S.P.Dark {
            let W = self.Measure(Name, Font).min(Area.W);
            let H = Area.H.min(match Font {
                Type::Title => 34,
                Type::Heading => 29,
                _ => 22,
            });
            let X = match Align {
                Align::Start => Area.X,
                Align::Center => Area.X + (Area.W - W) / 2,
                Align::End => Area.End() - W,
            };
            let Back = C(0x403817);
            self.Panel(R(X - 3, Area.Y + (Area.H - H) / 2, W + 6, H), Back, Back, 4);
        }
        self.Text(Area, Name, Font, C(0xffff55), Align);
    }
    pub fn Text(&self, Area: Rect, T: &str, F: Type, Color: Color, Position: Align) {
        if Area.W <= 0 || Area.H <= 0 || T.is_empty() {
            return;
        }
        let Dc = self.Layer.Dc;
        let Wide = Wide(T);
        let mut Clip = Area.Physical(self.S.D);
        let Flags = DT_SINGLELINE
            | DT_NOPREFIX
            | DT_END_ELLIPSIS
            | DT_VCENTER
            | match Position {
                Align::Center => DT_CENTER,
                Align::End => DT_RIGHT,
                Align::Start => DT_LEFT,
            };
        unsafe {
            let Previous = SelectObject(Dc, self.S.Font(F));
            SetTextColor(Dc, Color.ColorRef());
            DrawTextW(Dc, Wide.as_ptr(), (Wide.len() - 1) as i32, &mut Clip, Flags);
            SelectObject(Dc, Previous);
        }
    }
    pub fn Clip(&self, Area: Rect) -> i32 {
        let Rc = Area.Physical(self.S.D);
        unsafe {
            let Saved = SaveDC(self.Layer.Dc);
            IntersectClipRect(self.Layer.Dc, Rc.left, Rc.top, Rc.right, Rc.bottom);
            Saved
        }
    }
    pub fn Restore(&self, Id: i32) {
        unsafe {
            RestoreDC(self.Layer.Dc, Id);
        }
    }
    pub fn Bed(&self, X: i32, Y: i32, Scale: i32) {
        for (J, Row) in Mark::BED.iter().enumerate() {
            for (I, Code) in Row.bytes().enumerate() {
                if Code != b'.' {
                    self.Box(
                        R(X + I as i32 * Scale, Y + J as i32 * Scale, Scale, Scale),
                        C(Mark::INK[(Code - b'0') as usize]),
                    );
                }
            }
        }
    }
    pub fn Face(&self, Area: Rect, P: &Player, Demo: bool) {
        let Face = P
            .Head
            .unwrap_or_else(|| if Demo { Avatar(&P.Name) } else { Fallback() });
        let Colors = if !P.Present || P.Eliminated {
            Face.map(|Rgb| {
                let V = Mix(C(Rgb), self.S.P.Surface, 53);
                (V.R as u32) << 16 | (V.G as u32) << 8 | V.B as u32
            })
        } else {
            Face
        };
        let To = Area.Physical(self.S.D);
        unsafe {
            let mut Info: BITMAPINFO = zeroed();
            Info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            Info.bmiHeader.biWidth = 8;
            Info.bmiHeader.biHeight = -8;
            Info.bmiHeader.biPlanes = 1;
            Info.bmiHeader.biBitCount = 32;
            StretchDIBits(
                self.Layer.Dc,
                To.left,
                To.top,
                To.right - To.left,
                To.bottom - To.top,
                0,
                0,
                8,
                8,
                Colors.as_ptr().cast(),
                &Info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
    pub fn Icon(&self, Code: Icon, X: i32, Y: i32, Size: i32, Ink: Color) {
        let Pattern = Code.Pattern();
        let D = self.S.D;
        let L = D.Scale(X);
        let T = D.Scale(Y);
        let Side = D.Scale(Size);
        for (J, Line) in Pattern.iter().enumerate() {
            let Top = T + (J as i32 * Side + 6) / 12;
            for I in 0..12 {
                if (Line & (1 << (11 - I))) != 0 {
                    let Rect = RECT {
                        left: L + (I * Side + 6) / 12,
                        top: Top,
                        right: L + ((I + 1) * Side + 6) / 12,
                        bottom: T + ((J as i32 + 1) * Side + 6) / 12,
                    };
                    unsafe {
                        Windows::Fill(self.Layer.Dc, &Rect, Ink);
                    }
                }
            }
        }
    }
    pub fn Focus(&self, A: Rect) {
        let Rc = A.Inset(2).Physical(self.S.D);
        unsafe {
            SetDCBrushColor(self.Layer.Dc, self.S.P.Focus.ColorRef());
            FrameRect(self.Layer.Dc, &Rc, GetStockObject(DC_BRUSH));
        }
    }
}

fn Fallback() -> [u32; 64] {
    let Map = [
        "01111110", "12222221", "12322321", "12222221", "11222211", "01222210", "00111100", "00000000",
    ];
    std::array::from_fn(|I| {
        [0x37414f, 0x56677d, 0x8fa2b9, 0x25303e][(Map[I / 8].as_bytes()[I % 8] - b'0') as usize]
    })
}

pub(crate) fn Avatar(Name: &str) -> [u32; 64] {
    let Seed = Name.bytes().fold(0x3e01u32, |N, B| N.wrapping_mul(33) ^ u32::from(B));
    let Palettes = [
        [0x302242, 0x673968, 0xdc7392, 0xffceae, 0x6ed4e1],
        [0x28354e, 0x367e9b, 0x70d7de, 0xffd0a3, 0x7154ad],
        [0x42202b, 0x8b3a31, 0xe48946, 0xf7b78c, 0x449384],
        [0x2c2452, 0x564394, 0x9484fb, 0xe0f1ff, 0x8792ff],
        [0x243d38, 0x387764, 0x71c58e, 0xe3b287, 0x4f9178],
        [0x372c37, 0x665456, 0x95837c, 0xb87555, 0x464868],
        [0x5e3630, 0xe09c49, 0xf8da75, 0xffd8af, 0x588dc2],
        [0x343951, 0x7c91b3, 0xcfdbea, 0xeed6c5, 0x5965b4],
        [0x1b1d2c, 0x303346, 0x585c79, 0xab6b4d, 0x64bfca],
        [0x643358, 0xd45a87, 0xff9fb9, 0xffdbc7, 0xab538f],
    ];
    let P = Palettes[Seed as usize % Palettes.len()];
    let Pattern = match (Seed >> 8) % 6 {
        0 => [
            "00111100", "01222210", "12212221", "11331221", "15433451", "13333331", "13300331", "03333330",
        ],
        1 => [
            "11111111", "12211221", "22221112", "32133323", "35433453", "33333333", "33322333", "23333332",
        ],
        2 => [
            "21000012", "12222221", "22211222", "22555522", "20522502", "23300332", "23333332", "12333321",
        ],
        3 => [
            "00011000", "01122110", "12222221", "10333301", "10544501", "00333300", "01111110", "00011000",
        ],
        4 => [
            "21211212", "12222221", "11111111", "01333310", "15433451", "13333331", "23311332", "12333321",
        ],
        _ => [
            "01222210", "12211221", "21133222", "21333312", "25433452", "23333332", "23300332", "12333321",
        ],
    };
    std::array::from_fn(|I| {
        [P[0], P[1], P[2], P[3], P[4], 0xfbf5ee][(Pattern[I / 8].as_bytes()[I % 8] - b'0') as usize]
    })
}

#[derive(Clone, Copy)]
pub enum Icon {
    Team,
    Person,
    Bookmark,
    Bookmarked,
    Grid,
    Gear,
    Copy,
    Close,
    Left,
    Right,
    Search,
    Key,
    Swords,
    Star,
    Trophy,
    Heart,
    Chart,
    Target,
    Flag,
    Cube,
    Down,
    Up,
    Bolt,
    Trash,
    Shield,
}
impl Icon {
    fn Pattern(self) -> [u16; 12] {
        match self {
            Self::Team => [0, 0x38c, 0x7de, 0x7de, 0x38c, 0, 0x38e, 0x7df, 0xfef, 0xfef, 0, 0],
            Self::Person => [0, 0x0f0, 0x1f8, 0x1f8, 0x1f8, 0x0f0, 0, 0x1f8, 0x3fc, 0x7fe, 0x7fe, 0],
            Self::Bookmark => [
                0, 0x3fc, 0x3fc, 0x30c, 0x30c, 0x30c, 0x30c, 0x36c, 0x3fc, 0x39c, 0x30c, 0,
            ],
            Self::Bookmarked => [
                0, 0x3fc, 0x3fc, 0x3fc, 0x3fc, 0x3fc, 0x3fc, 0x3fc, 0x3fc, 0x39c, 0x30c, 0,
            ],
            Self::Grid => [0, 0x79e, 0x79e, 0x79e, 0x79e, 0, 0, 0x79e, 0x79e, 0x79e, 0x79e, 0],
            Self::Gear => [
                0x0f0, 0x6f6, 0x7fe, 0x39c, 0x71e, 0xf0f, 0xf0f, 0x71e, 0x39c, 0x7fe, 0x6f6, 0x0f0,
            ],
            Self::Copy => [
                0x3fe, 0x202, 0x202, 0xfe2, 0x822, 0x822, 0x822, 0x82e, 0x820, 0x820, 0xfe0, 0,
            ],
            Self::Close => [0, 0, 0x204, 0x108, 0x090, 0x060, 0x060, 0x090, 0x108, 0x204, 0, 0],
            Self::Left => [
                0, 0x018, 0x030, 0x060, 0x0c0, 0x180, 0x180, 0x0c0, 0x060, 0x030, 0x018, 0,
            ],
            Self::Right => [
                0, 0x180, 0x0c0, 0x060, 0x030, 0x018, 0x018, 0x030, 0x060, 0x0c0, 0x180, 0,
            ],
            Self::Search => [
                0x1e0, 0x210, 0x408, 0x408, 0x408, 0x408, 0x210, 0x1f0, 0x018, 0x00c, 0x006, 0,
            ],
            Self::Key => [
                0x01e, 0x021, 0x025, 0x021, 0x063, 0x0fe, 0x1c0, 0x380, 0x7c0, 0xe00, 0xf00, 0xc00,
            ],
            Self::Swords => [
                0xc03, 0xe07, 0x70e, 0x39c, 0x1f8, 0x0f0, 0x0f0, 0x5fa, 0x39c, 0x79e, 0xe67, 0x801,
            ],
            Self::Star => [
                0x060, 0x060, 0x0f0, 0x0f0, 0xfff, 0x7fe, 0x3fc, 0x1f8, 0x3fc, 0x39c, 0x30c, 0,
            ],
            Self::Trophy => [
                0x3fc, 0xfff, 0xbfd, 0xafd, 0x5fa, 0x3fc, 0x0f0, 0x060, 0x060, 0x0f0, 0x1f8, 0,
            ],
            Self::Heart => [
                0, 0x38e, 0x7df, 0xfff, 0xfff, 0xfff, 0x7fe, 0x3fc, 0x1f8, 0x0f0, 0x060, 0,
            ],
            Self::Chart => [0, 0, 0x006, 0x006, 0x006, 0x066, 0x066, 0x666, 0x666, 0x666, 0x666, 0],
            Self::Target => [
                0x0f0, 0x30c, 0x402, 0x49a, 0x909, 0x969, 0x969, 0x909, 0x49a, 0x402, 0x30c, 0x0f0,
            ],
            Self::Flag => [
                0xc00, 0xfe0, 0xffe, 0xffe, 0xffe, 0xc1e, 0xc00, 0xc00, 0xc00, 0xc00, 0xc00, 0,
            ],
            Self::Cube => [
                0, 0x060, 0x198, 0x606, 0x606, 0x79e, 0x666, 0x666, 0x666, 0x198, 0x060, 0,
            ],
            Self::Down => [0, 0, 0, 0x402, 0x606, 0x30c, 0x198, 0x0f0, 0x060, 0, 0, 0],
            Self::Up => [0, 0, 0, 0x060, 0x0f0, 0x198, 0x30c, 0x606, 0x402, 0, 0, 0],
            Self::Bolt => [
                0x018, 0x030, 0x070, 0x0e0, 0x1c0, 0x3fc, 0x3fc, 0x038, 0x070, 0x0e0, 0x0c0, 0x180,
            ],
            Self::Trash => [
                0x0f0, 0, 0x7fe, 0x204, 0x294, 0x294, 0x294, 0x294, 0x204, 0x204, 0x3fc, 0,
            ],
            Self::Shield => [
                0, 0x060, 0x198, 0x606, 0x402, 0x402, 0x402, 0x204, 0x204, 0x108, 0x090, 0x060,
            ],
        }
    }
}
