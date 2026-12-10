//! Design tokens. Every color, size and radius in the UI comes from here.
//!
//! Light is the reference theme. Grey text tiers are tuned to stay at or
//! above 4.5:1 on white and on the app ground. Status hues are darker than
//! their fill tints so text stays legible.

use gpui_kit::*;

use crate::services::settings::{ColorTheme, ThemePref};

mod frame;
mod web;

pub use frame::{BootColors, FabColors, GlassColors, HeadColors, PageColors, SettingsSelected, SideColors, WelcomeCard};
pub use web::PressColors;

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub ground: Hsla,
    pub surface: Hsla,
    /// Top of a card's face; cards shade from this down to `surface`
    /// (the same color in light mode, a touch lighter in dark).
    pub surface_top: Hsla,
    pub raised: Hsla,
    pub hover: Hsla,
    pub active: Hsla,
    pub border: Hsla,
    pub rule: Hsla,
    pub control: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_tint: Hsla,
    pub accent_text: Hsla,
    pub on_accent: Hsla,
    pub positive: Hsla,
    pub positive_tint: Hsla,
    pub warning: Hsla,
    pub warning_tint: Hsla,
    /// Amber as a fill (bars), lighter than the words' amber in light.
    pub warning_fill: Hsla,
    pub negative: Hsla,
    pub negative_tint: Hsla,
    /// Icon chips that tell stats apart. Never a money state.
    pub info: Hsla,
    pub info_tint: Hsla,
    /// Loan statuses (owner's Option A, 2026-11-11): one color per status
    /// everywhere, a fill for bars and a darker shade for words where light
    /// needs it. On time is the graphite; paid off is `positive`.
    pub st_ok: Hsla,
    /// Due today: a stronger amber than due soon (owner pick D1, 2026-12-01).
    pub st_today: Hsla,
    pub st_soon: Hsla,
    pub st_late: Hsla,
    pub st_later: Hsla,
    pub st_gone: Hsla,
    pub st_ok_ink: Hsla,
    pub st_today_ink: Hsla,
    pub st_soon_ink: Hsla,
    pub st_late_ink: Hsla,
    pub st_later_ink: Hsla,
    pub st_gone_ink: Hsla,
    pub neutral_tint: Hsla,
    pub grid: Hsla,
    pub chart_reference: Hsla,
    pub chart_secondary: Hsla,
    pub shadow: Hsla,
    /// Opaque ink every elevation layer is cut from; `shadow_gain` scales
    /// its alpha so dark surfaces, which swallow shadows, still lift.
    pub shadow_ink: Hsla,
    pub shadow_gain: f32,
    /// Hairline of light along the top edge of raised surfaces.
    pub highlight: Hsla,
    /// The launch splash (kit::Splash).
    pub splash: SplashColors,
    /// A soft two-color wash under the signed-out screens (from, to); none
    /// draws the plain ground.
    pub wash: Option<(Hsla, Hsla)>,
    /// The web's card look (24px corners, its shadows, the green header
    /// marks): every signed-in palette. `false` only for the signed-out
    /// screens, which keep the clean look's shadows (V1, 0.16.2).
    pub web_cards: bool,
    /// The colour theme these colors are (Midnight, Emerald, Graphite): the
    /// brand spots and the Ocean on things you press follow it
    /// (`theme/frame.rs`, `Palette::primary`). Emerald for the signed-out
    /// screens and the clean look's base.
    pub color_theme: ColorTheme,
    pub dark: bool,
}

/// The launch splash (Orbit, 2026-11-05): the hero picture behind the
/// black tile, the white ring and dot, the name and a line.
#[derive(Clone, Copy, Debug)]
pub struct SplashColors {
    /// The ground: white in light, under the streaks picture in dark.
    pub base: Hsla,
    pub tile: Hsla,
    /// A thin line around the tile (dark only, so it shows on black).
    pub tile_line: Option<Hsla>,
    pub ring: Hsla,
    pub ink: Hsla,
    pub sub: Hsla,
    pub track: Hsla,
}

impl SplashColors {
    fn light() -> Self {
        Self {
            // A plain white ground in light mode, the clean look (owner
            // 2026-11-11); dark keeps the streaks picture.
            base: hex(0xFFFFFF),
            tile: hex(0x000000),
            tile_line: None,
            ring: hex(0xFFFFFF),
            ink: hex(0x1D2024),
            sub: hexa(0x1D2024, 0.72),
            track: hexa(0x1D2024, 0.16),
        }
    }

    fn dark() -> Self {
        Self {
            base: hex(0x040405),
            tile: hex(0x000000),
            tile_line: Some(hexa(0xFFFFFF, 0.16)),
            ring: hex(0xFFFFFF),
            ink: hex(0xF1F2F3),
            sub: hexa(0xF1F2F3, 0.7),
            track: hexa(0xFFFFFF, 0.14),
        }
    }
}

fn hex(v: u32) -> Hsla {
    rgb(v).into()
}

fn hexa(v: u32, a: f32) -> Hsla {
    let mut c: Hsla = rgb(v).into();
    c.a = a;
    c
}

/// The hero (2026-11-06, the web's look): the words and glass cards drawn
/// over the fog (light) or the streaks (dark).
#[derive(Clone, Copy, Debug)]
pub struct HeroColors {
    pub ink: Hsla,
    pub mute: Hsla,
    /// The glass cards and pills: their fill and their edge.
    pub glass: Hsla,
    pub glass_edge: Hsla,
    pub glass_hover: Hsla,
    /// A line under the nav row.
    pub rule: Hsla,
    /// Overdue on the hero: red words, readable on the fog.
    pub bad: Hsla,
    pub good: Hsla,
    /// The business's initials square when it has no logo.
    pub mark: Hsla,
    pub mark_ink: Hsla,
    /// The open section pill: its fill and the words on it.
    pub pill: Hsla,
    pub pill_ink: Hsla,
}

/// Notification badges (`kit::Badge`): solid fills with white numbers, the
/// same in light and dark (white reads 5:1 or better on each).
#[derive(Clone, Copy, Debug)]
pub struct BadgeColors {
    /// Something is late.
    pub alert: Hsla,
    /// Someone is waiting on you.
    pub waiting: Hsla,
    /// News.
    pub info: Hsla,
    pub on: Hsla,
}

impl Palette {
    pub fn badge(&self) -> BadgeColors {
        BadgeColors { alert: hex(0xC03A3A), waiting: hex(0xB45309), info: hex(0x2F6DB5), on: hex(0xFFFFFF) }
    }
}

/// The hero figure cards (2026-11-06, option A): solid, the panel's own
/// surface (white in light, the panel's slate in dark) with its words, so
/// they match the cards below.
#[derive(Clone, Copy, Debug)]
pub struct FigureColors {
    pub fill: Hsla,
    pub edge: Hsla,
    pub ink: Hsla,
    pub mute: Hsla,
    /// The big figure's cents.
    pub cents: Hsla,
    pub good: Hsla,
    /// Available interest's amount: a quiet green, plain ink on the
    /// signed-out screens.
    pub soft: Hsla,
    pub bad: Hsla,
}

impl Palette {
    pub fn figure(&self) -> FigureColors {
        FigureColors {
            fill: self.surface,
            edge: self.card_edge(),
            ink: self.text,
            mute: self.muted,
            cents: self.muted,
            good: self.positive,
            soft: self.soft_positive(),
            bad: self.negative,
        }
    }

    /// The clean look (2026-11-09, the owner's pick from a drawing): the
    /// header sits on the plain page, so its words are the page's and its
    /// pills (search, the sections, the bell) are white (dark grey in dark)
    /// with a thin edge.
    pub fn hero(&self) -> HeroColors {
        HeroColors {
            ink: self.text,
            mute: self.muted,
            glass: self.surface,
            glass_edge: match (self.web_cards, self.dark) {
                (true, _) => self.border,
                (false, true) => hex(0x2C3035),
                (false, false) => hex(0xE6E6E3),
            },
            glass_hover: self.hover,
            rule: self.border,
            bad: self.negative,
            good: self.positive,
            mark: if self.web_cards { self.mark_tile() } else { self.text },
            mark_ink: match (self.web_cards, self.dark) {
                (true, _) => match self.color_theme {
                    ColorTheme::Emerald => hex(0xF5F5F0),
                    ColorTheme::Midnight => hex(0xF5F6F8),
                    ColorTheme::Graphite => hex(0xF5F5F6),
                },
                (false, true) => hex(0x15181B),
                (false, false) => hex(0xFFFFFF),
            },
            // Signed out: ink fill with the mark's ink. Signed in: the accent and its
            // own ink (the ink fill and F5F5F0 words were the same color in dark).
            pill: if self.web_cards { self.accent } else { self.text },
            pill_ink: if self.web_cards { self.on_accent } else { if self.dark { hex(0x15181B) } else { hex(0xFFFFFF) } },
        }
    }

    /// The clean look's light colors (2026-11-09): only the base of the
    /// web's colors and of the signed-out screens now.
    fn clean_light() -> Self {
        Self {
            // The clean look (2026-11-09): a warm light grey page, white cards.
            ground: hex(0xF2F2F0),
            surface: hex(0xFFFFFF),
            surface_top: hex(0xFFFFFF),
            raised: hex(0xF6F6F4),
            hover: hex(0xF0F0EE),
            active: hex(0xE9E9E6),
            border: hex(0xECECE9),
            rule: hex(0xF0F0EE),
            control: hex(0xD6D7D4),
            text: hex(0x1C1E21),
            muted: hex(0x5E6369),
            // 5:1 on white (was 3.9:1, under the 4.5:1 small text needs).
            faint: hex(0x6B7177),
            accent: hex(0x1C1E21),
            accent_hover: hex(0x33373B),
            accent_tint: hex(0xECEEF0),
            accent_text: hex(0x25282B),
            on_accent: hex(0xFFFFFF),
            positive: hex(0x17784E),
            positive_tint: hex(0xE3F3EB),
            warning: hex(0x8F5A00),
            warning_tint: hex(0xFBF0DC),
            warning_fill: hex(0xE0A040),
            negative: hex(0xC03A3A),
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
            neutral_tint: hex(0xEEF0F2),
            grid: hex(0xEEF0F2),
            chart_reference: hex(0x8A9096),
            chart_secondary: hex(0x17784E),
            shadow: hexa(0x141E32, 0.045),
            shadow_ink: hex(0x0F1A2E),
            shadow_gain: 1.0,
            highlight: hexa(0xFFFFFF, 0.0),
            splash: SplashColors::light(),
            wash: None,
            web_cards: false,
            color_theme: ColorTheme::Emerald,
            dark: false,
        }
    }

    /// The clean look's dark colors: only a base now (see `clean_light`).
    fn clean_dark() -> Self {
        Self {
            ground: hex(0x0E1012),
            surface: hex(0x17191C),
            surface_top: hex(0x1B1E22),
            raised: hex(0x1D2024),
            hover: hex(0x202327),
            active: hex(0x26292E),
            border: hex(0x24272B),
            rule: hex(0x202327),
            control: hex(0x363A40),
            text: hex(0xECEEF0),
            muted: hex(0xA3A8AE),
            faint: hex(0x8C9197),
            accent: hex(0xECEEF0),
            accent_hover: hex(0xFFFFFF),
            accent_tint: hex(0x262B31),
            accent_text: hex(0xECEEF0),
            on_accent: hex(0x15181B),
            positive: hex(0x4FD19B),
            positive_tint: hex(0x13281F),
            warning: hex(0xE9B35C),
            warning_tint: hex(0x2C2414),
            warning_fill: hex(0xE9B35C),
            negative: hex(0xF07B7B),
            negative_tint: hex(0x331C1E),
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
            neutral_tint: hex(0x22262C),
            grid: hex(0x1D2126),
            chart_reference: hex(0x6B7178),
            chart_secondary: hex(0x4FD19B),
            shadow: hexa(0x000000, 0.25),
            shadow_ink: hex(0x000000),
            shadow_gain: 4.0,
            highlight: hexa(0xFFFFFF, 0.045),
            splash: SplashColors::dark(),
            wash: None,
            web_cards: false,
            color_theme: ColorTheme::Emerald,
            dark: true,
        }
    }

    /// The signed-out screens: sign-in and the business welcome. Always
    /// Midnight, whatever colour theme the person picked, on the soft Mist
    /// (Visual Evolution P1-4a; the web's `.auth` in hero.css, "Always
    /// Midnight"). GPUI draws no radial glows, so the Mist is its two-colour
    /// wash. Built on the clean colors, so anything not named here stays as
    /// it is. Only these screens and their buttons (`Button::palette`) draw
    /// from this set. `color_theme` stays Emerald so things you press take
    /// the accent, the navy, not the app's Ocean: the web keeps `.auth`'s
    /// own buttons too.
    pub fn signed_out(dark: bool) -> Self {
        if dark {
            let base = Self::clean_dark();
            Self {
                ground: hex(0x0E1012),
                surface: hex(0x141619),
                surface_top: hex(0x171A1E),
                raised: hex(0x1B1F24),
                hover: hex(0x1F2329),
                active: hex(0x262B32),
                border: hex(0x22272E),
                rule: hex(0x22272E),
                control: hex(0x39414C),
                text: hex(0xF3F5F8),
                muted: hex(0xA3ABB7),
                faint: hex(0x8D96A3),
                accent: hex(0xA8BCD8),
                accent_hover: hex(0xC6D3E6),
                accent_tint: hex(0x1B2230),
                accent_text: hex(0xA8BCD8),
                on_accent: hex(0x101D35),
                neutral_tint: hex(0x1B1F24),
                splash: SplashColors { tile: hex(0x1E2F4A), tile_line: None, ring: hex(0xF5F6F8), ..base.splash },
                wash: Some((hex(0x0F1216), hex(0x0F1012))),
                ..base
            }
        } else {
            let base = Self::clean_light();
            Self {
                ground: hex(0xEEF1F5),
                surface: hex(0xFFFFFF),
                surface_top: hex(0xFFFFFF),
                raised: hex(0xF2F4F8),
                hover: hex(0xEDF1F6),
                active: hex(0xE2E8F0),
                border: hex(0xE0E6EE),
                rule: hex(0xEDF0F5),
                control: hex(0xC5CFDC),
                text: hex(0x0F1A2E),
                muted: hex(0x485569),
                faint: hex(0x5B6779),
                accent: hex(0x101D35),
                accent_hover: hex(0x16264A),
                accent_tint: hex(0xE3E9F3),
                accent_text: hex(0x30496D),
                on_accent: hex(0xFFFFFF),
                neutral_tint: hex(0xE6EAF0),
                // Shadows tinted with the navy, as the web's card.
                shadow_ink: hex(0x101D35),
                splash: SplashColors { tile: hex(0x101D35), ring: hex(0xF5F6F8), ..base.splash },
                wash: Some((hex(0xEBEFF5), hex(0xF3F3F6))),
                ..base
            }
        }
    }

    /// Emerald in light or dark (the web's first palettes).
    pub fn for_pref(pref: ThemePref) -> Self {
        Self::for_choice(ColorTheme::Emerald, pref)
    }

    /// The colour theme in light or dark.
    pub fn for_choice(theme: ColorTheme, pref: ThemePref) -> Self {
        // Auto is resolved before it gets here (`apply`); unresolved, it is light.
        Self::web(theme, pref == ThemePref::Dark)
    }
}

impl Global for Palette {}

pub fn palette(cx: &App) -> Palette {
    *cx.global::<Palette>()
}

/// Font families. Manrope sets everything, as on the web (Visual Evolution
/// P1-2b, 2026-12-06; Inter before). It is the web's own variable WOFF2
/// (weights 200 to 800), the one the receipts already carry: Windows unpacks
/// it (`manrope`) and DirectWrite names the unpacked font after its default
/// instance, "Manrope ExtraLight"; every weight is drawn from it. GPUI has no
/// letter-spacing, so large type is not tracked in as the web's is.
pub mod font {
    pub const MANROPE: &str = "Manrope ExtraLight";
    pub const TEXT: &str = MANROPE;
    pub const DISPLAY: &str = MANROPE;
    /// The first name in the Overview's greeting (the web's Georgia italic; a
    /// Windows system font).
    pub const SERIF: &str = "Georgia";

    /// The web's Manrope (`public/fonts/Manrope-latin.woff2`).
    const WOFF2: &[u8] = include_bytes!("../../assets/fonts/Manrope-latin.woff2");

    /// Manrope as a plain OpenType font GPUI can load, unpacked by Windows'
    /// own DirectWrite (`IDWriteFactory5`, which GPUI itself needs).
    #[cfg(windows)]
    pub fn manrope() -> windows::core::Result<Vec<u8>> {
        use windows::Win32::Graphics::DirectWrite::*;
        // SAFETY: the stream is read whole while it is alive; the fragment's
        // bytes are copied out before it is released.
        unsafe {
            let f: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let stream = f.UnpackFontFile(DWRITE_CONTAINER_TYPE_WOFF2, WOFF2.as_ptr().cast(), WOFF2.len() as u32)?;
            let size = stream.GetFileSize()?;
            let mut fragment: *mut std::ffi::c_void = std::ptr::null_mut();
            let mut context: *mut std::ffi::c_void = std::ptr::null_mut();
            stream.ReadFileFragment(&mut fragment, 0, size, &mut context)?;
            if fragment.is_null() || size == 0 {
                stream.ReleaseFileFragment(context);
                return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
            }
            let bytes = std::slice::from_raw_parts(fragment as *const u8, size as usize).to_vec();
            stream.ReleaseFileFragment(context);
            Ok(bytes)
        }
    }

    #[cfg(not(windows))]
    pub fn manrope() -> Result<Vec<u8>, &'static str> {
        Err("Manrope is unpacked by DirectWrite, on Windows only")
    }
}

/// Raw sizes (px), kept for code that has not moved to [`TextRole`] yet.
pub mod size {
    pub const META: f32 = 12.0;
    pub const BODY: f32 = 13.5;
    pub const SECTION: f32 = 15.0;
    pub const FIGURE: f32 = 22.0;
    pub const LEAD: f32 = 30.0;
    pub const TITLE: f32 = 24.0;
}

/// One typographic role: family, size, line height and weight together, so
/// a role can't be half-applied.
#[derive(Clone, Copy, Debug)]
pub struct TextRole {
    pub family: &'static str,
    pub size: f32,
    pub line: f32,
    pub weight: FontWeight,
}

/// The type scale (ratio about 1.125 in the text range, larger for
/// display). Pick a role, never a raw size.
pub mod text {
    use super::{FontWeight, TextRole, font};

    const fn role(family: &'static str, size: f32, line: f32, weight: FontWeight) -> TextRole {
        TextRole { family, size, line, weight }
    }

    /// The one number a screen is about (portfolio value).
    pub const DISPLAY: TextRole = role(font::DISPLAY, 30.0, 36.0, FontWeight::SEMIBOLD);
    /// Page titles.
    pub const TITLE: TextRole = role(font::DISPLAY, 24.0, 30.0, FontWeight::SEMIBOLD);
    /// Secondary headline figures (KPI values).
    pub const FIGURE: TextRole = role(font::DISPLAY, 22.0, 28.0, FontWeight::MEDIUM);
    /// Card and section headings.
    pub const HEADING: TextRole = role(font::TEXT, 15.0, 20.0, FontWeight::SEMIBOLD);
    /// Running text, table cells.
    pub const BODY: TextRole = role(font::TEXT, 13.5, 20.0, FontWeight::NORMAL);
    /// Names and values that lead a row.
    pub const BODY_STRONG: TextRole = role(font::TEXT, 13.5, 20.0, FontWeight::MEDIUM);
    /// The web's reading size in a list (a message's words, `.list-row .title.wrap`).
    pub const READING: TextRole = role(font::TEXT, 15.0, 22.0, FontWeight::NORMAL);
    /// The profile panel's large rows (the web's `.pp-big .pp-row`).
    pub const ROW_BIG: TextRole = role(font::TEXT, 20.0, 26.0, FontWeight::MEDIUM);
    /// A form sheet's title (the native redesign; the web's `.sheet-head h2`).
    pub const SHEET_TITLE: TextRole = role(font::TEXT, 17.0, 24.0, FontWeight::SEMIBOLD);
    /// A new owner's welcome card's title (the web's `.tour-card.welcome h3`).
    pub const WELCOME_TITLE: TextRole = role(font::TEXT, 22.0, 28.0, FontWeight::SEMIBOLD);
    /// A form sheet's footer buttons (the web's `.btn`, 14px).
    pub const ACTION: TextRole = role(font::TEXT, 14.0, 20.0, FontWeight::MEDIUM);
    /// Buttons, tabs, menu items.
    pub const LABEL: TextRole = role(font::TEXT, 13.0, 18.0, FontWeight::MEDIUM);
    /// Secondary lines, field labels, table headers.
    pub const CAPTION: TextRole = role(font::TEXT, 12.0, 16.0, FontWeight::NORMAL);
    /// Keyboard hints and dense badges.
    pub const MICRO: TextRole = role(font::TEXT, 11.0, 14.0, FontWeight::MEDIUM);
    /// The app's name on the launch splash.
    pub const BRAND: TextRole = role(font::DISPLAY, 46.0, 48.0, FontWeight::SEMIBOLD);
    /// The hero's big thin figures (Manrope Light).
    pub const HERO_FIGURE: TextRole = role(font::TEXT, 36.0, 42.0, FontWeight::LIGHT);
    /// The business's name in the hero.
    pub const HERO_NAME: TextRole = role(font::TEXT, 28.0, 34.0, FontWeight::NORMAL);
}

/// Applies a [`TextRole`] to any styled element.
pub trait Typeset: Styled + Sized {
    fn typeset(self, role: TextRole) -> Self {
        self.font_family(role.family).text_size(px(role.size)).line_height(px(role.line)).font_weight(role.weight)
    }
}

impl<T: Styled> Typeset for T {}

/// How much room the content column has. Screens branch on this, never on
/// raw pixel widths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Width {
    /// Under 760px: one column, figures two to a row.
    Compact,
    /// 760–1180px: cards stack, figures three to a row.
    Medium,
    /// 1180–1680px: side by side.
    Wide,
    /// 1680px and up: side by side with room to spare.
    Ultra,
}

impl Width {
    pub fn of(content_px: f32) -> Self {
        match content_px {
            w if w < 760.0 => Self::Compact,
            w if w < 1180.0 => Self::Medium,
            w if w < 1680.0 => Self::Wide,
            _ => Self::Ultra,
        }
    }

    /// Side gutter of the content column, from the window width.
    pub fn gutter(viewport_px: f32) -> f32 {
        match viewport_px {
            w if w < 900.0 => space::L,
            w if w < 1400.0 => space::XL,
            _ => space::XXL + 4.0,
        }
    }

    /// Gap between cards.
    pub fn gap(self) -> f32 {
        match self {
            Self::Compact => space::L,
            _ => space::XL,
        }
    }
}

/// Spacing on an 8px base (4px half steps for tight places).
pub mod space {
    pub const XS: f32 = 4.0;
    pub const S: f32 = 8.0;
    pub const M: f32 = 12.0;
    pub const L: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
}

pub const RADIUS_CARD: f32 = 18.0;
pub const RADIUS_CONTROL: f32 = 8.0;
pub const RADIUS_CHIP: f32 = 6.0;
/// A form sheet's corners (the web's `--radius-overlay`).
pub const RADIUS_SHEET: f32 = 10.0;
pub const FONT: &str = font::TEXT;

/// Depth. Every level is the same three layers (contact, key, ambient) so
/// one level can spring into another; only the numbers change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevation {
    /// Sits on the ground: no shadow.
    Flat,
    /// Cards at rest.
    Raised,
    /// An interactive card under the pointer.
    Lifted,
    /// Menus, popovers and anything that floats over content.
    Floating,
}

impl Elevation {
    /// (y, blur, spread, alpha) for the contact, key and ambient layers.
    fn layers_for(self, dark: bool, web: bool) -> [(f32, f32, f32, f32); 3] {
        // The web's card and lift shadows (clean.css:27-28, :47-48) with their
        // exact alphas (see `elevation_between`); menus and popovers keep
        // their own.
        if web {
            match (self, dark) {
                (Self::Raised, false) => return [(14., 32., -22., 0.32), (1., 2., 0., 0.04), (0., 0., 0., 0.)],
                (Self::Raised, true) => return [(14., 32., -22., 0.9), (0., 0., 0., 0.), (0., 0., 0., 0.)],
                (Self::Lifted, false) => return [(26., 40., -24., 0.45), (1., 2., 0., 0.04), (0., 0., 0., 0.)],
                (Self::Lifted, true) => return [(26., 40., -24., 0.95), (0., 0., 0., 0.), (0., 0., 0., 0.)],
                _ => {}
            }
        }
        match self {
            Self::Flat => [(0., 0., 0., 0.), (0., 0., 0., 0.), (0., 0., 0., 0.)],
            Self::Raised => [(1., 2., 0., 0.05), (2., 6., -1., 0.04), (8., 24., -6., 0.07)],
            Self::Lifted => [(1., 2., 0., 0.06), (4., 10., -2., 0.06), (16., 36., -10., 0.12)],
            Self::Floating => [(1., 2., 0., 0.08), (8., 20., -4., 0.12), (24., 56., -12., 0.20)],
        }
    }
}

/// The shadow stack for a level.
pub fn elevation(p: &Palette, level: Elevation) -> Vec<BoxShadow> {
    elevation_between(p, level, level, 0.0)
}

/// The shadow stack part way (`t`, 0..1) from one level to another. Used
/// by springs, so it accepts slight overshoot.
pub fn elevation_between(p: &Palette, from: Elevation, to: Elevation, t: f32) -> Vec<BoxShadow> {
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    let exact = p.web_cards && from != Elevation::Floating && to != Elevation::Floating;
    let mut out: Vec<BoxShadow> = from
        .layers_for(p.dark, p.web_cards)
        .iter()
        .zip(to.layers_for(p.dark, p.web_cards).iter())
        .map(|(a, b)| {
            let mut c = p.shadow_ink;
            // The web's card shadows carry their exact alpha; everything
            // else is scaled by the gain, as before.
            c.a = if exact { lerp(a.3, b.3) } else { (lerp(a.3, b.3) * p.shadow_gain).clamp(0.0, 0.6) };
            BoxShadow::new(px(0.), px(lerp(a.0, b.0)), c).blur_radius(px(lerp(a.1, b.1).max(0.))).spread_radius(px(lerp(a.2, b.2)))
        })
        .collect();
    if p.highlight.a > 0.0 && to != Elevation::Flat {
        out.push(BoxShadow::new(px(0.), px(1.), p.highlight).inset());
    }
    out
}

/// Motion. Springs, not durations: they pick up from wherever an
/// interrupted transition was, so nothing snaps. Values follow
/// interior.dev's tuning; all are slightly over-damped (no bounce) and
/// settle in roughly 150–250ms. GPUI renders the end state when Windows'
/// "Animation effects" is off (see [`motion::system_reduces_motion`]).
pub mod motion {
    use std::time::Duration;

    use gpui_kit::SpringConfig;

    /// Hover and press feedback on controls.
    pub const CONTROL: SpringConfig = SpringConfig::new(520.0, 34.0, 0.45);
    /// Something moving to a new place (segmented thumb, chevrons).
    pub const GLIDE: SpringConfig = SpringConfig::new(520.0, 40.0, 0.75);
    /// Floating layers arriving.
    pub const RISE: SpringConfig = SpringConfig::new(560.0, 34.0, 0.6);
    /// Slow color and elevation changes on large surfaces.
    pub const FADE: SpringConfig = SpringConfig::new(260.0, 34.0, 0.8);
    /// The most frames a second for motion that loops for as long as it
    /// shows (the rail's glow, the welcome card's status line, the growth
    /// chart's pulse): each frame redraws the whole window, so uncapped they
    /// kept about a core busy (owner's pick A, 2026-12-09). GPUI waits this
    /// long after each frame, so about 10 a second land.
    pub const AMBIENT_FPS: f32 = 15.0;
    /// How far a floating layer travels as it arrives (px).
    pub const RISE_DISTANCE: f32 = 6.0;
    /// How far a screen or list row travels as it arrives (px).
    pub const ENTER_DISTANCE: f32 = 8.0;
    /// Rows that rise in one after another: the gap between two, and how
    /// many rise before the window's height is known (then every row that
    /// fits it, `kit::motion::note_window`).
    pub const STAGGER: Duration = Duration::from_millis(40);
    pub const STAGGER_ROWS: usize = 8;
    /// Totals counting up when a screen opens, and rolling to a new amount.
    pub const COUNT_UP: Duration = Duration::from_millis(800);
    pub const ROLL: Duration = Duration::from_millis(600);
    /// A new row's glow, and a changed figure's green or red flash.
    pub const GLOW: Duration = Duration::from_millis(1600);
    /// The growth chart drawing itself in, and moving to a new range.
    pub const DRAW: Duration = Duration::from_millis(900);
    pub const MORPH: Duration = Duration::from_millis(450);

    /// Whether Windows' "Animation effects" (Accessibility > Visual
    /// effects) is off. The app then shows every end state at once.
    #[cfg(windows)]
    pub fn system_reduces_motion() -> bool {
        use windows::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        };
        use windows::core::BOOL;
        let mut on = BOOL(1);
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the pointer.
        let read = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some(&mut on as *mut BOOL as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        read.is_ok() && !on.as_bool()
    }

    #[cfg(not(windows))]
    pub fn system_reduces_motion() -> bool {
        false
    }
}

pub fn tabular() -> FontFeatures {
    FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]))
}

/// Loads bundled fonts and pushes the palette into GPUI Component's theme so
/// inputs, menus and dialogs match the app.
pub fn install(pref: ThemePref, theme: ColorTheme, cx: &mut App) {
    // Without it, Windows draws its own sans in Manrope's place.
    match font::manrope() {
        Ok(manrope) => {
            if let Err(e) = cx.text_system().add_fonts(vec![std::borrow::Cow::Owned(manrope)]) {
                log::warn!("could not load Manrope: {e}");
            }
        }
        Err(e) => log::warn!("could not unpack Manrope: {e}"),
    }
    cx.set_reduce_motion(motion::system_reduces_motion());
    apply(pref, theme, cx);
}

/// Whether Windows itself is showing dark apps.
pub fn system_dark(cx: &App) -> bool {
    matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

/// Light, dark or Auto (this PC's) in the colour theme (the account's).
pub fn apply(pref: ThemePref, theme: ColorTheme, cx: &mut App) {
    use gpui_kit::component::{Theme, ThemeMode};
    let p = Palette::for_choice(theme, pref.resolved(system_dark(cx)));
    let press = p.primary();
    cx.set_global(p);
    Theme::change(if p.dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    // `Theme::update` reconciles the semantic tokens components read with
    // the colors edited here; mutating the global directly would not.
    Theme::update(cx, |t| {
        t.font_family = FONT.into();
        t.font_size = px(size::BODY);
        t.radius = px(RADIUS_CONTROL);
        t.radius_lg = px(RADIUS_CARD);
        t.shadow = false;
        // Library transitions (dialogs, menus) use the same curves as ours:
        // a long exponential settle in, a quick accelerate out.
        if let (Ok(enter), Ok(exit)) =
            (gpui_kit::base::Easing::cubic_bezier(0.23, 1.0, 0.32, 1.0), gpui_kit::base::Easing::cubic_bezier(0.4, 0.0, 1.0, 1.0))
        {
            t.motion.easing_enter = enter;
            t.motion.easing_exit = exit;
        }
        // Forms settle into place.
        t.motion.duration_normal = std::time::Duration::from_millis(240);
        t.motion.distance_short = rems(0.375);
        let c = &mut t.colors;
        c.background = p.surface;
        c.foreground = p.text;
        c.border = p.border;
        c.input = p.control;
        c.ring = press.ring;
        c.caret = p.accent;
        c.selection = {
            let mut s = p.accent;
            s.a = 0.18;
            s
        };
        c.muted = p.neutral_tint;
        c.muted_foreground = p.muted;
        c.accent = p.hover;
        c.accent_foreground = p.text;
        c.primary = press.fill;
        c.primary_hover = press.hover;
        c.primary_active = press.down;
        c.primary_foreground = press.ink;
        c.button_primary = press.fill;
        c.button_primary_hover = press.hover;
        c.button_primary_active = press.down;
        c.button_primary_foreground = press.ink;
        c.secondary = p.surface;
        c.secondary_hover = p.hover;
        c.secondary_active = p.active;
        c.secondary_foreground = p.text;
        c.button_secondary = p.surface;
        c.button_secondary_hover = p.hover;
        c.button_secondary_active = p.active;
        c.button_secondary_foreground = p.text;
        c.danger = p.negative;
        c.danger_foreground = p.on_accent;
        c.popover = p.surface;
        c.popover_foreground = p.text;
        c.list_hover = p.hover;
        c.list_active = p.active;
        c.list_active_border = p.active;
        // Behind every sheet the page fades towards its own colour, as behind
        // the drawers (P1-7b, pick 4A; the web dims and blurs, GPUI can't blur).
        c.overlay = p.glass().fade;
        c.scrollbar = gpui_kit::transparent_black();
        c.window_border = p.border;
        c.link = p.accent_text;
        c.link_hover = p.accent;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    /// WCAG contrast between two opaque colors.
    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let lum = |c: Hsla| {
            let c = Rgba::from(c);
            let ch = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.2126 * ch(c.r) + 0.7152 * ch(c.g) + 0.0722 * ch(c.b)
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Windows unpacks the web's Manrope into an OpenType font whose family is
    /// the name every text role asks for, with the weights the roles use.
    #[cfg(windows)]
    #[test]
    fn manrope_unpacks_under_the_family_the_roles_use() {
        let ttf = font::manrope().expect("DirectWrite unpacks the WOFF2");
        assert_eq!(&ttf[..4], &[0, 1, 0, 0], "a TrueType outline font");
        let name: Vec<u8> = font::MANROPE.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert!(ttf.windows(name.len()).any(|w| w == name), "its name table says {}", font::MANROPE);
        // A variable font: the weight axis the roles' 300 to 700 come from.
        assert!(ttf.windows(4).any(|w| w == b"fvar") && ttf.windows(4).any(|w| w == b"wght"));
        for role in [text::DISPLAY, text::TITLE, text::BODY, text::HERO_FIGURE, text::BRAND] {
            assert_eq!(role.family, font::MANROPE);
            assert!((200.0..=800.0).contains(&role.weight.0));
        }
    }

    #[test]
    fn the_signed_out_screens_take_the_approved_web_colors() {
        // The web's `.auth` colors, always Midnight (hero.css; Visual Evolution P1-4a).
        let l = Palette::signed_out(false);
        assert_eq!(
            [l.ground, l.surface, l.text, l.muted, l.faint, l.accent, l.on_accent, l.accent_text, l.accent_tint],
            [0xEEF1F5, 0xFFFFFF, 0x0F1A2E, 0x485569, 0x5B6779, 0x101D35, 0xFFFFFF, 0x30496D, 0xE3E9F3].map(hex)
        );
        assert_eq!(
            [l.neutral_tint, l.border, l.control, l.splash.tile, l.splash.ring],
            [0xE6EAF0, 0xE0E6EE, 0xC5CFDC, 0x101D35, 0xF5F6F8].map(hex)
        );
        assert_eq!(l.wash, Some((hex(0xEBEFF5), hex(0xF3F3F6))));
        assert!(!l.dark);

        let d = Palette::signed_out(true);
        assert_eq!(
            [d.ground, d.surface, d.text, d.muted, d.faint, d.accent, d.on_accent, d.accent_text, d.accent_tint],
            [0x0E1012, 0x141619, 0xF3F5F8, 0xA3ABB7, 0x8D96A3, 0xA8BCD8, 0x101D35, 0xA8BCD8, 0x1B2230].map(hex)
        );
        assert_eq!(
            [d.neutral_tint, d.border, d.control, d.splash.tile, d.splash.ring],
            [0x1B1F24, 0x22272E, 0x39414C, 0x1E2F4A, 0xF5F6F8].map(hex)
        );
        assert_eq!(d.wash, Some((hex(0x0F1216), hex(0x0F1012))));
        assert!(d.dark);
    }

    #[test]
    fn signed_out_words_stay_readable() {
        for p in [Palette::signed_out(false), Palette::signed_out(true)] {
            let pairs = [
                ("text on the card", p.text, p.surface),
                ("text on the page", p.text, p.ground),
                ("muted on the card", p.muted, p.surface),
                ("muted on the page", p.muted, p.ground),
                ("faint on the card", p.faint, p.surface),
                ("placeholder in a field", p.faint, p.neutral_tint),
                ("button words", p.on_accent, p.accent),
                ("links on the card", p.accent_text, p.surface),
                ("errors on the card", p.negative, p.surface),
                ("the step's icon on its tile", p.accent, p.accent_tint),
            ];
            for (what, ink, under) in pairs {
                let c = contrast(ink, under);
                assert!(c >= 4.5, "{what} ({}): {c:.2}:1", if p.dark { "dark" } else { "light" });
            }
            // The mark's ring against its tile, and the tile against the page.
            assert!(contrast(p.splash.ring, p.splash.tile) >= 4.5);
            assert!(contrast(p.splash.tile, p.ground) >= if p.dark { 1.3 } else { 3.0 });
        }
    }

    #[test]
    fn the_signed_in_app_has_the_webs_colors_without_the_wash() {
        // Since the switch-over (0.17.0) the app is the web's Deep Emerald;
        // the launch splash keeps its black tile, and only the signed-out
        // screens have the wash.
        let (l, d) = (Palette::light(), Palette::dark());
        assert_eq!([l.accent, l.ground, l.splash.tile], [0x0F3329, 0xEDF0EC, 0x000000].map(hex));
        assert_eq!([d.accent, d.ground, d.splash.tile], [0xA3E9C9, 0x0E1012, 0x000000].map(hex));
        assert_eq!((l.wash, d.wash), (None, None));
    }
}
