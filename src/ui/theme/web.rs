//! The web app's colors, ground and cards (W3a, see `docs/W3-PWA-TOKENS.md`):
//! the signed-in app's only palettes since the switch-over (0.17.0). The
//! clean look's colors remain only as the base these and the signed-out
//! screens build on. Midnight (the default) and Graphite are the web's
//! colour themes (`src/palettes.css`, owner 2026-11-30): they change the
//! brand colors only; status and money colors are the same in every theme.

use super::*;

/// A card's corner radius (`.card`, `.six-card`: 24px).
pub const CARD_RADIUS: f32 = 24.0;

/// Ocean (the web's `src/ocean.css`, owner 2026-12-01): Midnight's color for
/// things you press. Abyss, Deep ocean and Ocean.
pub const ABYSS: u32 = 0x001F3F;
pub const DEEP_OCEAN: u32 = 0x003F6B;
pub const OCEAN: u32 = 0x006DA6;

/// A primary button's colors (`Palette::primary`) and the focus ring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PressColors {
    pub fill: Hsla,
    pub hover: Hsla,
    pub down: Hsla,
    pub ink: Hsla,
    pub ring: Hsla,
}

impl Palette {
    /// The web's light colors (`:root.hero-ui`, clean.css:16-34 at 529fdcb).
    pub fn light() -> Self {
        let base = Self::clean_light();
        Self {
            ground: hex(0xEDF0EC),
            surface: hex(0xFFFFFF),
            surface_top: hex(0xFFFFFF),
            raised: hex(0xF2F5F3),
            hover: hex(0xEEF3F0),
            active: hex(0xE3EBE6),
            border: hex(0xE1E8E4),
            rule: hex(0xEDF1EE),
            control: hex(0x7F948B),
            text: hex(0x0D1F19),
            muted: hex(0x4A5B54),
            // Windows only (owner decision W3-7): the web's #5D6E67 with its
            // lightness lowered just enough for 4.5:1 on every light ground.
            faint: hex(0x5B6B64),
            accent: hex(0x0F3329),
            accent_hover: hex(0x0B2620),
            accent_tint: hex(0xE3F1EA),
            accent_text: hex(0x1F6B52),
            on_accent: hex(0xFFFFFF),
            // Windows only (W3-7): the web's #1F7A5C, a little darker.
            positive: hex(0x1E7558),
            positive_tint: hex(0xE1F2EA),
            warning: hex(0x8F5A00),
            warning_tint: hex(0xFBF0DC),
            // No twin: amber as a fill is the web's "due soon" amber.
            warning_fill: hex(0xC98A1E),
            negative: hex(0xB42323),
            negative_tint: hex(0xFBEAEA),
            info: hex(0x2F6FDB),
            info_tint: hex(0xE5EEFB),
            st_ok: hex(0x3D434A),
            st_today: hex(0xB86E00),
            st_soon: hex(0xC98A1E),
            st_late: hex(0xD9692E),
            st_later: hex(0xB4282E),
            st_gone: hex(0x8A9096),
            st_ok_ink: hex(0x3D434A),
            st_today_ink: hex(0x9A5300),
            st_soon_ink: hex(0x8F5A00),
            st_late_ink: hex(0xA9481A),
            st_later_ink: hex(0xB4282E),
            st_gone_ink: hex(0x6B7177),
            neutral_tint: hex(0xEDF1EE),
            grid: hex(0xEDF1EE),
            chart_reference: hex(0x8FB3A5),
            // No twin: the chart's second series is the web's `--m1`.
            chart_secondary: hex(0x2A8C6E),
            shadow_ink: hex(0x0E3A30),
            web_cards: true,
            ..base
        }
    }

    /// The web's dark colors (`[data-theme="dark"]`, clean.css:56-74).
    pub fn dark() -> Self {
        let base = Self::clean_dark();
        Self {
            // The owner's decision W3-2: #0E1012 for every dark page (the web's
            // dark was #0A0C0B until it took this one too). The ground is flat, with no wash.
            ground: hex(0x0E1012),
            surface: hex(0x141716),
            surface_top: hex(0x171A19),
            raised: hex(0x1B1F1D),
            hover: hex(0x1F2321),
            active: hex(0x262B28),
            border: hex(0x222725),
            rule: hex(0x222725),
            control: hex(0x6B7772),
            text: hex(0xF5F5F0),
            muted: hex(0xA3ABA7),
            faint: hex(0x8D9692),
            accent: hex(0xA3E9C9),
            accent_hover: hex(0xC4F1DC),
            accent_tint: hex(0x1B2A24),
            accent_text: hex(0xA3E9C9),
            on_accent: hex(0x0F3329),
            positive: hex(0x4ADE80),
            positive_tint: hexa(0x4ADE80, 0.12),
            warning: hex(0xE9B35C),
            warning_tint: hex(0x2C2414),
            warning_fill: hex(0xE9B35C),
            negative: hex(0xF87171),
            negative_tint: hexa(0xF87171, 0.14),
            info: hex(0x6E9CEB),
            info_tint: hex(0x16233A),
            st_ok: hex(0xC4C9CF),
            st_today: hex(0xF2A74B),
            st_soon: hex(0xE9B35C),
            st_late: hex(0xF0915A),
            st_later: hex(0xF06A6A),
            st_gone: hex(0x6B7177),
            st_ok_ink: hex(0xC4C9CF),
            st_today_ink: hex(0xF2A74B),
            st_soon_ink: hex(0xE9B35C),
            st_late_ink: hex(0xF0915A),
            st_later_ink: hex(0xF27B7B),
            st_gone_ink: hex(0x8C9197),
            neutral_tint: hex(0x1F2321),
            grid: hex(0x202523),
            chart_reference: hex(0x5F7D72),
            chart_secondary: hex(0x2A8C6E),
            shadow_ink: hex(0x000000),
            // The card's inset hairline is its 1px edge (`card_edge`), so no
            // top highlight is added on top of it.
            highlight: hexa(0xFFFFFF, 0.0),
            web_cards: true,
            ..base
        }
    }

    /// A colour theme in light or dark: Emerald is `light()`/`dark()`;
    /// Midnight and Graphite change their brand colors (palettes.css).
    pub fn web(theme: ColorTheme, dark: bool) -> Self {
        let base = if dark { Self::dark() } else { Self::light() };
        match (theme, dark) {
            (ColorTheme::Emerald, _) => base,
            (ColorTheme::Midnight, false) => Self {
                ground: hex(0xEEF1F5),
                raised: hex(0xF2F4F8),
                hover: hex(0xEDF1F6),
                active: hex(0xE2E8F0),
                border: hex(0xE0E6EE),
                rule: hex(0xEDF0F5),
                control: hex(0x7D8AA0),
                text: hex(0x0F1A2E),
                muted: hex(0x485569),
                faint: hex(0x5B6779),
                accent: hex(0x101D35),
                accent_hover: hex(0x0A1426),
                accent_tint: hex(0xE3E9F3),
                accent_text: hex(0x30496D),
                on_accent: hex(0xFFFFFF),
                neutral_tint: hex(0xEDF0F5),
                grid: hex(0xEDF0F5),
                chart_reference: hex(0x8695AB),
                chart_secondary: hex(0x4A6890),
                shadow_ink: hex(0x101D35),
                color_theme: theme,
                ..base
            },
            (ColorTheme::Midnight, true) => Self {
                ground: hex(0x0E1012),
                surface: hex(0x151618),
                surface_top: hex(0x18191C),
                raised: hex(0x1C1E21),
                hover: hex(0x202226),
                active: hex(0x272A2E),
                border: hex(0x232529),
                rule: hex(0x232529),
                control: hex(0x6B7480),
                text: hex(0xF3F5F8),
                muted: hex(0xA3ABB7),
                faint: hex(0x8D96A3),
                accent: hex(0xA8BCD8),
                accent_hover: hex(0xC6D3E6),
                accent_tint: hex(0x1B2230),
                accent_text: hex(0xA8BCD8),
                on_accent: hex(0x101D35),
                neutral_tint: hex(0x1F2329),
                grid: hex(0x20252B),
                chart_reference: hex(0x5F6F87),
                chart_secondary: hex(0x4A6890),
                shadow_ink: hex(0x000000),
                color_theme: theme,
                ..base
            },
            (ColorTheme::Graphite, false) => Self {
                ground: hex(0xF1F2F4),
                raised: hex(0xF3F4F6),
                hover: hex(0xEEF0F2),
                // Windows only (as W3-7): the web's #E4E6EA a step lighter, so
                // the green money words keep 4.5:1 on it (4.49 before).
                active: hex(0xE5E7EB),
                border: hex(0xE2E4E8),
                rule: hex(0xEEF0F2),
                control: hex(0x868C96),
                text: hex(0x16181C),
                muted: hex(0x4D535C),
                faint: hex(0x60666F),
                accent: hex(0x17191D),
                accent_hover: hex(0x0D0E10),
                accent_tint: hex(0xE8EAED),
                accent_text: hex(0x515967),
                on_accent: hex(0xFFFFFF),
                neutral_tint: hex(0xEEF0F2),
                grid: hex(0xEEF0F2),
                chart_reference: hex(0x8E949D),
                chart_secondary: hex(0x515967),
                shadow_ink: hex(0x17191D),
                color_theme: theme,
                ..base
            },
            (ColorTheme::Graphite, true) => Self {
                ground: hex(0x0E1012),
                surface: hex(0x141517),
                surface_top: hex(0x17181B),
                raised: hex(0x1B1C1F),
                hover: hex(0x1F2023),
                active: hex(0x26282B),
                border: hex(0x232528),
                rule: hex(0x232528),
                control: hex(0x6E7278),
                text: hex(0xF4F4F5),
                muted: hex(0xA7ABB1),
                faint: hex(0x8F939A),
                accent: hex(0xC1C8D2),
                accent_hover: hex(0xDDE1E7),
                accent_tint: hex(0x1F2125),
                accent_text: hex(0xC1C8D2),
                on_accent: hex(0x17191D),
                neutral_tint: hex(0x1F2023),
                grid: hex(0x212225),
                chart_reference: hex(0x676C74),
                chart_secondary: hex(0x515967),
                shadow_ink: hex(0x000000),
                color_theme: theme,
                ..base
            },
        }
    }

    /// Primary buttons and focus rings: Ocean in Midnight (ocean.css; a solid
    /// fill where the web has its Pearl gradient), the accent otherwise.
    /// White reads 5.6:1 on Ocean.
    pub fn primary(&self) -> PressColors {
        if self.web_cards && self.color_theme == ColorTheme::Midnight {
            PressColors { fill: hex(OCEAN), hover: hex(0x0A78B3), down: hex(DEEP_OCEAN), ink: hex(0xFFFFFF), ring: hex(OCEAN) }
        } else {
            PressColors {
                fill: self.accent,
                hover: self.accent_hover,
                down: crate::ui::kit::interact::mix(self.accent_hover, self.shadow_ink, 0.12),
                ink: self.on_accent,
                ring: self.accent,
            }
        }
    }

    /// Available interest's amount (`--soft-pos`, clean.css:33, :73); plain
    /// ink on the signed-out screens.
    pub fn soft_positive(&self) -> Hsla {
        match (self.web_cards, self.dark) {
            (false, _) => self.text,
            (true, false) => hex(0x1D5C47),
            (true, true) => hex(0x9FD3BB),
        }
    }

    /// The business's initials square (`--mark-bg`, clean.css:25, :65).
    pub(super) fn mark_tile(&self) -> Hsla {
        match (self.color_theme, self.dark) {
            (ColorTheme::Emerald, false) => hex(0x0F3329),
            (ColorTheme::Emerald, true) => hex(0x1B4A3D),
            (ColorTheme::Midnight, false) => hex(0x101D35),
            (ColorTheme::Midnight, true) => hex(0x1E2F4A),
            (ColorTheme::Graphite, false) => hex(0x17191D),
            (ColorTheme::Graphite, true) => hex(0x2E3238),
        }
    }

    /// Cards, figure cards and the six small cards (24px; the clean look's
    /// 18px on the signed-out screens).
    pub fn card_radius(&self) -> f32 {
        if self.web_cards { CARD_RADIUS } else { RADIUS_CARD }
    }

    /// A card's 1px edge: transparent in light, and in dark the web's inset
    /// hairline as an edge (GPUI draws no inset shadow); the page's `border`
    /// on the signed-out screens.
    pub fn card_edge(&self) -> Hsla {
        match (self.web_cards, self.dark) {
            (false, _) => self.border,
            (true, false) => hexa(0xFFFFFF, 0.0),
            (true, true) => hexa(0xFFFFFF, 0.05),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    /// Every color field of a palette, in a fixed order.
    fn tokens(p: &Palette) -> Vec<(&'static str, Hsla)> {
        vec![
            ("ground", p.ground),
            ("surface", p.surface),
            ("surface_top", p.surface_top),
            ("raised", p.raised),
            ("hover", p.hover),
            ("active", p.active),
            ("border", p.border),
            ("rule", p.rule),
            ("control", p.control),
            ("text", p.text),
            ("muted", p.muted),
            ("faint", p.faint),
            ("accent", p.accent),
            ("accent_hover", p.accent_hover),
            ("accent_tint", p.accent_tint),
            ("accent_text", p.accent_text),
            ("on_accent", p.on_accent),
            ("positive", p.positive),
            ("positive_tint", p.positive_tint),
            ("warning", p.warning),
            ("warning_tint", p.warning_tint),
            ("warning_fill", p.warning_fill),
            ("negative", p.negative),
            ("negative_tint", p.negative_tint),
            ("info", p.info),
            ("info_tint", p.info_tint),
            ("st_ok", p.st_ok),
            ("st_today", p.st_today),
            ("st_soon", p.st_soon),
            ("st_late", p.st_late),
            ("st_later", p.st_later),
            ("st_gone", p.st_gone),
            ("st_ok_ink", p.st_ok_ink),
            ("st_today_ink", p.st_today_ink),
            ("st_soon_ink", p.st_soon_ink),
            ("st_late_ink", p.st_late_ink),
            ("st_later_ink", p.st_later_ink),
            ("st_gone_ink", p.st_gone_ink),
            ("neutral_tint", p.neutral_tint),
            ("grid", p.grid),
            ("chart_reference", p.chart_reference),
            ("chart_secondary", p.chart_secondary),
            ("shadow_ink", p.shadow_ink),
        ]
    }

    fn same(p: &Palette, expected: &[(u32, f32)]) {
        let got = tokens(p);
        assert_eq!(got.len(), expected.len());
        for ((name, c), (h, a)) in got.into_iter().zip(expected) {
            assert_eq!(c, hexa(*h, *a), "{name}");
        }
    }

    // The web app's `src/clean.css` lines 16-75 at main 529fdcb (production):
    // `:root.hero-ui` for light, `[data-theme="dark"]` for dark. These pin
    // local copies; they do not notice a later change in the web app.
    #[rustfmt::skip]
    const PWA_LIGHT: [(u32, f32); 43] = [
        (0xEDF0EC, 1.), (0xFFFFFF, 1.), (0xFFFFFF, 1.), (0xF2F5F3, 1.), (0xEEF3F0, 1.), (0xE3EBE6, 1.), (0xE1E8E4, 1.), (0xEDF1EE, 1.),
        (0x7F948B, 1.), (0x0D1F19, 1.), (0x4A5B54, 1.), (0x5B6B64, 1.), (0x0F3329, 1.), (0x0B2620, 1.), (0xE3F1EA, 1.), (0x1F6B52, 1.),
        (0xFFFFFF, 1.), (0x1E7558, 1.), (0xE1F2EA, 1.), (0x8F5A00, 1.), (0xFBF0DC, 1.), (0xC98A1E, 1.), (0xB42323, 1.), (0xFBEAEA, 1.),
        (0x2F6FDB, 1.), (0xE5EEFB, 1.), (0x3D434A, 1.), (0xB86E00, 1.), (0xC98A1E, 1.), (0xD9692E, 1.), (0xB4282E, 1.), (0x8A9096, 1.),
        (0x3D434A, 1.), (0x9A5300, 1.), (0x8F5A00, 1.), (0xA9481A, 1.), (0xB4282E, 1.), (0x6B7177, 1.), (0xEDF1EE, 1.), (0xEDF1EE, 1.),
        (0x8FB3A5, 1.), (0x2A8C6E, 1.), (0x0E3A30, 1.),
    ];

    #[rustfmt::skip]
    const PWA_DARK: [(u32, f32); 43] = [
        (0x0E1012, 1.), (0x141716, 1.), (0x171A19, 1.), (0x1B1F1D, 1.), (0x1F2321, 1.), (0x262B28, 1.), (0x222725, 1.), (0x222725, 1.),
        (0x6B7772, 1.), (0xF5F5F0, 1.), (0xA3ABA7, 1.), (0x8D9692, 1.), (0xA3E9C9, 1.), (0xC4F1DC, 1.), (0x1B2A24, 1.), (0xA3E9C9, 1.),
        (0x0F3329, 1.), (0x4ADE80, 1.), (0x4ADE80, 0.12), (0xE9B35C, 1.), (0x2C2414, 1.), (0xE9B35C, 1.), (0xF87171, 1.), (0xF87171, 0.14),
        (0x6E9CEB, 1.), (0x16233A, 1.), (0xC4C9CF, 1.), (0xF2A74B, 1.), (0xE9B35C, 1.), (0xF0915A, 1.), (0xF06A6A, 1.), (0x6B7177, 1.),
        (0xC4C9CF, 1.), (0xF2A74B, 1.), (0xE9B35C, 1.), (0xF0915A, 1.), (0xF27B7B, 1.), (0x8C9197, 1.), (0x1F2321, 1.), (0x202523, 1.),
        (0x5F7D72, 1.), (0x2A8C6E, 1.), (0x000000, 1.),
    ];

    // The clean look's colors, pinned: the signed-out screens build on them.
    #[rustfmt::skip]
    const CLEAN_LIGHT: [(u32, f32); 43] = [
        (0xF2F2F0, 1.), (0xFFFFFF, 1.), (0xFFFFFF, 1.), (0xF6F6F4, 1.), (0xF0F0EE, 1.), (0xE9E9E6, 1.), (0xECECE9, 1.), (0xF0F0EE, 1.),
        (0xD6D7D4, 1.), (0x1C1E21, 1.), (0x5E6369, 1.), (0x6B7177, 1.), (0x1C1E21, 1.), (0x33373B, 1.), (0xECEEF0, 1.), (0x25282B, 1.),
        (0xFFFFFF, 1.), (0x17784E, 1.), (0xE3F3EB, 1.), (0x8F5A00, 1.), (0xFBF0DC, 1.), (0xE0A040, 1.), (0xC03A3A, 1.), (0xFBEAEA, 1.),
        (0x2F6FDB, 1.), (0xE5EEFB, 1.), (0x3D434A, 1.), (0xB86E00, 1.), (0xC98A1E, 1.), (0xD9692E, 1.), (0xB4282E, 1.), (0x8A9096, 1.),
        (0x3D434A, 1.), (0x9A5300, 1.), (0x8F5A00, 1.), (0xA9481A, 1.), (0xB4282E, 1.), (0x6B7177, 1.), (0xEEF0F2, 1.), (0xEEF0F2, 1.),
        (0x8A9096, 1.), (0x17784E, 1.), (0x0F1A2E, 1.),
    ];

    #[rustfmt::skip]
    const CLEAN_DARK: [(u32, f32); 43] = [
        (0x0E1012, 1.), (0x17191C, 1.), (0x1B1E22, 1.), (0x1D2024, 1.), (0x202327, 1.), (0x26292E, 1.), (0x24272B, 1.), (0x202327, 1.),
        (0x363A40, 1.), (0xECEEF0, 1.), (0xA3A8AE, 1.), (0x8C9197, 1.), (0xECEEF0, 1.), (0xFFFFFF, 1.), (0x262B31, 1.), (0xECEEF0, 1.),
        (0x15181B, 1.), (0x4FD19B, 1.), (0x13281F, 1.), (0xE9B35C, 1.), (0x2C2414, 1.), (0xE9B35C, 1.), (0xF07B7B, 1.), (0x331C1E, 1.),
        (0x6E9CEB, 1.), (0x16233A, 1.), (0xC4C9CF, 1.), (0xF2A74B, 1.), (0xE9B35C, 1.), (0xF0915A, 1.), (0xF06A6A, 1.), (0x6B7177, 1.),
        (0xC4C9CF, 1.), (0xF2A74B, 1.), (0xE9B35C, 1.), (0xF0915A, 1.), (0xF27B7B, 1.), (0x8C9197, 1.), (0x22262C, 1.), (0x1D2126, 1.),
        (0x6B7178, 1.), (0x4FD19B, 1.), (0x000000, 1.),
    ];

    #[test]
    fn the_light_palette_is_the_web_apps() {
        let p = Palette::light();
        same(&p, &PWA_LIGHT);
        assert!(!p.dark && p.web_cards);
    }

    #[test]
    fn the_dark_palette_is_the_web_apps() {
        let p = Palette::dark();
        same(&p, &PWA_DARK);
        assert!(p.dark && p.web_cards);
    }

    #[test]
    fn the_web_palettes_keep_the_values_the_web_has_no_twin_for() {
        for (web, clean) in [(Palette::light(), Palette::clean_light()), (Palette::dark(), Palette::clean_dark())] {
            assert_eq!([web.overlay, web.shadow], [clean.overlay, clean.shadow]);
            assert_eq!(web.shadow_gain, clean.shadow_gain);
        }
        // The dark card's hairline is its edge, so no inset highlight is added.
        assert_eq!(Palette::dark().highlight.a, 0.0);
    }

    #[test]
    fn the_clean_colors_under_the_signed_out_screens_are_unchanged() {
        for (p, pinned, dark) in [(Palette::clean_light(), &CLEAN_LIGHT, false), (Palette::clean_dark(), &CLEAN_DARK, true)] {
            same(&p, pinned);
            assert_eq!(p.dark, dark);
            assert!(!p.web_cards && p.wash.is_none());
        }
        // The signed-out screens keep the clean look's cards and shadows.
        assert_eq!(Elevation::Raised.layers_for(false, false), [(1., 2., 0., 0.05), (2., 6., -1., 0.04), (8., 24., -6., 0.07)]);
        assert_eq!(Elevation::Lifted.layers_for(false, false), [(1., 2., 0., 0.06), (4., 10., -2., 0.06), (16., 36., -10., 0.12)]);
        assert_eq!(Elevation::Floating.layers_for(false, false), [(1., 2., 0., 0.08), (8., 20., -4., 0.12), (24., 56., -12., 0.20)]);
        // Dark is the same numbers (its strength comes from the gain).
        assert_eq!(Elevation::Raised.layers_for(true, false), Elevation::Raised.layers_for(false, false));
        // The built stacks: light has three layers, dark adds the top hairline.
        let l = elevation(&Palette::clean_light(), Elevation::Raised);
        assert_eq!(l.len(), 3);
        assert_eq!(l[2].blur_radius, px(24.));
        assert_eq!(l[2].color.a, 0.07);
        let d = elevation(&Palette::clean_dark(), Elevation::Raised);
        assert_eq!(d.len(), 4);
        assert!(d[3].inset);
        assert_eq!(d[2].color.a, 0.28);
        // And the signed-out palettes draw with them.
        assert_eq!(elevation(&Palette::signed_out(false), Elevation::Raised).len(), 3);
        for dark in [false, true] {
            let p = Palette::signed_out(dark);
            assert!(!p.web_cards);
            assert_eq!(p.card_radius(), RADIUS_CARD);
            assert_eq!(p.card_edge(), p.border);
        }
    }

    // palettes.css at the web's v2/references 1ef8bec: Midnight and Graphite's
    // own colors in the order of `tokens`, ground to shadow_ink; statuses are
    // Emerald's. (surface, surface_top in light stay white.)
    fn theme_tokens(theme: ColorTheme, dark: bool) -> [(&'static str, u32); 22] {
        let v: [u32; 22] = match (theme, dark) {
            (ColorTheme::Midnight, false) => [
                0xEEF1F5, 0xFFFFFF, 0xFFFFFF, 0xF2F4F8, 0xEDF1F6, 0xE2E8F0, 0xE0E6EE, 0xEDF0F5, 0x7D8AA0, 0x0F1A2E, 0x485569, 0x5B6779,
                0x101D35, 0x0A1426, 0xE3E9F3, 0x30496D, 0xFFFFFF, 0xEDF0F5, 0xEDF0F5, 0x8695AB, 0x4A6890, 0x101D35,
            ],
            (ColorTheme::Midnight, true) => [
                0x0E1012, 0x151618, 0x18191C, 0x1C1E21, 0x202226, 0x272A2E, 0x232529, 0x232529, 0x6B7480, 0xF3F5F8, 0xA3ABB7, 0x8D96A3,
                0xA8BCD8, 0xC6D3E6, 0x1B2230, 0xA8BCD8, 0x101D35, 0x1F2329, 0x20252B, 0x5F6F87, 0x4A6890, 0x000000,
            ],
            (ColorTheme::Graphite, false) => [
                0xF1F2F4, 0xFFFFFF, 0xFFFFFF, 0xF3F4F6, 0xEEF0F2, 0xE5E7EB, 0xE2E4E8, 0xEEF0F2, 0x868C96, 0x16181C, 0x4D535C, 0x60666F,
                0x17191D, 0x0D0E10, 0xE8EAED, 0x515967, 0xFFFFFF, 0xEEF0F2, 0xEEF0F2, 0x8E949D, 0x515967, 0x17191D,
            ],
            (ColorTheme::Graphite, true) => [
                0x0E1012, 0x141517, 0x17181B, 0x1B1C1F, 0x1F2023, 0x26282B, 0x232528, 0x232528, 0x6E7278, 0xF4F4F5, 0xA7ABB1, 0x8F939A,
                0xC1C8D2, 0xDDE1E7, 0x1F2125, 0xC1C8D2, 0x17191D, 0x1F2023, 0x212225, 0x676C74, 0x515967, 0x000000,
            ],
            (ColorTheme::Emerald, _) => unreachable!(),
        };
        let names = [
            "ground",
            "surface",
            "surface_top",
            "raised",
            "hover",
            "active",
            "border",
            "rule",
            "control",
            "text",
            "muted",
            "faint",
            "accent",
            "accent_hover",
            "accent_tint",
            "accent_text",
            "on_accent",
            "neutral_tint",
            "grid",
            "chart_reference",
            "chart_secondary",
            "shadow_ink",
        ];
        std::array::from_fn(|i| (names[i], v[i]))
    }

    #[test]
    fn midnight_and_graphite_are_the_webs_and_keep_every_status_color() {
        for theme in [ColorTheme::Midnight, ColorTheme::Graphite] {
            for dark in [false, true] {
                let p = Palette::web(theme, dark);
                let emerald = Palette::web(ColorTheme::Emerald, dark);
                let got: std::collections::HashMap<_, _> = tokens(&p).into_iter().collect();
                for (name, v) in theme_tokens(theme, dark) {
                    assert_eq!(got[name], hex(v), "{} {} {name}", theme.key(), if dark { "dark" } else { "light" });
                }
                // Money and statuses never change with the theme.
                let mine: Vec<_> = tokens(&p).into_iter().filter(|(n, _)| !theme_tokens(theme, dark).iter().any(|(m, _)| m == n)).collect();
                let theirs: Vec<_> =
                    tokens(&emerald).into_iter().filter(|(n, _)| !theme_tokens(theme, dark).iter().any(|(m, _)| m == n)).collect();
                assert_eq!(mine, theirs);
                assert!(mine.iter().any(|(n, _)| *n == "positive") && mine.iter().any(|(n, _)| *n == "st_later"));
                assert_eq!((p.dark, p.web_cards, p.color_theme), (dark, true, theme));
                assert_eq!(p.soft_positive(), emerald.soft_positive());
            }
        }
        // Emerald is the web's first palettes, unchanged.
        same(&Palette::web(ColorTheme::Emerald, false), &PWA_LIGHT);
        same(&Palette::web(ColorTheme::Emerald, true), &PWA_DARK);
    }

    #[test]
    fn midnight_is_the_default_and_presses_in_ocean() {
        let p = Palette::for_choice(ColorTheme::default(), ThemePref::Light);
        assert_eq!(p.color_theme, ColorTheme::Midnight);
        for dark in [false, true] {
            let c = Palette::web(ColorTheme::Midnight, dark).primary();
            assert_eq!((c.fill, c.down, c.ring, c.ink), (hex(OCEAN), hex(DEEP_OCEAN), hex(OCEAN), hex(0xFFFFFF)));
            // Emerald and Graphite press in their accent.
            for theme in [ColorTheme::Emerald, ColorTheme::Graphite] {
                let p = Palette::web(theme, dark);
                assert_eq!((p.primary().fill, p.primary().ink), (p.accent, p.on_accent));
            }
        }
        // The signed-out screens keep their own buttons, navy (light) or its pale twin (dark).
        for p in [Palette::signed_out(false), Palette::signed_out(true)] {
            assert_eq!((p.primary().fill, p.primary().ink), (p.accent, p.on_accent));
        }
    }

    #[test]
    fn the_light_dark_choice_picks_the_web_set() {
        same(&Palette::for_pref(ThemePref::Light), &PWA_LIGHT);
        same(&Palette::for_pref(ThemePref::Dark), &PWA_DARK);
        // Auto arrives resolved; unresolved it falls back to light.
        same(&Palette::for_pref(ThemePref::System), &PWA_LIGHT);
    }

    #[test]
    fn the_cards_are_24px_with_the_webs_edge_and_shadow() {
        let (l, d) = (Palette::light(), Palette::dark());
        assert_eq!((l.card_radius(), d.card_radius()), (24.0, 24.0));
        assert_eq!(CARD_RADIUS, 24.0);
        // Light: a transparent edge. Dark: the web's inset hairline, drawn as a 1px edge.
        assert_eq!(l.card_edge().a, 0.0);
        assert_eq!(d.card_edge(), hexa(0xFFFFFF, 0.05));

        let s = elevation(&l, Elevation::Raised);
        assert_eq!(s.len(), 3);
        assert_eq!((s[0].offset.y, s[0].blur_radius, s[0].spread_radius), (px(14.), px(32.), px(-22.)));
        assert_eq!(s[0].color, hexa(0x0E3A30, 0.32));
        assert_eq!((s[1].offset.y, s[1].blur_radius, s[1].spread_radius), (px(1.), px(2.), px(0.)));
        assert_eq!(s[1].color, hexa(0x0E3A30, 0.04));
        assert_eq!(s[2].color.a, 0.0);
        assert!(s.iter().all(|x| !x.inset));

        let s = elevation(&d, Elevation::Raised);
        assert_eq!((s[0].offset.y, s[0].blur_radius, s[0].spread_radius), (px(14.), px(32.), px(-22.)));
        assert_eq!(s[0].color, hexa(0x000000, 0.9));
        assert!(s[1..].iter().all(|x| x.color.a == 0.0));
        assert!(s.iter().all(|x| !x.inset));

        // The lift (clean.css:28 and :48).
        let s = elevation(&l, Elevation::Lifted);
        assert_eq!((s[0].offset.y, s[0].blur_radius, s[0].spread_radius), (px(26.), px(40.), px(-24.)));
        assert_eq!(s[0].color, hexa(0x0E3A30, 0.45));
        let s = elevation(&d, Elevation::Lifted);
        assert_eq!(s[0].color, hexa(0x000000, 0.95));
        // Menus and popovers keep the clean look's numbers.
        assert_eq!(Elevation::Floating.layers_for(true, true), Elevation::Floating.layers_for(false, false));
    }

    #[test]
    fn the_figure_cards_and_header_take_the_webs_colors() {
        let (l, d) = (Palette::light(), Palette::dark());
        assert_eq!((l.figure().edge, d.figure().edge), (l.card_edge(), d.card_edge()));
        // --soft-pos (clean.css:33, :73) and --mark-bg (:25, :65).
        assert_eq!((l.figure().soft, d.figure().soft), (hex(0x1D5C47), hex(0x9FD3BB)));
        assert_eq!((l.hero().mark, d.hero().mark), (hex(0x0F3329), hex(0x1B4A3D)));
        assert_eq!((l.hero().glass_edge, d.hero().glass_edge), (l.border, d.border));
    }

    #[test]
    fn the_open_section_pill_reads_in_every_look() {
        let themes = ColorTheme::ALL.into_iter().flat_map(|t| [Palette::web(t, false), Palette::web(t, true)]);
        for p in themes.chain([Palette::signed_out(false), Palette::signed_out(true)]) {
            let h = p.hero();
            let c = contrast(h.pill_ink, h.pill);
            assert!(c >= 4.5, "pill words ({}, web {}): {c:.2}", if p.dark { "dark" } else { "light" }, p.web_cards);
        }
    }

    /// WCAG relative luminance contrast between two opaque colors.
    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let lum = |c: Hsla| {
            let c = Rgba::from(c);
            let ch = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.2126 * ch(c.r) + 0.7152 * ch(c.g) + 0.0722 * ch(c.b)
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn the_words_read_on_every_ground_and_surface_they_sit_on() {
        let mut low = Vec::new();
        let all = ColorTheme::ALL.into_iter().flat_map(|t| [Palette::web(t, false), Palette::web(t, true)]);
        for p in all {
            let mode = format!("{} {}", p.color_theme.key(), if p.dark { "dark" } else { "light" });
            let words = [
                ("text", p.text),
                ("muted", p.muted),
                ("faint", p.faint),
                ("accent_text", p.accent_text),
                ("positive", p.positive),
                ("negative", p.negative),
                ("warning", p.warning),
                ("soft_positive", p.soft_positive()),
            ];
            // Opaque grounds and surfaces (the dark tints are see-through).
            let unders = [
                ("ground", p.ground),
                ("surface", p.surface),
                ("raised", p.raised),
                ("hover", p.hover),
                ("active", p.active),
                ("neutral_tint", p.neutral_tint),
                ("accent_tint", p.accent_tint),
                ("positive_tint", p.positive_tint),
            ];
            for (name, ink) in words {
                for (under_name, under) in unders.iter().filter(|(_, c)| c.a == 1.0) {
                    let c = contrast(ink, *under);
                    if c < 4.5 {
                        low.push(format!("{mode} {name} on {under_name}: {c:.2}"));
                    }
                }
            }
            let c = contrast(p.on_accent, p.accent);
            assert!(c >= 4.5, "{mode} on_accent on accent: {c:.2}");
            let press = p.primary();
            for under in [press.fill, press.hover, press.down] {
                let c = contrast(press.ink, under);
                assert!(c >= 4.5, "{mode} primary button words: {c:.2}");
            }
        }
        assert!(low.is_empty(), "under 4.5:1: {low:#?}");
    }
}
