//! Banner: one line of news over a screen or in a form, in one of the web's
//! five tones (its `Banner`, src/ui/kit.tsx; `.banner` in styles.css):
//! offline, warning, error, information, done. An icon, the words and an
//! optional button at the end. Visual Evolution P1-8a.

use gpui_kit::assets::IconName;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::components::icon;
use crate::ui::theme::{Palette, RADIUS_CONTROL, Typeset as _, palette, text};
use crate::ui::web_icon::web_icon;

/// What the banner says about itself, by colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerTone {
    /// The connection is gone: the ground's grey with the text's ink.
    Offline,
    Warn,
    Error,
    Info,
    /// Something finished well.
    Ok,
}

impl BannerTone {
    /// (fill, ink), the web's tints.
    pub fn colors(self, p: &Palette) -> (Hsla, Hsla) {
        match self {
            BannerTone::Offline => (p.neutral_tint, p.text),
            BannerTone::Warn => (p.warning_tint, p.warning),
            BannerTone::Error => (p.negative_tint, p.negative),
            BannerTone::Info => (p.accent_tint, p.accent_text),
            BannerTone::Ok => (p.positive_tint, p.positive),
        }
    }

    fn mark(self) -> Mark {
        match self {
            BannerTone::Offline => Mark::Kit(IconName::CloudOff),
            BannerTone::Warn => Mark::Web("alert"),
            BannerTone::Error => Mark::Kit(IconName::CircleAlert),
            BannerTone::Info => Mark::Web("info"),
            BannerTone::Ok => Mark::Kit(IconName::CircleCheck),
        }
    }
}

/// One turn of a spinning icon (the web's 900 ms).
const SPIN: std::time::Duration = std::time::Duration::from_millis(900);

#[derive(Clone, Copy)]
enum Mark {
    Kit(IconName),
    Web(&'static str),
}

#[derive(IntoElement)]
pub struct Banner {
    tone: BannerTone,
    mark: Mark,
    words: AnyElement,
    action: Option<AnyElement>,
    spinning: bool,
}

impl Banner {
    /// `words` in `tone`, with the tone's own icon.
    pub fn new(tone: BannerTone, words: impl IntoElement) -> Self {
        Self { tone, mark: tone.mark(), words: words.into_any_element(), action: None, spinning: false }
    }

    /// Another icon from the kit's set.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.mark = Mark::Kit(icon);
        self
    }

    /// Another of the web's line icons (`web_icon`).
    pub fn glyph(mut self, name: &'static str) -> Self {
        self.mark = Mark::Web(name);
        self
    }

    /// Turns the icon while something is under way (the web's
    /// `.banner.syncing`); still with reduced motion. A kit icon only.
    pub fn spinning(mut self, spinning: bool) -> Self {
        self.spinning = spinning;
        self
    }

    /// A button at the end ("End now", "Review").
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for Banner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let (fill, ink) = self.tone.colors(&p);
        let mark = match self.mark {
            Mark::Kit(i) if self.spinning && !cx.reduce_motion() => icon(i, ink, 18.)
                .with_animation("banner-spin", Animation::new(SPIN).repeat(), |el, t| el.transform(Transformation::rotate(percentage(t))))
                .into_any_element(),
            Mark::Kit(i) => icon(i, ink, 18.).into_any_element(),
            Mark::Web(g) => web_icon(g, ink, 18.).into_any_element(),
        };
        h_flex()
            .w_full()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(RADIUS_CONTROL))
            .bg(fill)
            .typeset(text::LABEL)
            .font_weight(FontWeight::NORMAL)
            .text_color(ink)
            .child(div().flex_none().child(mark))
            .child(div().flex_1().min_w_0().child(self.words))
            .when_some(self.action, |d, a| d.child(div().flex_none().child(a)))
    }
}
