//! W3a, temporary until W3b: the web app's colors, ground and cards behind a
//! debug-only preview switch (see `docs/W3-PWA-TOKENS.md`). Off, nothing
//! here changes what the app draws.

use super::*;

/// Whether the preview is on: a debug build started with the preview
/// variable set to `preview`. Read once at start-up, never stored anywhere.
/// A release build has no code or text for the switch itself; the native
/// Overview prototype's drawing code is compiled in but never reached there
/// (this returns false).
pub fn is_on() -> bool {
    #[cfg(debug_assertions)]
    {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| from_env_value(std::env::var("ACERVUS_LOOK").ok().as_deref()))
    }
    #[cfg(not(debug_assertions))]
    {
        false
    }
}

#[cfg(debug_assertions)]
fn from_env_value(v: Option<&str>) -> bool {
    v == Some("preview")
}

/// A card's corner radius in the preview (`.card`, `.six-card`: 24px).
pub const CARD_RADIUS: f32 = 24.0;

impl Palette {
    /// The web's light colors (`:root.hero-ui`, clean.css:16-34 at 529fdcb).
    pub fn preview_light() -> Self {
        let base = Self::light();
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
            st_soon: hex(0xC98A1E),
            st_late: hex(0xD9692E),
            st_later: hex(0xB4282E),
            st_gone: hex(0x8A9096),
            st_ok_ink: hex(0x3D434A),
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
            preview: true,
            ..base
        }
    }

    /// The web's dark colors (`[data-theme="dark"]`, clean.css:56-74).
    pub fn preview_dark() -> Self {
        let base = Self::dark();
        Self {
            // The owner's decision W3-2: #0E1012 for every dark page (the web's
            // own dark is #0A0C0B). The ground is flat, with no wash.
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
            st_soon: hex(0xE9B35C),
            st_late: hex(0xF0915A),
            st_later: hex(0xF06A6A),
            st_gone: hex(0x6B7177),
            st_ok_ink: hex(0xC4C9CF),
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
            preview: true,
            ..base
        }
    }

    /// Available interest's amount (`--soft-pos`, clean.css:33, :73); plain
    /// ink with the preview off, so that card reads as today.
    pub fn soft_positive(&self) -> Hsla {
        match (self.preview, self.dark) {
            (false, _) => self.text,
            (true, false) => hex(0x1D5C47),
            (true, true) => hex(0x9FD3BB),
        }
    }

    /// The business's initials square (`--mark-bg`, clean.css:25, :65).
    pub(super) fn mark_tile(&self) -> Hsla {
        if self.dark { hex(0x1B4A3D) } else { hex(0x0F3329) }
    }

    /// Cards, figure cards and the six small cards (24px in the preview).
    pub fn card_radius(&self) -> f32 {
        if self.preview { CARD_RADIUS } else { RADIUS_CARD }
    }

    /// A card's 1px edge: the page's `border` today; in the preview
    /// transparent in light, and in dark the web's inset hairline as an edge
    /// (GPUI draws no inset shadow).
    pub fn card_edge(&self) -> Hsla {
        match (self.preview, self.dark) {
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
            ("st_soon", p.st_soon),
            ("st_late", p.st_late),
            ("st_later", p.st_later),
            ("st_gone", p.st_gone),
            ("st_ok_ink", p.st_ok_ink),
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
    const PWA_LIGHT: [(u32, f32); 41] = [
        (0xEDF0EC, 1.), (0xFFFFFF, 1.), (0xFFFFFF, 1.), (0xF2F5F3, 1.), (0xEEF3F0, 1.), (0xE3EBE6, 1.), (0xE1E8E4, 1.), (0xEDF1EE, 1.),
        (0x7F948B, 1.), (0x0D1F19, 1.), (0x4A5B54, 1.), (0x5B6B64, 1.), (0x0F3329, 1.), (0x0B2620, 1.), (0xE3F1EA, 1.), (0x1F6B52, 1.),
        (0xFFFFFF, 1.), (0x1E7558, 1.), (0xE1F2EA, 1.), (0x8F5A00, 1.), (0xFBF0DC, 1.), (0xC98A1E, 1.), (0xB42323, 1.), (0xFBEAEA, 1.),
        (0x2F6FDB, 1.), (0xE5EEFB, 1.), (0x3D434A, 1.), (0xC98A1E, 1.), (0xD9692E, 1.), (0xB4282E, 1.), (0x8A9096, 1.), (0x3D434A, 1.),
        (0x8F5A00, 1.), (0xA9481A, 1.), (0xB4282E, 1.), (0x6B7177, 1.), (0xEDF1EE, 1.), (0xEDF1EE, 1.), (0x8FB3A5, 1.), (0x2A8C6E, 1.),
        (0x0E3A30, 1.),
    ];

    #[rustfmt::skip]
    const PWA_DARK: [(u32, f32); 41] = [
        (0x0E1012, 1.), (0x141716, 1.), (0x171A19, 1.), (0x1B1F1D, 1.), (0x1F2321, 1.), (0x262B28, 1.), (0x222725, 1.), (0x222725, 1.),
        (0x6B7772, 1.), (0xF5F5F0, 1.), (0xA3ABA7, 1.), (0x8D9692, 1.), (0xA3E9C9, 1.), (0xC4F1DC, 1.), (0x1B2A24, 1.), (0xA3E9C9, 1.),
        (0x0F3329, 1.), (0x4ADE80, 1.), (0x4ADE80, 0.12), (0xE9B35C, 1.), (0x2C2414, 1.), (0xE9B35C, 1.), (0xF87171, 1.), (0xF87171, 0.14),
        (0x6E9CEB, 1.), (0x16233A, 1.), (0xC4C9CF, 1.), (0xE9B35C, 1.), (0xF0915A, 1.), (0xF06A6A, 1.), (0x6B7177, 1.), (0xC4C9CF, 1.),
        (0xE9B35C, 1.), (0xF0915A, 1.), (0xF27B7B, 1.), (0x8C9197, 1.), (0x1F2321, 1.), (0x202523, 1.), (0x5F7D72, 1.), (0x2A8C6E, 1.),
        (0x000000, 1.),
    ];

    // Today's default look, pinned so W3a provably leaves it unchanged.
    #[rustfmt::skip]
    const TODAY_LIGHT: [(u32, f32); 41] = [
        (0xF2F2F0, 1.), (0xFFFFFF, 1.), (0xFFFFFF, 1.), (0xF6F6F4, 1.), (0xF0F0EE, 1.), (0xE9E9E6, 1.), (0xECECE9, 1.), (0xF0F0EE, 1.),
        (0xD6D7D4, 1.), (0x1C1E21, 1.), (0x5E6369, 1.), (0x6B7177, 1.), (0x1C1E21, 1.), (0x33373B, 1.), (0xECEEF0, 1.), (0x25282B, 1.),
        (0xFFFFFF, 1.), (0x17784E, 1.), (0xE3F3EB, 1.), (0x8F5A00, 1.), (0xFBF0DC, 1.), (0xE0A040, 1.), (0xC03A3A, 1.), (0xFBEAEA, 1.),
        (0x2F6FDB, 1.), (0xE5EEFB, 1.), (0x3D434A, 1.), (0xC98A1E, 1.), (0xD9692E, 1.), (0xB4282E, 1.), (0x8A9096, 1.), (0x3D434A, 1.),
        (0x8F5A00, 1.), (0xA9481A, 1.), (0xB4282E, 1.), (0x6B7177, 1.), (0xEEF0F2, 1.), (0xEEF0F2, 1.), (0x8A9096, 1.), (0x17784E, 1.),
        (0x0F1A2E, 1.),
    ];

    #[rustfmt::skip]
    const TODAY_DARK: [(u32, f32); 41] = [
        (0x0E1012, 1.), (0x17191C, 1.), (0x1B1E22, 1.), (0x1D2024, 1.), (0x202327, 1.), (0x26292E, 1.), (0x24272B, 1.), (0x202327, 1.),
        (0x363A40, 1.), (0xECEEF0, 1.), (0xA3A8AE, 1.), (0x8C9197, 1.), (0xECEEF0, 1.), (0xFFFFFF, 1.), (0x262B31, 1.), (0xECEEF0, 1.),
        (0x15181B, 1.), (0x4FD19B, 1.), (0x13281F, 1.), (0xE9B35C, 1.), (0x2C2414, 1.), (0xE9B35C, 1.), (0xF07B7B, 1.), (0x331C1E, 1.),
        (0x6E9CEB, 1.), (0x16233A, 1.), (0xC4C9CF, 1.), (0xE9B35C, 1.), (0xF0915A, 1.), (0xF06A6A, 1.), (0x6B7177, 1.), (0xC4C9CF, 1.),
        (0xE9B35C, 1.), (0xF0915A, 1.), (0xF27B7B, 1.), (0x8C9197, 1.), (0x22262C, 1.), (0x1D2126, 1.), (0x6B7178, 1.), (0x4FD19B, 1.),
        (0x000000, 1.),
    ];

    #[test]
    fn the_preview_light_palette_is_the_web_apps() {
        let p = Palette::preview_light();
        same(&p, &PWA_LIGHT);
        assert!(!p.dark && p.preview);
    }

    #[test]
    fn the_preview_dark_palette_is_the_web_apps() {
        let p = Palette::preview_dark();
        same(&p, &PWA_DARK);
        assert!(p.dark && p.preview);
    }

    #[test]
    fn the_preview_keeps_the_values_the_web_has_no_twin_for() {
        for (pv, today) in [(Palette::preview_light(), Palette::light()), (Palette::preview_dark(), Palette::dark())] {
            assert_eq!([pv.overlay, pv.shadow], [today.overlay, today.shadow]);
            assert_eq!(pv.shadow_gain, today.shadow_gain);
        }
        // The dark card's hairline is its edge, so no inset highlight is added.
        assert_eq!(Palette::preview_dark().highlight.a, 0.0);
    }

    #[test]
    fn with_the_preview_off_the_default_palettes_are_today_s() {
        for (p, today, dark) in [(Palette::light(), &TODAY_LIGHT, false), (Palette::dark(), &TODAY_DARK, true)] {
            same(&p, today);
            assert_eq!(p.dark, dark);
            assert!(!p.preview && p.wash.is_none());
        }
        let (l, d) = (Palette::light(), Palette::dark());
        assert_eq!([l.shadow, l.overlay, l.highlight], [hexa(0x141E32, 0.045), hexa(0x0B1020, 0.32), hexa(0xFFFFFF, 0.0)]);
        assert_eq!([d.shadow, d.overlay, d.highlight], [hexa(0x000000, 0.25), hexa(0x000000, 0.5), hexa(0xFFFFFF, 0.045)]);
        assert_eq!((l.shadow_gain, d.shadow_gain), (1.0, 4.0));
    }

    #[test]
    fn the_light_dark_choice_picks_the_default_or_the_preview_set() {
        same(&Palette::for_pref_with(ThemePref::Light, false), &TODAY_LIGHT);
        same(&Palette::for_pref_with(ThemePref::Dark, false), &TODAY_DARK);
        same(&Palette::for_pref_with(ThemePref::Light, true), &PWA_LIGHT);
        same(&Palette::for_pref_with(ThemePref::Dark, true), &PWA_DARK);
        // Auto arrives resolved; unresolved it falls back to light.
        same(&Palette::for_pref_with(ThemePref::System, false), &TODAY_LIGHT);
        same(&Palette::for_pref_with(ThemePref::System, true), &PWA_LIGHT);
    }

    #[test]
    fn with_the_preview_off_cards_keep_their_radius_edge_and_shadow() {
        for p in [Palette::light(), Palette::dark()] {
            assert_eq!(p.card_radius(), 18.0);
            assert_eq!(p.card_radius(), RADIUS_CARD);
            assert_eq!(p.card_edge(), p.border);
        }
        assert_eq!(Elevation::Raised.layers_for(false, false), [(1., 2., 0., 0.05), (2., 6., -1., 0.04), (8., 24., -6., 0.07)]);
        assert_eq!(Elevation::Lifted.layers_for(false, false), [(1., 2., 0., 0.06), (4., 10., -2., 0.06), (16., 36., -10., 0.12)]);
        assert_eq!(Elevation::Floating.layers_for(false, false), [(1., 2., 0., 0.08), (8., 20., -4., 0.12), (24., 56., -12., 0.20)]);
        // Dark without the preview is the same numbers (its strength comes from the gain).
        assert_eq!(Elevation::Raised.layers_for(true, false), Elevation::Raised.layers_for(false, false));
        // The built stacks: light has three layers, dark adds the top hairline.
        let l = elevation(&Palette::light(), Elevation::Raised);
        assert_eq!(l.len(), 3);
        assert_eq!(l[2].blur_radius, px(24.));
        assert_eq!(l[2].color.a, 0.07);
        let d = elevation(&Palette::dark(), Elevation::Raised);
        assert_eq!(d.len(), 4);
        assert!(d[3].inset);
        assert_eq!(d[2].color.a, 0.28);
    }

    #[test]
    fn the_preview_cards_are_24px_with_the_webs_edge_and_shadow() {
        let (l, d) = (Palette::preview_light(), Palette::preview_dark());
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
        // Menus and popovers keep today's numbers.
        assert_eq!(Elevation::Floating.layers_for(true, true), Elevation::Floating.layers_for(false, false));
    }

    #[test]
    fn the_figure_cards_and_header_follow_the_preview_only_when_it_is_on() {
        for p in [Palette::light(), Palette::dark()] {
            let f = p.figure();
            assert_eq!((f.edge, f.soft), (p.border, p.text));
            assert_eq!(p.hero().mark, p.text);
        }
        assert_eq!(Palette::light().hero().glass_edge, hex(0xE6E6E3));
        assert_eq!(Palette::dark().hero().glass_edge, hex(0x2C3035));
        let (l, d) = (Palette::preview_light(), Palette::preview_dark());
        assert_eq!((l.figure().edge, d.figure().edge), (l.card_edge(), d.card_edge()));
        // --soft-pos (clean.css:33, :73) and --mark-bg (:25, :65).
        assert_eq!((l.figure().soft, d.figure().soft), (hex(0x1D5C47), hex(0x9FD3BB)));
        assert_eq!((l.hero().mark, d.hero().mark), (hex(0x0F3329), hex(0x1B4A3D)));
        assert_eq!((l.hero().glass_edge, d.hero().glass_edge), (l.border, d.border));
    }

    #[test]
    fn the_open_section_pill_reads_in_every_look() {
        for p in [Palette::light(), Palette::dark(), Palette::preview_light(), Palette::preview_dark()] {
            let h = p.hero();
            let c = contrast(h.pill_ink, h.pill);
            assert!(c >= 4.5, "pill words ({}, preview {}): {c:.2}", if p.dark { "dark" } else { "light" }, p.preview);
        }
        // Today's pill is unchanged: ink fill, the mark's ink on it.
        let (l, d) = (Palette::light().hero(), Palette::dark().hero());
        assert_eq!([l.pill, l.pill_ink, d.pill, d.pill_ink], [hex(0x1C1E21), hex(0xFFFFFF), hex(0xECEEF0), hex(0x15181B)]);
    }

    #[test]
    fn the_switch_is_off_unless_it_says_preview() {
        assert!(!from_env_value(None));
        for other in ["", "0", "1", "on", "true", "Preview", "PREVIEW", "preview ", "off"] {
            assert!(!from_env_value(Some(other)), "{other:?}");
        }
        assert!(from_env_value(Some("preview")));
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
    fn the_preview_words_read_on_every_ground_and_surface_they_sit_on() {
        let mut low = Vec::new();
        for p in [Palette::preview_light(), Palette::preview_dark()] {
            let mode = if p.dark { "dark" } else { "light" };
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
        }
        assert!(low.is_empty(), "under 4.5:1: {low:#?}");
    }
}
