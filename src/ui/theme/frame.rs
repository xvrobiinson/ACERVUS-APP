//! The web app's frame and Overview colors for the native Overview prototype
//! (debug preview only, like the rest of `preview.rs`). Every value is the
//! web's, read from the files named on each set (Acervus-PWA-app at bc2c1d4).

use super::*;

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

/// The Overview's header card, its light style (overview.css `.ov-head.light`).
#[derive(Clone, Copy)]
pub struct HeadColors {
    /// The card's wash, as stops (a GPUI gradient has two stops; layers make
    /// more): from, middle at `mid_at`, to.
    pub from: Hsla,
    pub mid: Hsla,
    pub mid_at: f32,
    pub to: Hsla,
    pub angle: f32,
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

/// The Emerald theme switch in one state (theme-switch.css): off is light
/// mode, on is dark mode.
#[derive(Clone, Copy)]
pub struct SwitchColors {
    pub rim: Hsla,
    pub rim_edge: Hsla,
    pub rim_glow: Hsla,
    pub rim_shade: Hsla,
    pub track_from: Hsla,
    pub track_to: Hsla,
    pub track_edge: Hsla,
    pub knob_from: Hsla,
    pub knob_to: Hsla,
    pub knob_edge: Hsla,
    pub knob_glow: Hsla,
    pub knob_shade: Hsla,
    pub star: Hsla,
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
    pub fn pages(&self) -> PageColors {
        let d = self.dark;
        PageColors {
            cover: hex(0x0F3329),
            face_from: hex(0xFFFFFF),
            face_to: hex(0xEEEEEA),
            face_ink: hex(0x1F2A26),
            bar: if d { hex(0xA3E9C9) } else { hex(0x0F3329) },
            bar_past: if d { hex(0x2B3A35) } else { hex(0xCFE5DA) },
            bar_due: if d { hex(0x5F8A79) } else { hex(0x8FB3A5) },
            ok_bg: if d { hexa(0xA3E9C9, 0.12) } else { hex(0xE1F2EA) },
            ok_ink: if d { hex(0xA3E9C9) } else { hex(0x1F6B52) },
            cash_from: hex(0x0D2C24),
            cash_mid: hex(0x11392F),
            cash_to: hex(0x174A3C),
            cash_label: hex(0xB9D6CB),
            cash_line: hex(0xCFE3DA),
            flow_in: if d { hex(0x4ADE80) } else { hex(0x1F7A5C) },
            flow_out: if d { hex(0xA3E9C9) } else { hex(0x0F3329) },
            gain: if d { hex(0xA3E9C9) } else { hex(0x1F6B52) },
            paid_back: hex(0x2A8C6E),
        }
    }

    /// The switch showing `on` (dark mode chosen) or off.
    pub fn emerald_switch(on: bool) -> SwitchColors {
        let primary = hex(0x10B981);
        if on {
            SwitchColors {
                rim: hex(0x161918),
                rim_edge: hex(0x2C3230),
                rim_glow: hexa(0x10B981, 0.30),
                rim_shade: hexa(0x10B981, 0.12),
                track_from: hex(0x0E3B2B),
                track_to: hex(0x0C0C0C),
                track_edge: hex(0x2F6F5A),
                knob_from: hex(0x047857),
                knob_to: primary,
                knob_edge: primary,
                knob_glow: primary,
                knob_shade: hexa(0x000000, 0.22),
                star: hex(0xE8F5EF),
            }
        } else {
            SwitchColors {
                rim: hex(0xF8F8F5),
                rim_edge: hex(0xC0C0C0),
                rim_glow: hexa(0x10B981, 0.14),
                rim_shade: hexa(0x101814, 0.08),
                track_from: hex(0xEEF1EF),
                track_to: hex(0xEEF1EF),
                track_edge: hex(0xD3D8D5),
                knob_from: hex(0xFFFFFF),
                knob_to: hex(0xE2E6E4),
                knob_edge: hex(0xC9CFCC),
                knob_glow: hexa(0x10B981, 0.75),
                knob_shade: hexa(0x101814, 0.2),
                star: hex(0x56625D),
            }
        }
    }

    pub fn side(&self) -> SideColors {
        SideColors {
            bg: if self.dark { hex(0x0D2A22) } else { hex(0x0F3329) },
            ink: hex(0xB7CDC5),
            hover: hexa(0xFFFFFF, 0.08),
            on_bg: hex(0xA3E9C9),
            on_ink: hex(0x0F3329),
            ring: hexa(0xA3E9C9, 0.22),
            glow: hexa(0xA3E9C9, 0.40),
            shadow: if self.dark { hexa(0x000000, 0.7) } else { hexa(0x061E18, 0.55) },
            alert: hex(0xF87171),
            waiting: hex(0xE9B35C),
            tip_bg: self.text,
            tip_ink: self.ground,
        }
    }

    pub fn head(&self) -> HeadColors {
        if self.dark {
            HeadColors {
                from: hex(0x1B1F1D),
                mid: hex(0x151918),
                mid_at: 0.60,
                to: hex(0x13201B),
                angle: 115.,
                name: hex(0xF2C6A6),
                seal_from: hex(0x1D5243),
                seal_to: hex(0x0F3329),
                seal_ink: hex(0xF5F5F0),
                logo_from: hex(0xFBFAF6),
                logo_to: hex(0xECEBE4),
                tool: self.surface,
                tool_ring: self.border,
                ok: hex(0x4ADE80),
            }
        } else {
            HeadColors {
                from: hex(0xFFFFFF),
                mid: hex(0xD6EDE2),
                mid_at: 0.72,
                to: hex(0xA8D9C7),
                angle: 100.,
                name: hex(0x9A5B33),
                seal_from: hex(0x1D5243),
                seal_to: hex(0x0F3329),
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
        FabColors {
            from: hex(0x1E5B4E),
            to: hex(0x10362D),
            ink: hex(0xFFFFFF),
            shadow: if self.dark { hexa(0x000000, 0.45) } else { hexa(0x0A2B23, 0.24) },
            ring: hexa(0xA3E9C9, 0.30),
            glow: hexa(0xA3E9C9, 0.55),
        }
    }

    /// Today in the week strip (overview.css `.ov-cal-days span.on`): Deep
    /// Emerald with white in light, mint with Deep Emerald in dark. Returns
    /// (fill, day number, weekday, dot).
    pub fn week_today(&self) -> (Hsla, Hsla, Hsla, Hsla) {
        if self.dark {
            (hex(0xA3E9C9), hex(0x0F3329), hex(0x0F3329), hex(0x0F3329))
        } else {
            (hex(0x0F3329), hex(0xFFFFFF), hex(0xB9D6CB), hex(0xA3E9C9))
        }
    }

    /// Money in and out in the Payments feed (overview-cards.css `.amt`).
    pub fn feed_money(&self) -> (Hsla, Hsla) {
        if self.dark { (hex(0x4ADE80), hex(0xF87171)) } else { (hex(0x15803D), hex(0xC81E1E)) }
    }

    /// The selected tab's underline in the Payments feed and the receipt
    /// button's fill (Deep Emerald; mint in dark).
    pub fn emerald(&self) -> Hsla {
        if self.dark { hex(0xA3E9C9) } else { hex(0x0F3329) }
    }

    /// The receipt button's gradient (180deg, #1d5243 to #0f3329).
    pub fn emerald_button(&self) -> (Hsla, Hsla) {
        (hex(0x1D5243), hex(0x0F3329))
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

    #[test]
    fn the_rail_follows_the_web() {
        let l = Palette::preview_light().side();
        let d = Palette::preview_dark().side();
        assert_eq!([l.bg, d.bg, l.on_bg, l.ink], [hex(0x0F3329), hex(0x0D2A22), hex(0xA3E9C9), hex(0xB7CDC5)]);
    }

    #[test]
    fn rail_icons_read_on_the_rail() {
        for p in [Palette::preview_light(), Palette::preview_dark()] {
            let s = p.side();
            assert!(contrast(s.ink, s.bg) >= 4.5, "rail icons");
            assert!(contrast(s.on_ink, s.on_bg) >= 4.5, "open section");
        }
    }

    #[test]
    fn feed_amounts_read_on_their_rows() {
        for p in [Palette::preview_light(), Palette::preview_dark()] {
            let (inflow, outflow) = p.feed_money();
            assert!(contrast(inflow, p.raised) >= 4.5);
            assert!(contrast(outflow, p.raised) >= 4.5);
        }
    }
}
