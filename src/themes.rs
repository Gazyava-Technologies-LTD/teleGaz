//! Одна таблица отвечает за палитру окна, цвет динамика в заголовке
//! и наборы значков Windows. Её читают и приложение, и build.rs.
//! В настройках сохраняем имя, поэтому строки можно переставлять.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Colors {
    pub name: &'static str,
    pub bg: u32,
    pub panel: u32,
    pub chrome: u32,
    pub line: u32,
    pub select: u32,
    pub accent: u32,
}

impl Colors {
    /// Смешение в sRGB, достаточное для небольших оттенков фона и рамок.
    pub fn tint(self, percent: u32) -> u32 {
        let w = percent.min(100);
        let channel = |shift: u32| {
            let from = (self.bg >> shift) & 255;
            let to = (self.accent >> shift) & 255;
            ((from * (100 - w) + to * w) / 100) << shift
        };
        channel(16) | channel(8) | channel(0)
    }

    /// Геометрия всех вариантов одна и та же. Два пути динамика
    /// используют одинаковый цвет, поэтому заменяем оба одновременно.
    pub fn svg(self) -> String {
        let mut svg = include_str!("../assets/teleGaz.svg").to_string();
        for (src, color) in [
            ("#ff936d", self.accent),
            ("#392321", self.tint(18)),
            ("#1b1519", self.bg),
            ("#301f20", self.tint(10)),
            ("#784537", self.tint(43)),
        ] {
            svg = svg.replace(src, &format!("#{color:06x}"));
        }
        svg
    }
}

macro_rules! theme {
    ($name:literal, $bg:literal, $panel:literal, $chrome:literal, $line:literal, $select:literal, $accent:literal) => {
        Colors {
            name: $name,
            bg: $bg,
            panel: $panel,
            chrome: $chrome,
            line: $line,
            select: $select,
            accent: $accent,
        }
    };
}

#[rustfmt::skip]
pub const THEMES: &[Colors] = &[
    theme!("Carbon",   0x131519, 0x191c20, 0x191c20, 0x2e3339, 0x29282d, 0xff9978),
    theme!("Graphite", 0x282c33, 0x2f343e, 0x363c47, 0x484f5e, 0x374558, 0x91c3ff),
    theme!("Laguna",   0x0b191f, 0x10232b, 0x122931, 0x26434a, 0x183841, 0x56e1df),
    theme!("Orchid",   0x191524, 0x211c30, 0x272038, 0x403556, 0x392c51, 0xc3a0ff),
    theme!("Mint",     0x0e1915, 0x15251d, 0x192c23, 0x30493d, 0x203e31, 0x83dfae),
    theme!("Amber",    0x1d1811, 0x262018, 0x2b231a, 0x453924, 0x3e301e, 0xffca70),
    theme!("Sakura",   0x20151a, 0x2c1c25, 0x31212a, 0x513242, 0x412836, 0xff99bc),
    theme!("Midnight", 0x0c1022, 0x141b32, 0x171f3b, 0x2b385f, 0x243259, 0x98a9ff),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_theme_has_a_distinct_speaker() {
        for (i, t) in THEMES.iter().enumerate() {
            assert!(
                THEMES[..i]
                    .iter()
                    .all(|other| other.name != t.name && other.accent != t.accent)
            );
            assert_eq!(t.svg().matches(&format!("#{:06x}", t.accent)).count(), 2);
            assert_eq!(t.tint(0), t.bg);
            assert_eq!(t.tint(100), t.accent);
        }
    }
}
