//! The web app's frame and Overview colors (with `web.rs`). Every value is the
//! web's, read from the files named on each set (Acervus-PWA-app at bc2c1d4).
//! The brand spots follow the colour theme (`Brand`, the web's `--brand-*`
//! in palettes.css); Midnight's rail circle and + are Ocean (ocean.css).

use super::web::{ABYSS, DEEP_OCEAN, OCEAN};
use super::*;

/// One colour theme's brand spots (palettes.css `--brand-*`, `--m1`).
struct Brand {
    /// `--brand-base`, `--brand-light` (the brand on dark), `--brand-soft`, `--brand-on-deep`.
    base: u32,
    light: u32,
    soft: u32,
    on_deep: u32,
    /// `--brand-deep`'s three stops.
    deep: [u32; 3],
    /// `--brand-btn` and `--brand-seal` (top, bottom).
    btn: (u32, u32),
    /// `--brand-fab` (Midnight's + is Ocean instead).
    fab: (u32, u32),
    fab_shadow: u32,
    side_shadow: u32,
    /// `--brand-past` and `--brand-faint`, (light, dark).
    past: (u32, u32),
    faint: (u32, u32),
    /// `--m1`: the second series and the paid-back bar.
    m1: u32,
    /// The rail: (light, dark) ground and its icons.
    side_bg: (u32, u32),
    side_ink: u32,
}

const EMERALD: Brand = Brand {
    base: 0x0F3329,
    light: 0xA3E9C9,
    soft: 0xB9D6CB,
    on_deep: 0xCFE3DA,
    deep: [0x0D2C24, 0x11392F, 0x174A3C],
    btn: (0x1D5243, 0x0F3329),
    fab: (0x1E5B4E, 0x10362D),
    fab_shadow: 0x0A2B23,
    side_shadow: 0x061E18,
    past: (0xCFE5DA, 0x2B3A35),
    faint: (0x8FB3A5, 0x5F8A79),
    m1: 0x2A8C6E,
    side_bg: (0x0F3329, 0x0D2A22),
    side_ink: 0xB7CDC5,
};

const MIDNIGHT: Brand = Brand {
    base: 0x101D35,
    light: 0xA8BCD8,
    soft: 0xB9C6D8,
    on_deep: 0xCDD8E8,
    deep: [0x0C1628, 0x101D35, 0x1C2E4D],
    btn: (0x2A3F61, 0x101D35),
    fab: (0x2A3F61, 0x101D35),
    fab_shadow: 0x0A1428,
    side_shadow: 0x060E1E,
    past: (0xD3DCEA, 0x262E3A),
    faint: (0x8695AB, 0x5F6F87),
    m1: 0x4A6890,
    side_bg: (0x101D35, 0x0C1729),
    side_ink: 0xB9C6D8,
};

const GRAPHITE: Brand = Brand {
    base: 0x17191D,
    light: 0xC1C8D2,
    soft: 0xC1C8D2,
    on_deep: 0xD5DAE1,
    deep: [0x111214, 0x17191D, 0x2A2E35],
    btn: (0x3A3F48, 0x17191D),
    fab: (0x3A3F48, 0x17191D),
    fab_shadow: 0x0A0A0C,
    side_shadow: 0x08080A,
    past: (0xD9DCE1, 0x2C2E32),
    faint: (0x8E949D, 0x676C74),
    m1: 0x515967,
    side_bg: (0x17191D, 0x111214),
    side_ink: 0xC1C8D2,
};

/// The floating rail (`--side-*`, clean.css:32, :52, :72; side-nav.css).
#[derive(Clone, Copy)]
pub struct SideColors {
    pub bg: Hsla,
    pub ink: Hsla,
    pub hover: Hsla,
    /// The open section's circle and its glow.
    pub on_bg: Hsla,
    pub on_ink: Hsla,
    /// The hover ring and glow (mint at 22% and 40%).
    pub ring: Hsla,
    pub glow: Hsla,
    /// The rail's own shadow (`0 24px 48px -24px rgba(6,30,24,.55)`).
    pub shadow: Hsla,
    /// Badge dots: alert, waiting.
    pub alert: Hsla,
    pub waiting: Hsla,
    /// Tooltips beside the rail: the page's ink with the ground's color.
    pub tip_bg: Hsla,
    pub tip_ink: Hsla,
}

/// The Overview's header card, its light style (overview.css `.ov-head.light`):
/// flat, the page's surface, in every theme (Visual Evolution P1-2c).
#[derive(Clone, Copy)]
pub struct HeadColors {
    /// The first name after the greeting (Georgia italic).
    pub name: Hsla,
    /// The initials seal (160deg, #1d5243 to #0f3329) and its ink.
    pub seal_from: Hsla,
    pub seal_to: Hsla,
    pub seal_ink: Hsla,
    /// The business logo's light tile (160deg, #fbfaf6 to #ecebe4).
    pub logo_from: Hsla,
    pub logo_to: Hsla,
    /// Round tools and status icons on the card: their fill and ring.
    pub tool: Hsla,
    pub tool_ring: Hsla,
    /// A good status icon (#15803d / #4ade80).
    pub ok: Hsla,
}

/// The open page's row in the Settings list (`.st-row.sel`): Ocean in
/// Midnight (ocean.css), else the accent.
#[derive(Clone, Copy)]
pub struct SettingsSelected {
    pub bg: Hsla,
    pub name: Hsla,
    pub tile: Hsla,
    pub tile_ink: Hsla,
}

/// The Overview's welcome card, light or colored (the web's `.ov-head.light`
/// and `.ov-head.deep`, Settings › Appearance; Visual Evolution P1-5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WelcomeCard {
    /// Its ground, from top left to bottom right (one colour when light).
    pub ground: (Hsla, Hsla),
    pub text: Hsla,
    pub muted: Hsla,
    /// The first name after the greeting.
    pub name: Hsla,
    /// Round tools and status icons: fill, ring, hover.
    pub tool: Hsla,
    pub tool_ring: Hsla,
    pub tool_hover: Hsla,
    /// A good status icon.
    pub ok: Hsla,
    /// A status that needs you: its icon's fill, ink and ring, and its words.
    pub crit_fill: Hsla,
    pub crit_ink: Hsla,
    pub crit_ring: Option<Hsla>,
    /// The initials seal on the colored card: a soft white glass (top,
    /// bottom, edge); `None` keeps the theme's seal.
    pub glass_seal: Option<(Hsla, Hsla, Hsla)>,
}

/// The drawers' glass (the web's `.pp-glass` and `.pp-scrim`, profile-panel.css;
/// Visual Evolution P1-6). Windows can't blur what is behind a panel, so the
/// tint is stronger than the web's 76% (the owner's pick 5A: 92%).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassColors {
    /// The panel: the surface, a little see-through.
    pub tint: Hsla,
    /// The same with nothing left, for the edge that fades into the page.
    pub clear: Hsla,
    /// Rules, row hover and the open row (the ink at 8%).
    pub hair: Hsla,
    /// The window behind fades towards the page's ground (62%).
    pub fade: Hsla,
    /// The profile panel's pill of round tools (the surface at 55%).
    pub dock: Hsla,
}

/// The launch splash (the web's `#boot` in index.html, Visual Evolution
/// P1-4b): its ground and wash, the ring and name's ink, and the light that
/// sweeps across the name while the app is still loading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BootColors {
    pub ground: Hsla,
    /// The Mist as a two-colour wash and its angle (GPUI draws no radial
    /// glows; in dark the web's glow from below is a wash from the top).
    pub wash: (Hsla, Hsla, f32),
    pub ink: Hsla,
    pub lit: Hsla,
}

/// The floating + (side-nav.css, Option B).
#[derive(Clone, Copy)]
pub struct FabColors {
    pub from: Hsla,
    pub to: Hsla,
    pub ink: Hsla,
    pub shadow: Hsla,
    /// The hover glow (mint at 30% ring, 55% glow).
    pub ring: Hsla,
    pub glow: Hsla,
}

/// The redesigned pages' own colors (client-page.css, money-page.css,
/// portfolio-page.css): fixed greens the web keeps outside its tokens.
#[derive(Clone, Copy)]
pub struct PageColors {
    /// The client page's cover band (#0f3329 in both themes).
    pub cover: Hsla,
    /// The client's big initials circle: gradient and ink.
    pub face_from: Hsla,
    pub face_to: Hsla,
    pub face_ink: Hsla,
    /// Bars: this month and progress (`--cl-bar`), past months, a month still to come.
    pub bar: Hsla,
    pub bar_past: Hsla,
    pub bar_due: Hsla,
    /// "All on time" pill.
    pub ok_bg: Hsla,
    pub ok_ink: Hsla,
    /// Money's cash card: its gradient stops, label and line.
    pub cash_from: Hsla,
    pub cash_mid: Hsla,
    pub cash_to: Hsla,
    pub cash_label: Hsla,
    pub cash_line: Hsla,
    /// Portfolio: money in and out bars, a positive return.
    pub flow_in: Hsla,
    pub flow_out: Hsla,
    pub gain: Hsla,
    /// The lists' paid-back bar (`--m1`, both themes).
    pub paid_back: Hsla,
}

impl Palette {
    fn brand(&self) -> &'static Brand {
        match self.color_theme {
            ColorTheme::Midnight => &MIDNIGHT,
            ColorTheme::Emerald => &EMERALD,
            ColorTheme::Graphite => &GRAPHITE,
        }
    }

    /// The brand as ink: its base in light, its light shade in dark.
    fn brand_ink(&self) -> Hsla {
        let b = self.brand();
        hex(if self.dark { b.light } else { b.base })
    }

    pub fn pages(&self) -> PageColors {
        let d = self.dark;
        let b = self.brand();
        let pick = |(l, k): (u32, u32)| hex(if d { k } else { l });
        PageColors {
            cover: hex(b.base),
            face_from: hex(0xFFFFFF),
            face_to: hex(0xEEEEEA),
            face_ink: hex(0x1F2A26),
            bar: self.brand_ink(),
            bar_past: pick(b.past),
            bar_due: pick(b.faint),
            // "All on time" is a status: green in every theme.
            ok_bg: if d { hexa(0xA3E9C9, 0.12) } else { hex(0xE1F2EA) },
            ok_ink: if d { hex(0xA3E9C9) } else { hex(0x1F6B52) },
            cash_from: hex(b.deep[0]),
            cash_mid: hex(b.deep[1]),
            cash_to: hex(b.deep[2]),
            cash_label: hex(b.soft),
            cash_line: hex(b.on_deep),
            // Money in and a gain are green in every theme (portfolio-page.css
            // `.pg-kpi.lead b.pos`); the money-out bars are the brand.
            flow_in: if d { hex(0x4ADE80) } else { hex(0x1F7A5C) },
            flow_out: self.brand_ink(),
            gain: if d { hex(0xA3E9C9) } else { hex(0x1F6B52) },
            paid_back: hex(b.m1),
        }
    }

    pub fn side(&self) -> SideColors {
        let b = self.brand();
        // The open section's circle: Ocean with white in Midnight, else the
        // brand's light shade with its base.
        let (on_bg, on_ink, ring, glow) = match self.color_theme {
            ColorTheme::Midnight => (hex(OCEAN), hex(0xFFFFFF), hexa(OCEAN, 0.35), hexa(OCEAN, 0.45)),
            _ => (hex(b.light), hex(b.base), hexa(b.light, 0.22), hexa(b.light, 0.40)),
        };
        SideColors {
            bg: hex(if self.dark { b.side_bg.1 } else { b.side_bg.0 }),
            ink: hex(b.side_ink),
            hover: hexa(0xFFFFFF, 0.08),
            on_bg,
            on_ink,
            ring,
            glow,
            shadow: if self.dark { hexa(0x000000, 0.7) } else { hexa(b.side_shadow, 0.55) },
            alert: hex(0xF87171),
            waiting: hex(0xE9B35C),
            tip_bg: self.text,
            tip_ink: self.ground,
        }
    }

    pub fn settings_selected(&self) -> SettingsSelected {
        match (self.color_theme, self.dark) {
            (ColorTheme::Midnight, false) => {
                SettingsSelected { bg: hexa(OCEAN, 0.08), name: hex(OCEAN), tile: hex(OCEAN), tile_ink: hex(0xFFFFFF) }
            }
            (ColorTheme::Midnight, true) => {
                SettingsSelected { bg: hexa(0x5CB3E4, 0.10), name: hex(0x5CB3E4), tile: hex(OCEAN), tile_ink: hex(0xFFFFFF) }
            }
            _ => SettingsSelected { bg: self.accent_tint, name: self.accent_text, tile: self.accent, tile_ink: self.on_accent },
        }
    }

    /// The splash in the colour theme, Midnight while signed out (the web
    /// keeps `.auth` Midnight too).
    pub fn boot(&self) -> BootColors {
        let theme = if self.web_cards { self.color_theme } else { ColorTheme::Midnight };
        let boot = |ground: u32, wash: (u32, u32, f32), ink: u32, lit: u32| BootColors {
            ground: hex(ground),
            wash: (hex(wash.0), hex(wash.1), wash.2),
            ink: hex(ink),
            lit: hex(lit),
        };
        match (theme, self.dark) {
            (ColorTheme::Midnight, false) => boot(0xEEF1F5, (0xEBEFF5, 0xF3F3F6, 110.), 0x101D35, 0x4A6890),
            (ColorTheme::Midnight, true) => boot(0x0E1012, (0x0F1216, 0x0F1012, 110.), 0xFFFFFF, 0xA8BCD8),
            (ColorTheme::Emerald, false) => boot(0xEDF0EC, (0xE0EBE5, 0xF5EFE8, 110.), 0x0F3329, 0x1F8A66),
            (ColorTheme::Emerald, true) => boot(0x0E1012, (0x0E1012, 0x112A22, 180.), 0xFFFFFF, 0xA3E9C9),
            (ColorTheme::Graphite, false) => boot(0xF1F2F4, (0xE3E5E9, 0xF2F0ED, 110.), 0x17191D, 0x515967),
            (ColorTheme::Graphite, true) => boot(0x0E1012, (0x0E1012, 0x1F2125, 180.), 0xFFFFFF, 0xC1C8D2),
        }
    }

    /// The welcome card, light (a plain card) or colored in the theme's deep
    /// colour with light words, the same in light and dark mode.
    pub fn welcome_card(&self, colored: bool) -> WelcomeCard {
        let hc = self.head();
        if !colored {
            return WelcomeCard {
                ground: (self.surface, self.surface),
                text: self.text,
                muted: self.muted,
                name: hc.name,
                tool: hc.tool,
                tool_ring: hc.tool_ring,
                tool_hover: self.hover,
                ok: hc.ok,
                crit_fill: self.negative_tint,
                crit_ink: self.negative,
                crit_ring: None,
                glass_seal: None,
            };
        }
        let b = self.brand();
        let white = |a: f32| hexa(0xFFFFFF, a);
        WelcomeCard {
            // GPUI's gradient has two stops: the deep colour's ends.
            ground: (hex(b.deep[0]), hex(b.deep[2])),
            text: hex(0xFFFFFF),
            muted: hex(b.soft),
            name: hex(0xF2C6A6),
            tool: white(0.10),
            tool_ring: white(0.16),
            tool_hover: white(0.18),
            ok: hex(b.light),
            crit_fill: hexa(0xF87171, 0.16),
            crit_ink: hex(0xFECACA),
            crit_ring: Some(hexa(0xF87171, 0.4)),
            glass_seal: Some((white(0.16), white(0.04), white(0.14))),
        }
    }

    /// The quick look's dim over the page (the web's `--tour-dim`, P1-10a):
    /// deep navy at 55% in every theme, so the lit part stands out.
    pub fn tour_dim(&self) -> Hsla {
        Hsla { a: 0.55, ..hex(0x080E1A) }
    }

    /// The drawers' glass in this theme.
    pub fn glass(&self) -> GlassColors {
        let see = |c: Hsla, a: f32| Hsla { a, ..c };
        GlassColors {
            tint: see(self.surface, 0.92),
            clear: see(self.surface, 0.0),
            hair: see(self.text, 0.08),
            fade: see(self.ground, 0.62),
            dock: see(self.surface, 0.55),
        }
    }

    pub fn head(&self) -> HeadColors {
        if self.dark {
            HeadColors {
                name: hex(0xF2C6A6),
                seal_from: hex(self.brand().btn.0),
                seal_to: hex(self.brand().btn.1),
                seal_ink: hex(0xF5F5F0),
                logo_from: hex(0xFBFAF6),
                logo_to: hex(0xECEBE4),
                tool: self.surface,
                tool_ring: self.border,
                ok: hex(0x4ADE80),
            }
        } else {
            HeadColors {
                name: hex(0x9A5B33),
                seal_from: hex(self.brand().btn.0),
                seal_to: hex(self.brand().btn.1),
                seal_ink: hex(0xF5F5F0),
                logo_from: hex(0xFBFAF6),
                logo_to: hex(0xECEBE4),
                tool: self.surface,
                tool_ring: self.border,
                ok: hex(0x15803D),
            }
        }
    }

    pub fn fab(&self) -> FabColors {
        let b = self.brand();
        if self.color_theme == ColorTheme::Midnight {
            // Ocean (ocean.css): darker in light, the brighter pearl in dark.
            return FabColors {
                from: if self.dark { hex(0x2A93CC) } else { hex(0x1D6F9F) },
                to: if self.dark { hex(DEEP_OCEAN) } else { hex(ABYSS) },
                ink: hex(0xFFFFFF),
                shadow: if self.dark { hexa(0x000000, 0.5) } else { hexa(ABYSS, 0.55) },
                ring: hexa(OCEAN, 0.20),
                glow: hexa(OCEAN, 0.45),
            };
        }
        FabColors {
            from: hex(b.fab.0),
            to: hex(b.fab.1),
            ink: hex(0xFFFFFF),
            shadow: if self.dark { hexa(0x000000, 0.45) } else { hexa(b.fab_shadow, 0.24) },
            ring: hexa(b.light, 0.30),
            glow: hexa(b.light, 0.55),
        }
    }

    /// Today in the week strip (overview.css `.ov-cal-days span.on`): Deep
    /// Emerald with white in light, mint with Deep Emerald in dark. Returns
    /// (fill, day number, weekday, dot).
    pub fn week_today(&self) -> (Hsla, Hsla, Hsla, Hsla) {
        let b = self.brand();
        if self.dark {
            (hex(b.light), hex(b.base), hex(b.base), hex(b.base))
        } else {
            (hex(b.base), hex(0xFFFFFF), hex(b.soft), hex(b.light))
        }
    }

    /// Money in and out in the Payments feed (overview-cards.css `.amt`).
    pub fn feed_money(&self) -> (Hsla, Hsla) {
        if self.dark { (hex(0x4ADE80), hex(0xF87171)) } else { (hex(0x15803D), hex(0xC81E1E)) }
    }

    /// The selected tab's underline in the Payments feed and the receipt
    /// button's fill (Deep Emerald; mint in dark).
    pub fn emerald(&self) -> Hsla {
        self.brand_ink()
    }

    /// The receipt button's gradient (`--brand-btn`, 180deg).
    pub fn emerald_button(&self) -> (Hsla, Hsla) {
        let b = self.brand();
        (hex(b.btn.0), hex(b.btn.1))
    }

    /// A colour theme's little preview in Settings › Appearance (settings-page.css
    /// `.pal-*`): its rail, its page and a dot of its color, the same in light and dark.
    pub fn theme_chip(theme: ColorTheme) -> (Hsla, Hsla, Hsla) {
        match theme {
            ColorTheme::Midnight => (hex(0x101D35), hex(0xEEF1F5), hex(0x4A6890)),
            ColorTheme::Emerald => (hex(0x0F3329), hex(0xEDF0EC), hex(0x1F8A66)),
            ColorTheme::Graphite => (hex(0x17191D), hex(0xF1F2F4), hex(0x515967)),
        }
    }

    /// The client page's dark pill buttons (`.cl-btn.dark`): Ocean's Pearl in
    /// Midnight (ocean.css), the brand's button otherwise. The web's Pearl
    /// starts at #1A7FB8 (4.4:1 under white words); two stops here, so it
    /// starts at Ocean's hover, #0A78B3 (4.8:1).
    pub fn pill_button(&self) -> (Hsla, Hsla) {
        if self.color_theme == ColorTheme::Midnight { (hex(0x0A78B3), hex(DEEP_OCEAN)) } else { self.emerald_button() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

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

    /// `over` drawn on `under` (an opaque colour).
    fn over(top: Hsla, under: Hsla) -> Hsla {
        let (a, b) = (Rgba::from(top), Rgba::from(under));
        let m = |x: f32, y: f32| x * a.a + y * (1. - a.a);
        Rgba { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: 1. }.into()
    }

    /// The drawers' words read on their glass whatever shows through it
    /// (pure black or white behind the faded window), in every theme.
    #[test]
    fn the_drawers_glass_reads_over_anything() {
        for theme in [ColorTheme::Midnight, ColorTheme::Emerald, ColorTheme::Graphite] {
            for dark in [false, true] {
                let p = Palette::web(theme, dark);
                let g = p.glass();
                for behind in [hex(0x000000), hex(0xFFFFFF)] {
                    let ground = over(g.tint, over(g.fade, behind));
                    for (what, ink) in [("text", p.text), ("muted", p.muted)] {
                        let c = contrast(ink, ground);
                        assert!(c >= 4.5, "{theme:?} dark={dark} {what} over {behind:?}: {c}");
                    }
                }
                assert_eq!((g.tint.a, g.clear.a), (0.92, 0.0));
            }
        }
    }

    /// The rest of what sits on something see-through (P1-12b, the owner's
    /// pick 1A): on the drawers' glass, whatever shows through it, the Team's
    /// "online" words and initials (4.5:1), the status dots and device icons
    /// (3:1, marks not words) and the dock's icons on their pill; on the tour
    /// card, its tinted chip, numbers and "Must do" (the card itself is solid,
    /// so nothing reads on the dim).
    #[test]
    fn words_read_on_the_see_through_layers() {
        let mut low = Vec::new();
        for p in six() {
            let mode = format!("{} {}", p.color_theme.key(), if p.dark { "dark" } else { "light" });
            let mut check = |what: &str, ink: Hsla, under: Hsla, min: f32| {
                let c = contrast(ink, under);
                if c < min {
                    low.push(format!("{mode} {what}: {c:.2}"));
                }
            };
            let g = p.glass();
            for behind in [hex(0x000000), hex(0xFFFFFF)] {
                let glass = over(g.tint, over(g.fade, behind));
                check("online words on glass", p.positive, glass, 4.5);
                check("initials on glass", p.accent_text, over(p.accent_tint, glass), 4.5);
                for (what, mark) in [("faint", p.faint), ("negative", p.negative), ("warning", p.warning), ("info", p.info)] {
                    check(&format!("{what} dot on glass"), mark, glass, 3.0);
                }
                check("dock icons", p.text, over(g.dock, glass), 4.5);
            }
            check("tour chip and numbers", p.accent_text, over(p.accent_tint, p.surface), 4.5);
            check("tour Must do", p.warning, over(p.warning_tint, p.surface), 4.5);
        }
        assert!(low.is_empty(), "too faint: {low:#?}");
    }

    #[test]
    fn the_colored_welcome_card_reads_in_every_theme() {
        for theme in [ColorTheme::Midnight, ColorTheme::Emerald, ColorTheme::Graphite] {
            for dark in [false, true] {
                let p = Palette::web(theme, dark);
                let w = p.welcome_card(true);
                for ground in [w.ground.0, w.ground.1] {
                    for (what, ink) in [("text", w.text), ("muted", w.muted), ("name", w.name), ("crit", w.crit_ink), ("ok", w.ok)] {
                        assert!(contrast(ink, ground) >= 4.5, "{theme:?} dark={dark}: {what} {}", contrast(ink, ground));
                    }
                }
                // Light is the plain card it always was.
                let l = p.welcome_card(false);
                assert_eq!((l.ground, l.text, l.glass_seal), ((p.surface, p.surface), p.text, None));
            }
        }
        assert_eq!(Palette::web(ColorTheme::Midnight, false).welcome_card(true).ground, (hex(0x0C1628), hex(0x1C2E4D)));
    }

    #[test]
    fn the_splash_takes_the_colour_theme_and_reads_on_its_wash() {
        let midnight = Palette::web(ColorTheme::Midnight, false).boot();
        assert_eq!((midnight.ground, midnight.ink), (hex(0xEEF1F5), hex(0x101D35)));
        // Signed out it is Midnight, whatever the person picked.
        assert_eq!(Palette::signed_out(false).boot(), midnight);
        assert_eq!(Palette::signed_out(true).boot(), Palette::web(ColorTheme::Midnight, true).boot());
        for theme in [ColorTheme::Midnight, ColorTheme::Emerald, ColorTheme::Graphite] {
            for dark in [false, true] {
                let b = Palette::web(theme, dark).boot();
                for ground in [b.ground, b.wash.0, b.wash.1] {
                    assert!(contrast(b.ink, ground) >= 4.5, "{theme:?} dark={dark}: the name reads");
                    assert!(contrast(b.lit, ground) >= 3.0, "{theme:?} dark={dark}: the sweep's light shows");
                }
            }
        }
    }

    #[test]
    fn the_rail_follows_the_web() {
        let l = Palette::light().side();
        let d = Palette::dark().side();
        assert_eq!([l.bg, d.bg, l.on_bg, l.ink], [hex(0x0F3329), hex(0x0D2A22), hex(0xA3E9C9), hex(0xB7CDC5)]);
    }

    fn six() -> impl Iterator<Item = Palette> {
        ColorTheme::ALL.into_iter().flat_map(|t| [Palette::web(t, false), Palette::web(t, true)])
    }

    #[test]
    fn rail_icons_read_on_the_rail() {
        for p in six() {
            let s = p.side();
            let name = format!("{} dark {}", p.color_theme.key(), p.dark);
            assert!(contrast(s.ink, s.bg) >= 4.5, "rail icons, {name}");
            assert!(contrast(s.on_ink, s.on_bg) >= 4.5, "open section, {name}");
            // The + is a glyph, not words: 3:1 (WCAG 1.4.11) at its lightest
            // corner (Midnight dark's #2A93CC, the web's own).
            let f = p.fab();
            assert!(contrast(f.ink, f.from) >= 3.0 && contrast(f.ink, f.to) >= 4.5, "the +, {name}");
            // White words on the pill buttons.
            let (a, b) = p.pill_button();
            assert!(contrast(f.ink, a) >= 4.5 && contrast(f.ink, b) >= 4.5, "pill buttons, {name}");
            // Today in the week strip.
            let (fill, day, _, _) = p.week_today();
            assert!(contrast(day, fill) >= 4.5, "today, {name}");
        }
    }

    #[test]
    fn the_selected_settings_row_reads_in_every_theme() {
        for p in six() {
            let s = p.settings_selected();
            // The row's fill sits on the list's surface.
            let ground = crate::ui::kit::interact::mix(p.surface, Hsla { a: 1.0, ..s.bg }, s.bg.a);
            assert!(contrast(s.name, ground) >= 4.5, "name, {:?} dark {}", p.color_theme, p.dark);
            assert!(contrast(s.tile_ink, s.tile) >= 3.0, "icon, {:?} dark {}", p.color_theme, p.dark);
        }
        assert_eq!(Palette::web(ColorTheme::Midnight, false).settings_selected().name, hex(OCEAN));
    }

    #[test]
    fn the_brand_spots_follow_the_colour_theme() {
        let m = Palette::web(ColorTheme::Midnight, false);
        assert_eq!([m.side().bg, m.side().on_bg, m.side().on_ink], [hex(0x101D35), hex(OCEAN), hex(0xFFFFFF)]);
        assert_eq!(m.fab().to, hex(ABYSS));
        assert_eq!(m.emerald_button(), (hex(0x2A3F61), hex(0x101D35)));
        assert_eq!(m.pages().cover, hex(0x101D35));
        let g = Palette::web(ColorTheme::Graphite, true);
        assert_eq!([g.side().bg, g.side().on_bg, g.side().on_ink], [hex(0x111214), hex(0xC1C8D2), hex(0x17191D)]);
        assert_eq!(g.pages().paid_back, hex(0x515967));
        // Emerald keeps the values it had.
        let e = Palette::light();
        assert_eq!(e.emerald_button(), (hex(0x1D5243), hex(0x0F3329)));
        assert_eq!(e.pill_button(), e.emerald_button());
        assert_eq!((e.pages().gain, e.pages().flow_out), (hex(0x1F6B52), hex(0x0F3329)));
        // Statuses and a gain are green in every theme.
        assert_eq!(m.pages().ok_ink, e.pages().ok_ink);
        assert_eq!((m.pages().gain, g.pages().gain), (e.pages().gain, Palette::dark().pages().gain));
        assert_eq!(m.pill_button(), (hex(0x0A78B3), hex(DEEP_OCEAN)));
        assert_eq!(m.feed_money(), e.feed_money());
    }

    #[test]
    fn feed_amounts_read_on_their_rows() {
        for p in six() {
            let (inflow, outflow) = p.feed_money();
            assert!(contrast(inflow, p.raised) >= 4.5);
            assert!(contrast(outflow, p.raised) >= 4.5);
        }
    }
}
