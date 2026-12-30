#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Color {
    pub R: u8,
    pub G: u8,
    pub B: u8,
}
impl Color {
    pub const fn Rgb(R: u8, G: u8, B: u8) -> Self {
        Self { R, G, B }
    }
    pub const fn ColorRef(self) -> u32 {
        self.R as u32 | ((self.G as u32) << 8) | ((self.B as u32) << 16)
    }
    pub fn Contrast(self, Other: Self) -> f64 {
        let Luma = |C: Self| {
            let Linear = |V: u8| {
                let S = V as f64 / 255.0;
                if S <= 0.04045 {
                    S / 12.92
                } else {
                    ((S + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * Linear(C.R) + 0.7152 * Linear(C.G) + 0.0722 * Linear(C.B)
        };
        let (A, B) = (Luma(self), Luma(Other));
        (A.max(B) + 0.05) / (A.min(B) + 0.05)
    }
    pub fn FromColorRef(Value: u32) -> Self {
        Self::Rgb(Value as u8, (Value >> 8) as u8, (Value >> 16) as u8)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ButtonRole {
    Neutral,
    Primary,
    Destructive,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Palette {
    pub Background: Color,
    pub Surface: Color,
    pub Text: Color,
    pub Muted: Color,
    pub Border: Color,
    pub Primary: Color,
    pub OnPrimary: Color,
    pub Danger: Color,
    pub OnDanger: Color,
    pub Selection: Color,
    pub SelectionText: Color,
    pub Focus: Color,
    pub Dark: bool,
    pub HighContrast: bool,
}
impl Palette {
    pub fn Standard(Dark: bool) -> Self {
        use Color as C;
        Self {
            Background: if Dark {
                C::Rgb(19, 22, 25)
            } else {
                C::Rgb(245, 247, 250)
            },
            Surface: if Dark {
                C::Rgb(30, 34, 39)
            } else {
                C::Rgb(255, 255, 255)
            },
            Text: if Dark {
                C::Rgb(233, 237, 242)
            } else {
                C::Rgb(31, 39, 49)
            },
            Muted: if Dark {
                C::Rgb(155, 165, 176)
            } else {
                C::Rgb(95, 108, 121)
            },
            Border: if Dark {
                C::Rgb(78, 88, 100)
            } else {
                C::Rgb(180, 190, 201)
            },
            Primary: C::Rgb(38, 99, 171),
            OnPrimary: C::Rgb(255, 255, 255),
            Danger: C::Rgb(153, 61, 77),
            OnDanger: C::Rgb(255, 255, 255),
            Selection: if Dark {
                C::Rgb(36, 57, 76)
            } else {
                C::Rgb(220, 236, 251)
            },
            SelectionText: if Dark {
                C::Rgb(233, 237, 242)
            } else {
                C::Rgb(31, 39, 49)
            },
            Focus: if Dark {
                C::Rgb(108, 183, 255)
            } else {
                C::Rgb(17, 103, 181)
            },
            Dark,
            HighContrast: false,
        }
    }
    pub fn Button(self, Role: ButtonRole, Disabled: bool) -> (Color, Color) {
        if Disabled {
            return (self.Surface, self.Muted);
        }
        if self.HighContrast {
            return (self.Selection, self.SelectionText);
        }
        match Role {
            ButtonRole::Neutral => (self.Surface, self.Text),
            ButtonRole::Primary => (self.Primary, self.OnPrimary),
            ButtonRole::Destructive => (self.Danger, self.OnDanger),
        }
    }
}
#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn TextAndActionsMeetNormalTextContrast() {
        for Dark in [true, false] {
            let P = Palette::Standard(Dark);
            for (A, B) in [
                (P.Text, P.Background),
                (P.Muted, P.Background),
                (P.Text, P.Surface),
                (P.SelectionText, P.Selection),
            ] {
                assert!(A.Contrast(B) >= 4.5);
            }
            for Role in [ButtonRole::Neutral, ButtonRole::Primary, ButtonRole::Destructive] {
                let (A, B) = P.Button(Role, false);
                assert!(A.Contrast(B) >= 4.5);
            }
        }
        assert_eq!(Color::Rgb(1, 2, 3).ColorRef(), 0x030201);
    }
}
