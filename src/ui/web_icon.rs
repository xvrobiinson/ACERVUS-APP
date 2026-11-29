//! The web app's line icons (Lucide shapes, ISC license; the PWA's
//! src/ui/icons.tsx at bc2c1d4, approved V-6): each served to GPUI as a small
//! SVG at `web/<name>.svg`, drawn in the text color like the kit's icons.

use gpui_kit::*;

/// (name, path data), as the web draws them on a 24px grid.
const PATHS: &[(&str, &str)] = &[
    ("home", "M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6h-6v6H4a1 1 0 0 1-1-1z"),
    (
        "users",
        "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM22 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75",
    ),
    ("loans", "M2 7h20v12H2zM2 11h20M6 15h4"),
    ("receipt", "M4 2v20l3-2 3 2 3-2 3 2 3-2 3 2V2l-3 2-3-2-3 2-3-2-3 2zM8 8h8M8 12h8M8 16h5"),
    ("calendar", "M4 5h16v16H4zM4 10h16M9 3v4M15 3v4"),
    ("wallet", "M20 7H5a2 2 0 0 1 0-4h13v4M3 5v14a2 2 0 0 0 2 2h15V7M16 14h.01"),
    ("chart", "M3 3v18h18M7 15l4-4 3 3 5-6"),
    ("info", "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 16v-4M12 8h.01"),
    (
        "settings",
        "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.68 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.68 1.65 1.65 0 0 0 10 3.17V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z",
    ),
    ("search", "M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16zM21 21l-4.35-4.35"),
    ("bell", "M6 8a6 6 0 0 1 12 0c0 7 3 8 3 8H3s3-1 3-8M10.3 21a1.9 1.9 0 0 0 3.4 0"),
    ("plus", "M12 5v14M5 12h14"),
    ("swap", "M4 8h16M16 4l4 4-4 4M20 16H4M8 12l-4 4 4 4"),
    ("left", "M19 12H5M12 19l-7-7 7-7"),
    ("right", "M5 12h14M12 5l7 7-7 7"),
    ("chevron", "M9 18l6-6-6-6"),
    ("alert", "M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0zM12 9v4M12 17h.01"),
    ("check", "M20 6 9 17l-5-5"),
    ("close", "M18 6 6 18M6 6l12 12"),
    ("sync", "M21 12a9 9 0 0 1-15.5 6.2L3 16M3 12a9 9 0 0 1 15.5-6.2L21 8M21 3v5h-5M3 21v-5h5"),
    (
        "cloud_off",
        "M2 2l20 20M5.78 5.78A7 7 0 0 0 9 19h8.5a4.5 4.5 0 0 0 1.31-.2M21.53 16.5A4.5 4.5 0 0 0 17.5 10h-1.79A7 7 0 0 0 9.5 5.06",
    ),
    ("sliders", "M21 4h-7M10 4H3M21 12h-9M8 12H3M21 20h-5M12 20H3M14 2v4M8 10v4M16 18v4"),
    ("landmark", "M3 22h18M6 18v-7M10 18v-7M14 18v-7M18 18v-7M12 2l8 5H4z"),
    ("coins", "M14 8A6 6 0 1 1 2 8a6 6 0 0 1 12 0zM18.09 10.37A6 6 0 1 1 10.34 18M7 6h1v4M16.71 13.88l.7.71-2.82 2.82"),
    ("trending_up", "M22 7l-8.5 8.5-5-5L2 17M16 7h6v6"),
    ("arrow_up_right", "M7 17 17 7M7 7h10v10"),
    ("arrow_down_right", "M7 7l10 10M17 7v10H7"),
    ("back", "M15 18l-6-6 6-6"),
    ("chevron_down", "M6 9l6 6 6-6"),
    // Windows only: the Reports window's rail entry (Lucide "file-text").
    ("file_text", "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6M16 13H8M16 17H8M10 9H8"),
    (
        "sun",
        "M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41",
    ),
    ("moon", "M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9z"),
    ("clock", "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zM12 6v6l4 2"),
    ("history", "M3 3v5h5M3.05 13A9 9 0 1 0 6 5.3L3 8M12 7v5l4 2"),
    ("logout", "M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4M16 17l5-5-5-5M21 12H9"),
    ("caret", "m6 9 6 6 6-6"),
    // Windows only: Back up database in the account menu (Lucide "database").
    (
        "database",
        "M12 8c4.97 0 9-1.34 9-3s-4.03-3-9-3-9 1.34-9 3 4.03 3 9 3zM21 12c0 1.66-4 3-9 3s-9-1.34-9-3M3 5v14c0 1.66 4 3 9 3s9-1.34 9-3V5",
    ),
];

/// Filled shapes on their own grid: (name, path data, grid size). The Emerald
/// theme switch's four-pointed star (src/ui/theme.tsx `STAR`).
const FILLED: &[(&str, &str, u32)] = &[(
    "ts_star",
    "M0.96233 28.61C1.36043 29.0081 1.96007 29.1255 2.47555 28.8971L10.4256 25.3552C13.2236 24.11 16.4254 24.1425 19.2107 25.4401L27.4152 29.2747C27.476 29.3044 27.5418 29.3023 27.6047 29.32C27.6563 29.3348 27.7079 29.3497 27.761 29.3574C27.843 29.3687 27.9194 29.3758 28 29.3688C28.1273 29.3617 28.2531 29.3405 28.3726 29.2945C28.4447 29.262 28.5162 29.2287 28.5749 29.1842C28.6399 29.1446 28.6993 29.0994 28.7509 29.0477L28.9008 28.8582C28.9468 28.7995 28.9793 28.7274 29.0112 28.656C29.0599 28.5322 29.0811 28.4036 29.0882 28.2734C29.0939 28.1957 29.0868 28.1207 29.0769 28.0415C29.0705 27.9955 29.0585 27.9524 29.0472 27.9072C29.0295 27.8343 29.0302 27.7601 28.9984 27.6901L25.1638 19.4855C23.8592 16.7073 23.8273 13.5048 25.0726 10.7068L28.6145 2.75679C28.8429 2.24131 28.7318 1.63531 28.3337 1.2372C27.9165 0.820011 27.271 0.721743 26.7491 0.9961L19.8357 4.59596C16.8418 6.15442 13.2879 6.18696 10.2615 4.70062L1.80308 0.520214C1.7055 0.474959 1.60722 0.441742 1.50964 0.421943C1.44459 0.409215 1.37882 0.395769 1.3074 0.402133C1.14406 0.395769 0.981436 0.428275 0.818095 0.499692C0.77284 0.519491 0.719805 0.545671 0.67455 0.578198C0.596061 0.617088 0.524653 0.675786 0.4596 0.74084C0.394546 0.805894 0.335843 0.877306 0.296245 0.956502C0.263718 1.00176 0.237561 1.05477 0.217762 1.10003C0.152708 1.24286 0.126545 1.40058 0.120181 1.54978C0.120181 1.61483 0.126527 1.6735 0.132891 1.73219C0.15269 1.85664 0.178881 1.97332 0.237571 2.08434L4.41798 10.5427C5.91139 13.5621 5.8725 17.1238 4.3204 20.1099L0.720514 27.0233C0.440499 27.5536 0.545137 28.1928 0.96233 28.61Z",
    30,
)];

/// The web draws every icon with a 1.8 stroke, round caps and joins.
const STROKE: f32 = 1.8;

/// The SVG for an asset path like `web/home.svg`, or `None` when it isn't one
/// of these icons.
pub fn load(path: &str) -> Option<Vec<u8>> {
    let name = path.strip_prefix("web/")?.strip_suffix(".svg")?;
    if let Some((_, d, grid)) = FILLED.iter().find(|(n, ..)| *n == name) {
        return Some(
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {grid} {grid}" fill="black"><path d="{d}"/></svg>"#)
                .into_bytes(),
        );
    }
    let d = PATHS.iter().find(|(n, _)| *n == name)?.1;
    Some(svg_text(d, STROKE).into_bytes())
}

/// The asset paths this module serves (for the asset list).
pub fn names() -> impl Iterator<Item = String> {
    PATHS.iter().map(|(n, _)| format!("web/{n}.svg"))
}

fn svg_text(d: &str, stroke: f32) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round"><path d="{d}"/></svg>"#
    )
}

/// One of the web's icons at `size` in `color`.
pub fn web_icon(name: &'static str, color: Hsla, size: f32) -> Svg {
    svg().path(SharedString::from(format!("web/{name}.svg"))).size(px(size)).flex_none().text_color(color)
}

/// The same with a heavier stroke (the + and the receipt button: 2.2 and 2).
pub fn load_heavy(path: &str) -> Option<Vec<u8>> {
    let rest = path.strip_prefix("web-bold/")?.strip_suffix(".svg")?;
    let d = PATHS.iter().find(|(n, _)| *n == rest)?.1;
    Some(svg_text(d, 2.2).into_bytes())
}

/// A heavy-stroke icon (`web-bold/<name>.svg`).
pub fn web_icon_bold(name: &'static str, color: Hsla, size: f32) -> Svg {
    svg().path(SharedString::from(format!("web-bold/{name}.svg"))).size(px(size)).flex_none().text_color(color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn serves_only_its_own_icons() {
        assert!(load("web/home.svg").is_some());
        assert!(load_heavy("web-bold/plus.svg").is_some());
        assert!(load("web/nothing.svg").is_none());
        assert!(load("icons/home.svg").is_none());
        assert!(load("web/home.png").is_none());
    }

    #[test]
    fn every_icon_is_a_whole_svg() {
        for name in names() {
            let s = String::from_utf8(load(&name).unwrap()).unwrap();
            assert!(s.starts_with("<svg") && s.ends_with("</svg>"), "{name}");
        }
    }
}
