//! The Acervus mark (2026-11-05, the same as the web app's): a black
//! rounded tile with a white ring open at its top right, where a dot sits.
//! Drawn on the logo's 512 grid: the ring is centered at (255, 270) with a
//! radius of 133 and a stroke of 54, the dot at (357, 184) with a radius of
//! 27. `paint_mark` draws it at any size, with the launch splash's motion
//! (the ring drawing itself, the dot landing); `Logo` is the still mark.

use gpui_kit::*;

/// Where the ring is centered, on the 512 grid.
const RING_CENTER: (f32, f32) = (255., 270.);
/// The ring's radius and where its open arc starts and ends (clockwise).
const RING_R: f32 = 133.;
const RING_FROM: (f32, f32) = (386.7, 251.5);
const RING_TO: (f32, f32) = (300.5, 145.);

/// How the mark is drawn this frame.
#[derive(Clone, Copy)]
pub struct MarkLook {
    pub tile: Hsla,
    /// A thin line around the tile (dark backgrounds), if any.
    pub edge: Option<Hsla>,
    pub ring: Hsla,
    pub dot: Hsla,
    /// How much of the ring is drawn, from its start (1: all of it).
    pub draw: f32,
    /// The dot's size (1: as on the logo).
    pub dot_scale: f32,
}

impl MarkLook {
    /// The still mark: black tile, white ring and dot.
    pub fn still() -> Self {
        Self { tile: rgb(0x000000).into(), edge: None, ring: rgb(0xFFFFFF).into(), dot: rgb(0xFFFFFF).into(), draw: 1., dot_scale: 1. }
    }
}

fn disc(window: &mut Window, center: Point<Pixels>, d: f32, color: Hsla) {
    window.paint_quad(fill(Bounds::centered_at(center, size(px(d), px(d))), color).corner_radii(px(d / 2.)));
}

/// Draws the mark in `tile` (a square), as `look` says.
pub fn paint_mark(window: &mut Window, tile: Bounds<Pixels>, look: MarkLook) {
    let side = f32::from(tile.size.width);
    let unit = side / 512.;
    let u = unit;
    let at = |x: f32, y: f32| point(tile.origin.x + px(x * u), tile.origin.y + px(y * u));
    if look.tile.a > 0.0 || look.edge.is_some() {
        let b = Bounds::from_corners(at(0., 0.), at(512., 512.));
        let mut q = fill(b, look.tile).corner_radii(px(112. * u));
        if let Some(edge) = look.edge {
            q = q.border_widths(px((5. * u).max(1.))).border_color(edge);
        }
        window.paint_quad(q);
    }
    // The ring: an open arc with round ends, drawn from its start as far as `draw`.
    let draw = look.draw.clamp(0., 1.);
    if draw > 0.0 {
        let (from, sweep) = ring_arc();
        let turn = from + sweep * draw;
        let (cx, cy) = RING_CENTER;
        let end = if draw >= 1.0 { RING_TO } else { (cx + RING_R * turn.cos(), cy + RING_R * turn.sin()) };
        let mut b = PathBuilder::stroke(px(54. * u));
        b.move_to(at(RING_FROM.0, RING_FROM.1));
        b.arc_to(point(px(RING_R * u), px(RING_R * u)), px(0.), sweep * draw > std::f32::consts::PI, true, at(end.0, end.1));
        if let Ok(path) = b.build() {
            window.paint_path(path, look.ring);
        }
        disc(window, at(RING_FROM.0, RING_FROM.1), 54. * u, look.ring);
        disc(window, at(end.0, end.1), 54. * u, look.ring);
    }
    if look.dot_scale > 0.0 {
        disc(window, at(357., 184.), 54. * u * look.dot_scale, look.dot);
    }
}

/// The ring's start angle and its clockwise sweep, in radians.
fn ring_arc() -> (f32, f32) {
    let (cx, cy) = RING_CENTER;
    let from = (RING_FROM.1 - cy).atan2(RING_FROM.0 - cx);
    let to = (RING_TO.1 - cy).atan2(RING_TO.0 - cx);
    (from, (to - from).rem_euclid(std::f32::consts::TAU))
}

/// The still mark, `size` pixels square.
#[derive(IntoElement)]
pub struct Logo {
    size: f32,
    edge: Option<Hsla>,
    colors: Option<(Hsla, Hsla)>,
}

impl Logo {
    pub fn new(size: f32) -> Self {
        Self { size, edge: None, colors: None }
    }

    /// A thin line around the tile, so it shows on a dark background.
    pub fn edge(mut self, color: Hsla) -> Self {
        self.edge = Some(color);
        self
    }

    /// The tile's fill and the ring and dot's ink, where the black tile
    /// isn't the screen's (the signed-out screens' navy).
    pub fn colors(mut self, tile: Hsla, ink: Hsla) -> Self {
        self.colors = Some((tile, ink));
        self
    }

    pub(crate) fn look(&self) -> MarkLook {
        let still = MarkLook::still();
        let (tile, ink) = self.colors.unwrap_or((still.tile, still.ring));
        MarkLook { edge: self.edge, tile, ring: ink, dot: ink, ..still }
    }
}

impl RenderOnce for Logo {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let look = self.look();
        canvas(|_, _, _| {}, move |b, _, window, _| paint_mark(window, b, look)).flex_none().size(px(self.size))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn the_mark_takes_the_colors_it_is_given() {
        let (tile, ink): (Hsla, Hsla) = (rgb(0x0F3329).into(), rgb(0xF5F5F0).into());
        let look = Logo::new(24.).colors(tile, ink).look();
        assert_eq!((look.tile, look.ring, look.dot, look.edge), (tile, ink, ink, None));
        let still = MarkLook::still();
        let plain = Logo::new(24.).look();
        assert_eq!((plain.tile, plain.ring, plain.dot), (still.tile, still.ring, still.dot));
    }

    #[test]
    fn the_ring_is_open_at_its_top_right() {
        let (from, sweep) = ring_arc();
        // About 298 degrees, starting a little above the ring's right side.
        assert!((sweep.to_degrees() - 298.).abs() < 1.0, "{}", sweep.to_degrees());
        assert!((from.to_degrees() + 8.).abs() < 1.0, "{}", from.to_degrees());
        let (cx, cy) = RING_CENTER;
        let r = (RING_TO.0 - cx).hypot(RING_TO.1 - cy);
        assert!((r - RING_R).abs() < 0.5, "both ends sit on the ring");
    }

    #[test]
    fn the_rail_mark_is_a_bare_ring() {
        // `paint_mark` skips the tile when it is see-through and has no edge.
        let look = Logo::new(46.).colors(transparent_black(), white()).look();
        assert_eq!((look.tile.a, look.edge, look.ring), (0.0, None, white()));
    }
}
