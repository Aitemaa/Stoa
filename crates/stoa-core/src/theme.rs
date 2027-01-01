#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn hex(rgb: u32) -> Self {
        Self {
            r: (rgb >> 16) as u8,
            g: (rgb >> 8) as u8,
            b: rgb as u8,
            a: 255,
        }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    pub const fn to_colorref(self) -> u32 {
        self.r as u32 | (self.g as u32) << 8 | (self.b as u32) << 16
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: Rgba,
    pub panel: Rgba,
    pub surface: Rgba,
    pub surface_2: Rgba,
    pub line: Rgba,
    pub line_strong: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub faint: Rgba,
    pub lit: Rgba,
    pub on_lit: Rgba,
    pub red: Rgba,
    pub red_text: Rgba,
    pub scrim: Rgba,
    pub shadow: Rgba,
}

impl Palette {
    pub const DARK: Self = Self {
        bg: Rgba::hex(0x141414),
        panel: Rgba::hex(0x1B1B1B),
        surface: Rgba::hex(0x222222),
        surface_2: Rgba::hex(0x2B2B2B),
        line: Rgba::hex(0x2B2B2B),
        line_strong: Rgba::hex(0x3D3D3D),
        text: Rgba::hex(0xF2F1EE),
        muted: Rgba::hex(0x8F8E89),
        faint: Rgba::hex(0x5C5B57),
        lit: Rgba::hex(0xF2F1EE),
        on_lit: Rgba::hex(0x141414),
        red: Rgba::hex(0xE8262D),
        red_text: Rgba::hex(0xFF4D53),
        scrim: Rgba::hex(0x000000).with_alpha(153),
        shadow: Rgba::hex(0x000000).with_alpha(160),
    };

    pub const LIGHT: Self = Self {
        bg: Rgba::hex(0xEFEEE9),
        panel: Rgba::hex(0xF8F7F4),
        surface: Rgba::hex(0xE4E3DE),
        surface_2: Rgba::hex(0xD9D8D2),
        line: Rgba::hex(0xD8D6CF),
        line_strong: Rgba::hex(0xBDBBB4),
        text: Rgba::hex(0x191919),
        muted: Rgba::hex(0x696863),
        faint: Rgba::hex(0xA3A19A),
        lit: Rgba::hex(0x1E1E1E),
        on_lit: Rgba::hex(0xF4F3EF),
        red: Rgba::hex(0xE8262D),
        red_text: Rgba::hex(0xC2161C),
        scrim: Rgba::hex(0x141414).with_alpha(89),
        shadow: Rgba::hex(0x000000).with_alpha(64),
    };

    pub const fn of(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::DARK,
            ThemeMode::Light => Self::LIGHT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_wants_blue_first() {
        assert_eq!(Palette::DARK.red.to_colorref(), 0x002D_26E8);
    }
}
