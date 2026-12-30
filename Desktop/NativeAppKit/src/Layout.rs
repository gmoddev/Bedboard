#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Dpi(u32);
impl Dpi {
    pub fn New(Value: u32) -> Result<Self, String> {
        (48..=768)
            .contains(&Value)
            .then_some(Self(Value))
            .ok_or("DPI is outside the supported range.".into())
    }
    pub fn Value(self) -> u32 {
        self.0
    }
    pub fn Scale(self, Logical: i32) -> i32 {
        let Value = i64::from(Logical) * i64::from(self.0);
        ((Value + if Value >= 0 { 48 } else { -48 }) / 96).clamp(i32::MIN as i64, i32::MAX as i64) as i32
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    pub Margin: i32,
    pub Gap: i32,
}
impl Default for Metrics {
    fn default() -> Self {
        Self { Margin: 16, Gap: 8 }
    }
}
#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn ScalesAtCommonWindowsSizes() {
        for (Value, Expected) in [(96, 32), (120, 40), (144, 48), (192, 64)] {
            assert_eq!(Dpi::New(Value).unwrap().Scale(32), Expected);
        }
        assert!(Dpi::New(0).is_err());
    }
}
