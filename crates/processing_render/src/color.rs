use bevy::color::{Color, Hsla, Hsva, Hwba, Laba, Lcha, LinearRgba, Oklaba, Oklcha, Srgba, Xyza};
use bevy::prelude::Component;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ColorSpace {
    Srgb = 0,
    Linear = 1,
    Hsl = 2,
    Hsv = 3,
    Hwb = 4,
    Oklab = 5,
    Oklch = 6,
    Lab = 7,
    Lch = 8,
    Xyz = 9,
}

impl ColorSpace {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Srgb),
            1 => Some(Self::Linear),
            2 => Some(Self::Hsl),
            3 => Some(Self::Hsv),
            4 => Some(Self::Hwb),
            5 => Some(Self::Oklab),
            6 => Some(Self::Oklch),
            7 => Some(Self::Lab),
            8 => Some(Self::Lch),
            9 => Some(Self::Xyz),
            _ => None,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        use processing_core::constants as consts;
        match () {
            _ if s.eq_ignore_ascii_case(consts::SRGB) => Some(Self::Srgb),
            _ if s.eq_ignore_ascii_case(consts::LINEAR) => Some(Self::Linear),
            _ if s.eq_ignore_ascii_case(consts::HSL) => Some(Self::Hsl),
            _ if s.eq_ignore_ascii_case(consts::HSV) => Some(Self::Hsv),
            _ if s.eq_ignore_ascii_case(consts::HWB) => Some(Self::Hwb),
            _ if s.eq_ignore_ascii_case(consts::OKLAB) => Some(Self::Oklab),
            _ if s.eq_ignore_ascii_case(consts::OKLCH) => Some(Self::Oklch),
            _ if s.eq_ignore_ascii_case(consts::LAB) => Some(Self::Lab),
            _ if s.eq_ignore_ascii_case(consts::LCH) => Some(Self::Lch),
            _ if s.eq_ignore_ascii_case(consts::XYZ) => Some(Self::Xyz),
            _ => None,
        }
    }

    pub fn default_maxes(&self) -> [f32; 4] {
        match self {
            Self::Srgb | Self::Linear | Self::Oklab | Self::Xyz => [1.0, 1.0, 1.0, 1.0],
            Self::Hsl | Self::Hsv | Self::Hwb => [360.0, 1.0, 1.0, 1.0],
            Self::Oklch => [1.0, 1.0, 360.0, 1.0],
            Self::Lab => [100.0, 1.0, 1.0, 1.0],
            Self::Lch => [100.0, 1.0, 360.0, 1.0],
        }
    }

    /// The range a whole number is read on when `color_mode` set none.
    pub fn int_maxes(&self) -> [f32; 4] {
        match self {
            Self::Srgb | Self::Linear => [255.0, 255.0, 255.0, 255.0],
            Self::Hsl | Self::Hsv | Self::Hwb => [360.0, 100.0, 100.0, 255.0],
            Self::Oklch | Self::Lch => [100.0, 100.0, 360.0, 255.0],
            Self::Oklab | Self::Lab | Self::Xyz => [100.0, 100.0, 100.0, 255.0],
        }
    }

    pub fn color(self, c1: f32, c2: f32, c3: f32, alpha: f32) -> Color {
        match self {
            Self::Srgb => Color::Srgba(Srgba::new(c1, c2, c3, alpha)),
            Self::Linear => Color::LinearRgba(LinearRgba::new(c1, c2, c3, alpha)),
            Self::Hsl => Color::Hsla(Hsla::new(c1, c2, c3, alpha)),
            Self::Hsv => Color::Hsva(Hsva::new(c1, c2, c3, alpha)),
            Self::Hwb => Color::Hwba(Hwba::new(c1, c2, c3, alpha)),
            Self::Oklab => Color::Oklaba(Oklaba::new(c1, c2, c3, alpha)),
            Self::Oklch => Color::Oklcha(Oklcha::new(c1, c2, c3, alpha)),
            Self::Lab => Color::Laba(Laba::new(c1, c2, c3, alpha)),
            Self::Lch => Color::Lcha(Lcha::new(c1, c2, c3, alpha)),
            Self::Xyz => Color::Xyza(Xyza::new(c1, c2, c3, alpha)),
        }
    }

    /// The channel whose range a single gray value is read on.
    pub fn gray_channel(self) -> usize {
        match self {
            Self::Hsl | Self::Hsv => 2,
            Self::Hwb => 1,
            _ => 0,
        }
    }

    pub fn gray(self, v: f32, alpha: f32) -> Color {
        match self {
            Self::Srgb | Self::Linear | Self::Xyz => self.color(v, v, v, alpha),
            Self::Hsl | Self::Hsv => self.color(0.0, 0.0, v, alpha),
            Self::Hwb => self.color(0.0, v, 1.0 - v, alpha),
            Self::Oklab | Self::Lab => self.color(v, 0.0, 0.0, alpha),
            Self::Oklch | Self::Lch => self.color(v, 0.0, 0.0, alpha),
        }
    }
}

#[derive(Debug, Clone, Copy, Component)]
pub struct ColorMode {
    pub space: ColorSpace,
    /// A channel's range, or `None` to read it on the default ranges.
    pub max: [Option<f32>; 4],
}

impl Default for ColorMode {
    fn default() -> Self {
        Self::with_defaults(ColorSpace::Srgb)
    }
}

impl ColorMode {
    pub fn new(space: ColorSpace, max1: f32, max2: f32, max3: f32, max_alpha: f32) -> Self {
        Self {
            space,
            max: [max1, max2, max3, max_alpha].map(Some),
        }
    }

    pub fn with_defaults(space: ColorSpace) -> Self {
        Self {
            space,
            max: [None; 4],
        }
    }

    pub fn with_uniform_max(space: ColorSpace, max: f32) -> Self {
        Self::new(space, max, max, max, max)
    }

    /// The range a channel is read back on.
    pub fn range(&self, ch: usize) -> f32 {
        self.max[ch].unwrap_or(self.space.default_maxes()[ch])
    }

    /// A fractional number as the channel's stored value.
    pub fn scale(&self, value: f32, ch: usize) -> f32 {
        self.stored(value, ch, self.space.default_maxes()[ch])
    }

    /// A whole number as the channel's stored value.
    pub fn scale_int(&self, value: f32, ch: usize) -> f32 {
        self.stored(value, ch, self.space.int_maxes()[ch])
    }

    fn stored(&self, value: f32, ch: usize, default_range: f32) -> f32 {
        let native = self.space.default_maxes()[ch];
        let scaled = value / self.max[ch].unwrap_or(default_range) * native;
        if ch == 3 {
            scaled.clamp(0.0, native)
        } else {
            scaled
        }
    }

    pub fn validate(&self) -> crate::error::Result<()> {
        match self
            .max
            .iter()
            .flatten()
            .find(|m| !(m.is_finite() && **m > 0.0))
        {
            Some(max) => Err(crate::error::ProcessingError::InvalidArgument(format!(
                "a color range must be above zero, got {max}"
            ))),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_stays_in_range() {
        let mode = ColorMode::with_uniform_max(ColorSpace::Srgb, 255.0);
        assert_eq!(mode.scale(-25.5, 3), 0.0);
        assert_eq!(mode.scale(510.0, 3), 1.0);
        assert_eq!(mode.scale(510.0, 0), 2.0);
    }

    #[test]
    fn without_a_range_whole_numbers_are_8_bit_and_fractions_are_stored() {
        let mode = ColorMode::default();
        assert_eq!(mode.scale_int(255.0, 0), 1.0);
        assert_eq!(mode.scale(0.5, 0), 0.5);
        assert_eq!(mode.scale(255.0, 0), 255.0);
    }

    #[test]
    fn with_a_range_every_number_is_on_it() {
        let mode = ColorMode::with_uniform_max(ColorSpace::Srgb, 100.0);
        assert_eq!(mode.scale_int(50.0, 0), 0.5);
        assert_eq!(mode.scale(50.0, 0), 0.5);
    }

    #[test]
    fn a_range_is_per_channel() {
        let mut mode = ColorMode::new(ColorSpace::Hsv, 100.0, 100.0, 100.0, 1.0);
        mode.max[3] = None;
        assert_eq!(mode.scale_int(50.0, 0), 180.0);
        assert_eq!(mode.scale(50.0, 1), 0.5);
        assert_eq!(mode.scale_int(255.0, 3), 1.0);
        assert_eq!(mode.scale(0.5, 3), 0.5);
        assert_eq!(mode.range(0), 100.0);
        assert_eq!(mode.range(3), 1.0);
    }

    #[test]
    fn whole_hues_are_degrees_without_a_range() {
        let mode = ColorMode::with_defaults(ColorSpace::Hsv);
        assert_eq!(mode.scale_int(180.0, 0), 180.0);
        assert_eq!(mode.scale_int(50.0, 1), 0.5);
    }

    #[test]
    fn a_range_must_be_above_zero() {
        assert!(
            ColorMode::with_uniform_max(ColorSpace::Srgb, 0.0)
                .validate()
                .is_err()
        );
        assert!(
            ColorMode::with_uniform_max(ColorSpace::Srgb, f32::NAN)
                .validate()
                .is_err()
        );
        assert!(ColorMode::default().validate().is_ok());
    }

    #[test]
    fn test_srgb_color() {
        let c = ColorSpace::Srgb.color(1.0, 0.0, 0.0, 1.0);
        let s: Srgba = c.into();
        assert!((s.red - 1.0).abs() < 1e-6);
        assert!(s.green.abs() < 1e-6);
    }

    #[test]
    fn test_hsl_color() {
        let c = ColorSpace::Hsl.color(180.0, 0.5, 0.5, 1.0);
        let h: Hsla = c.into();
        assert!((h.hue - 180.0).abs() < 0.5);
        assert!((h.saturation - 0.5).abs() < 0.01);
        assert!((h.lightness - 0.5).abs() < 0.01);
    }

    #[test]
    fn test_hsv_red() {
        let c = ColorSpace::Hsv.color(0.0, 1.0, 1.0, 1.0);
        let s: Srgba = c.into();
        assert!((s.red - 1.0).abs() < 0.01);
        assert!(s.green < 0.01);
    }

    #[test]
    fn test_gray_srgb() {
        let c = ColorSpace::Srgb.gray(0.5, 1.0);
        let s: Srgba = c.into();
        assert!((s.red - 0.5).abs() < 0.01);
        assert!((s.green - 0.5).abs() < 0.01);
        assert!((s.blue - 0.5).abs() < 0.01);
    }

    #[test]
    fn test_gray_hsl() {
        let c = ColorSpace::Hsl.gray(0.5, 1.0);
        let s: Srgba = c.into();
        assert!((s.red - 0.5).abs() < 0.05);
        assert!((s.green - 0.5).abs() < 0.05);
    }

    #[test]
    fn gray_is_gray_in_every_hue_space() {
        for space in [ColorSpace::Hsl, ColorSpace::Hsv, ColorSpace::Hwb] {
            let mode = ColorMode::with_uniform_max(space, 100.0);
            let v = mode.scale(50.0, space.gray_channel());
            let s: Srgba = space.gray(v, 1.0).into();
            for channel in [s.red, s.green, s.blue] {
                assert!((channel - 0.5).abs() < 0.01, "{space:?} gave {s:?}");
            }
            let white: Srgba = space.gray(1.0, 1.0).into();
            assert!(white.red > 0.99, "{space:?} gave {white:?}");
        }
    }

    #[test]
    fn test_scale_identity() {
        let mode = ColorMode::default();
        assert!((mode.scale(0.5, 0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn test_scale_255() {
        let mode = ColorMode::with_uniform_max(ColorSpace::Srgb, 255.0);
        assert!((mode.scale(255.0, 0) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn test_scale_hsl_percent() {
        let mode = ColorMode::new(ColorSpace::Hsl, 360.0, 100.0, 100.0, 1.0);
        assert!((mode.scale(180.0, 0) - 180.0).abs() < 0.01);
        assert!((mode.scale(50.0, 1) - 0.5).abs() < 1e-4);
        assert!((mode.scale(50.0, 2) - 0.5).abs() < 1e-4);
    }
}

/// The sRGB color of a pixel read back, snapped to 8-bit when within a quarter step.
pub fn pixel_to_srgba(pixel: LinearRgba) -> Srgba {
    fn snap(channel: f32) -> f32 {
        let step = (channel * 255.0).round();
        if (0.0..=255.0).contains(&step) && (channel * 255.0 - step).abs() < 0.25 {
            step / 255.0
        } else {
            channel
        }
    }
    let srgba = Srgba::from(pixel);
    Srgba::new(
        snap(srgba.red),
        snap(srgba.green),
        snap(srgba.blue),
        snap(srgba.alpha),
    )
}

#[cfg(test)]
mod pixel_tests {
    use super::*;

    #[test]
    fn eight_bit_colors_survive_a_half_float_canvas() {
        for byte in 0..=255u8 {
            let want = byte as f32 / 255.0;
            let linear = LinearRgba::from(Srgba::new(want, want, want, 1.0));
            // what an Rgba16Float target keeps of the channel
            let stored = half::f16::from_f32(linear.red).to_f32();
            let read = pixel_to_srgba(LinearRgba::new(stored, stored, stored, 1.0));
            assert_eq!(read.red, want, "byte {byte}");
        }
    }

    #[test]
    fn values_between_steps_are_kept() {
        let srgba = Srgba::new(0.3, 2.5, -0.1, 1.0);
        let read = pixel_to_srgba(LinearRgba::from(srgba));
        assert!((read.red - 0.3).abs() < 1e-5);
        assert!((read.green - 2.5).abs() < 1e-4);
        assert!(read.blue < 0.0);
    }
}
