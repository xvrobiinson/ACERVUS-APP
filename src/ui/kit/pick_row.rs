//! PickRow: one choice in a picker, on two lines (the web's `PickRow`,
//! item 6; Visual Evolution P1-7a). The name with any amount on the right,
//! then the reference or number with the status in words, red when late and
//! amber when due. The pickers keep gpui-component's Select for searching,
//! keys and Escape; only how each choice reads changes.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::theme::{Typeset as _, palette, space, tabular, text};

/// How a status reads: plain, late (red) or due (amber).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickTone {
    Plain,
    Late,
    Today,
}

/// What one choice shows.
#[derive(IntoElement, Clone, Debug, Default, PartialEq, Eq)]
pub struct PickRow {
    pub title: SharedString,
    /// On the right of the first line.
    pub amount: Option<SharedString>,
    /// The start of the second line.
    pub detail: Option<SharedString>,
    /// The end of the second line.
    pub status: Option<(SharedString, PickTone)>,
}

impl PickRow {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self { title: title.into(), ..Default::default() }
    }

    pub fn amount(mut self, amount: impl Into<SharedString>) -> Self {
        self.amount = Some(amount.into());
        self
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn status(mut self, status: Option<(String, PickTone)>) -> Self {
        self.status = status.map(|(s, tone)| (s.into(), tone));
        self
    }

    /// Whether what was typed finds this choice. One letter jumps to the
    /// names (or words in them) that start with it, as the web's letter keys
    /// do; more finds the name or the second line anywhere.
    pub fn finds(&self, typed: &str) -> bool {
        let typed = typed.trim().to_lowercase();
        let title = self.title.to_lowercase();
        if typed.chars().count() == 1 {
            return title.split_whitespace().any(|w| w.starts_with(&typed));
        }
        title.contains(&typed) || self.detail.as_ref().is_some_and(|d| d.to_lowercase().contains(&typed))
    }
}

impl RenderOnce for PickRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let second = (self.detail.is_some() || self.status.is_some()).then(|| {
            let joint = (self.detail.is_some() && self.status.is_some()).then_some(" · ");
            h_flex().min_w_0().typeset(text::CAPTION).text_color(p.muted).children(self.detail).children(joint).children(self.status.map(
                |(words, tone)| {
                    let ink = match tone {
                        PickTone::Plain => p.muted,
                        PickTone::Late => p.negative,
                        PickTone::Today => p.warning,
                    };
                    div().text_color(ink).when(tone != PickTone::Plain, |d| d.font_weight(FontWeight::SEMIBOLD)).child(words)
                },
            ))
        });
        v_flex()
            .w_full()
            .min_w_0()
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap(px(space::M))
                    .justify_between()
                    .typeset(text::LABEL)
                    .text_color(p.text)
                    .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(self.title))
                    .children(self.amount.map(|a| div().flex_none().font_features(tabular()).font_weight(FontWeight::SEMIBOLD).child(a))),
            )
            .children(second)
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn one_letter_jumps_to_names_and_more_finds_the_reference() {
        let row = PickRow::new("Daniel Okafor").detail("PA-0101-01");
        assert!(row.finds("d") && row.finds("O"), "a letter finds a name starting with it");
        assert!(!row.finds("k"), "not a letter in the middle of a word");
        assert!(row.finds("okaf") && row.finds("0101"), "more letters find the name or the reference");
        assert!(!row.finds("grace"));
    }
}
