# W3a: the web app's tokens in the Windows app (the only look since 0.17.0)

Source: the live web app (`C:\DEV\Acervus-PWA-app`) at main `529fdcb`,
`src/clean.css` lines 16-75 (`:root.hero-ui` light, lines 56-74
`[data-theme="dark"]` dark; lines 35-55 are the same set under
`prefers-color-scheme`).

The values live in `src/ui/theme/web.rs` (`Palette::light()` and `dark()`)
and are pinned by tests there. The pins are local copies:
they do not notice a later change in the web app. Re-read the CSS when the web
look changes.

## The switch (removed)

Until the switch-over this look showed only in a debug build started with
`ACERVUS_LOOK=preview`. Since 0.17.0 it is the app's only look in every build;
the variable does nothing. The clean look's colors remain only as the base of
these palettes and of the signed-out screens (`Palette::signed_out`, which keeps
the clean look's shadows and 18px cards: `web_cards` is false there).

## Mapping (PWA token, Windows `Palette` field, light, dark)

| PWA token | Windows field | Light | Dark |
|---|---|---|---|
| `--ground` | `ground` | #EDF0EC | #0E1012 (owner decision W3-2, below) |
| `--surface` | `surface` | #FFFFFF | #141716 |
| `--surface-top` | `surface_top` | #FFFFFF | #171A19 |
| `--raised` | `raised` | #F2F5F3 | #1B1F1D |
| `--hover` | `hover` | #EEF3F0 | #1F2321 |
| `--active` | `active` | #E3EBE6 | #262B28 |
| `--border` | `border` | #E1E8E4 | #222725 |
| `--rule` | `rule` | #EDF1EE | #222725 |
| `--control` | `control` | #7F948B | #6B7772 |
| `--ink` | `text` | #0D1F19 | #F5F5F0 |
| `--muted` | `muted` | #4A5B54 | #A3ABA7 |
| `--faint` | `faint` | #5B6B64 (web #5D6E67, W3-7) | #8D9692 |
| `--accent` | `accent` | #0F3329 | #A3E9C9 |
| `--accent-deep` | `accent_hover` | #0B2620 | #C4F1DC |
| `--accent-tint` | `accent_tint` | #E3F1EA | #1B2A24 |
| `--accent-text` | `accent_text` | #1F6B52 | #A3E9C9 |
| `--on-accent` | `on_accent` | #FFFFFF | #0F3329 |
| `--positive` | `positive` | #1E7558 (web #1F7A5C, W3-7) | #4ADE80 |
| `--positive-tint` | `positive_tint` | #E1F2EA | #4ADE80 at 12% |
| `--warning` | `warning` | #8F5A00 | #E9B35C |
| `--warning-tint` | `warning_tint` | #FBF0DC | #2C2414 |
| `--st-soon` (no twin) | `warning_fill` | #C98A1E | #E9B35C |
| `--negative` | `negative` | #B42323 | #F87171 |
| `--negative-tint` | `negative_tint` | #FBEAEA | #F87171 at 14% |
| `--info` | `info` | #2F6FDB | #6E9CEB |
| `--info-tint` | `info_tint` | #E5EEFB | #16233A |
| `--st-ok` | `st_ok` | #3D434A | #C4C9CF |
| `--st-today` | `st_today` | #B86E00 | #F2A74B |
| `--st-soon` | `st_soon` | #C98A1E | #E9B35C |
| `--st-late` | `st_late` | #D9692E | #F0915A |
| `--st-later` | `st_later` | #B4282E | #F06A6A |
| `--st-gone` | `st_gone` | #8A9096 | #6B7177 |
| `--st-ok-ink` | `st_ok_ink` | #3D434A | #C4C9CF |
| `--st-today-ink` | `st_today_ink` | #9A5300 | #F2A74B |
| `--st-soon-ink` | `st_soon_ink` | #8F5A00 | #E9B35C |
| `--st-late-ink` | `st_late_ink` | #A9481A | #F0915A |
| `--st-later-ink` | `st_later_ink` | #B4282E | #F27B7B |
| `--st-gone-ink` | `st_gone_ink` | #6B7177 | #8C9197 |
| `--neutral-tint` | `neutral_tint` | #EDF1EE | #1F2321 |
| `--grid` | `grid` | #EDF1EE | #202523 |
| `--chart-reference` | `chart_reference` | #8FB3A5 | #5F7D72 |
| `--m1` (no twin) | `chart_secondary` | #2A8C6E | #2A8C6E |
| `--card-shadow` ink | `shadow_ink` | #0E3A30 | #000000 |
| `--soft-pos` | `FigureColors::soft` (`soft_positive()`) | #1D5C47 | #9FD3BB |
| `--mark-bg` | `HeroColors::mark` | #0F3329 | #1B4A3D |
| `--mark-ink` | `HeroColors::mark_ink` | #F5F5F0 | #F5F5F0 |
| `--border` (header pills' edge) | `HeroColors::glass_edge` | #E1E8E4 | #222725 |
| `--line-val` | `accent` (the portfolio line already draws in it) | #0F3329 | #A3E9C9 |

Chosen where the web has no twin:

- `warning_fill` (amber bars): the web's "due soon" amber `--st-soon`, the
  same amber the status bars use there.
- `chart_secondary`: the web's second chart colour `--m1`, #2A8C6E in both.
- `--m0` is `accent`, `--m2` and `--m3` have no Windows field. `--fill-val`,
  `--glow` (the line's fill and the newest point's glow) and `--avatar-*` have
  no Windows field and are not taken in W3a.
- Kept as today (no web twin): `overlay` (the dimmer behind dialogs), `shadow`,
  `shadow_gain` (button shadows), the badge colours and the splash.
- `highlight` (the top hairline of dark cards) is turned off in the preview:
  the web's inset 1px line is drawn as the card's edge instead (below).
- Not taken: `--lift-shadow` on anything but cards and `--side-*` (no sidebar).
- The signed-out screens keep their own palette (`Palette::signed_out`).

Money colours: big figures stay neutral ink (`text`); Overdue is red
(`negative`) only when something is late; Available interest's amount is the
web's quiet deep green (`--soft-pos`, `.six-card.soft`); supporting lines are
`muted`. Primary buttons, selection and focus take the accent; secondary,
ghost and danger keep their roles.

## Ground (owner decision W3-2)

No wash. The ground is flat: light #EDF0EC (the web's `--ground`), dark
#0E1012. The dark ground deliberately differs from the web's current dark
#0A0C0B: the owner chose #0E1012 for every dark page, web and Windows. The web
`--app-ground-img` gradient is not drawn; nothing in the preview paints a
gradient. The top bar paints the ground as it does today.

## Cards and elevation

| | Off (today) | Preview |
|---|---|---|
| Card, figure card radius | 18px | 24px (`.card`, `.six-card`) |
| Edge (1px) | `border` | light: transparent; dark: white at 5% |
| Resting shadow, light | three layers, ink at 5/4/7% | `0 14px 32px -22px rgba(14,58,48,.32), 0 1px 2px rgba(14,58,48,.04)` |
| Resting shadow, dark | the same, 4x, plus a top highlight | `0 14px 32px -22px rgba(0,0,0,.9)` |
| Lifted (hover), light | today's | `0 26px 40px -24px rgba(14,58,48,.45), 0 1px 2px rgba(14,58,48,.04)` |
| Lifted, dark | today's | `0 26px 40px -24px rgba(0,0,0,.95)` |
| Floating (menus) | today's | today's |

GPUI draws no inset shadow here, so the dark card's `inset 0 0 0 1px
rgba(255,255,255,.05)` is the card's 1px edge (the web's hover has .08; the
edge stays .05). The six small cards now rest on the card shadow (the web
gives them it) and rise from it. Boxed list rows and other `Raised` users
take the same shadow.

## Windows-only deviations from the web (owner decision W3-7)

Two light colours are darkened, same hue and saturation, lightness only, to
reach 4.5:1 on every light ground and surface they sit on (ground #EDF0EC,
surface, raised, hover, active, neutral and accent tints, positive tint).
Dark values are the web's.

| Color | Web | Windows | Worst pair before | Worst pair after |
|---|---|---|---|---|
| `faint` | #5D6E67 | #5B6B64 | 4.44 on active #E3EBE6 | 4.63 on active (5.63 on white, 4.90 on ground) |
| `positive` | #1F7A5C | #1E7558 | 4.33 on active #E3EBE6 | 4.62 on active (5.61 on white, 4.89 on ground, 4.84 on positive tint) |

## Contrast (WCAG, text 4.5:1)

Pinned in `preview.rs`: words (text, muted, faint, accent_text, positive,
negative, warning, soft positive) on every opaque ground and surface (ground,
surface, raised, hover, active, neutral tint, accent tint, positive tint), and
`on_accent` on `accent`, in both looks. Every pair passes 4.5:1; there are no
known conflicts left.
