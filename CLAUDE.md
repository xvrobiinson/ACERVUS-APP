# Acervus Finance: working rules

Rust + GPUI (via `gpui-kit`) desktop app for Windows, SQLite storage. The
visual system is written down in `DESIGN.md`; read it before any UI work.

## UI components: build, test in Overview, then ask

1. New or changed reusable components go in `src/ui/kit/` (one component per
   file, re-exported from `kit/mod.rs`).
2. Every new component or change is tried out on the **Overview** screen
   (`src/ui/screens/overview.rs`) first.
3. When it works there, **stop and ask the user** whether to roll it out.
   Do not switch other screens, forms or dialogs to it until the user says
   yes. Ask again for each new component or change; one approval doesn't
   cover the next one.
4. After approval, migrate every screen to the component and delete the old
   one-off code it replaces.

Status (2026-10-26): the user approved the kit and every screen, the
sidebar and every form now use it. The old `card`, `card_header`,
`figure` and `segmented` helpers are gone, and no gpui-component `Button` is
left. Still on gpui-component on purpose: the form dialogs' engine, `Input`,
`Select`, `Switch`, `Checkbox` (the kit has no text field or switch), and the
date picker's hand-built toggle.

Redesign (2026-10-30, approved): `StatCards` (replaced the old
`StatStrip`) and boxed `ListRow`s on Overview.

Switch-over (0.17.0, the owner approved 2026-11-29): the web app's look is
the only look in every build. The rail and page tools (`app/frame.rs`), the
`*_next` screens, the web palettes (`ui/theme/web.rs`, `Palette::light()`/
`dark()`, `web_cards` true) and the sheet forms (`ui/forms/sheet.rs`); the
`ACERVUS_LOOK=preview` switch is gone. The signed-out screens keep their V1
look on the clean colors (`Palette::signed_out`, `web_cards` false). Since
P2-5b the Overview is arranged on its own page (below). The hero look, clean
look header and Team column described below are history: the Team opens in
the drawer at every size. Master Design Artifact:
https://claude.ai/artifact/LMyTLBZKSCHwJeJgj68wcN.

Hero look (2026-11-06, approved and rolled out; the web app's): no sidebar.
Every screen has the hero header (`app/hero.rs`) over the fog picture
(light) or the streaks (dark), `assets/hero/`: the section nav (Settings is
in the account menu, Portfolio for admins, Loans shows the overdue count in
red), search, the bell and the account, then the date, a greeting and the
business (its name or logo opens the switcher, `app/brand.rs`). The page
scrolls under it: the Overview's figures on `GlassFigure`s, then a rounded
panel with the screen. Colors follow the web's hero tokens
(`Palette::hero()` for words and glass on the picture); statuses
(`components::pill`) are colored words, never a fill. The light/dark switch
is in the account panel (Appearance), with the version at its foot.

Cloud only (2026-11-04, decided with the user): the app needs an account.
Signed out, the sign-in screen (or create an account) takes the window;
signed in, it shows a cloud business, never the PC's own books. With none
open, the business welcome (`ui/screens/welcome.rs`) lets the person create
one, accept an invitation or choose; the profile panel's Businesses switch businesses. Books
kept only on a PC are offered once per sign-in to move into a new business
(`sync::import`, the same mapping as the PWA's import script). Backups: Google
Drive copies (the "cloud backup", `app::drive`) are the business's Owner's
only (`Need::Owner`, B3 W9) and off until the Owner turns them on for that
business's books on that PC; "Turn on" asks Google for `drive.file` (Google
sign-in no longer does). Others see that only the Owner backs up to Drive. A daily copy also
goes to the backups folder (`acervus-daily-<business>-…`, newest 7 kept).
Updates: signed in and online, the app asks the Acervus site
(`/download/windows/info`) for the newest version every 6 hours
(`sync::update`, `app/update.rs`); "Version … is ready" then shows in the
account panel (the avatar's ring turns to it) and opens what's new with "Update now" (download, SHA-256
check, run the installer, quit). Each version's plain-words notes live in
`whats-new.json` (English and Spanish, MAJOR.MINOR); a test fails until they
match Cargo.toml, and the release workflow includes them in the draft release (a push only runs checks; the owner runs Release by hand for one approved commit: its 40-character `sha` and `build release draft <first 7 characters>`, tests the draft installer, then publishes it with `gh release edit vX.Y.Z --draft=false --latest`; the workflow is disabled since 2026-11-17 until the owner re-enables it).
Restore on a cloud business (admins, `ui/forms/restore.rs`) replaces the
business's books in the cloud for everyone (`imports:restoreBook`) after a
safety copy and the typed business name; Reset is refused there. An
encrypted Google Drive copy (`.acvb`, told by its first bytes) opens first
(`app/drive_restore.rs`): another business's is refused before any key,
then this PC's key or the one the Owner types (`ui/forms/backup_key.rs`,
it opens that copy only and is never kept); its books are decrypted to
`%TEMP%\acervus-restore`, deleted with the restore window, when the app
quits, or at the next launch.

Overview round 2 (2026-11-06, approved): the figure cards are solid, the
panel's own surface (`Palette::figure`; the PWA does the same at the end of
`src/hero.css`); in light the hero's words are dark (white was 2.4:1 on the
fog) and `faint` is #6B7177; a Reports tab follows Portfolio after a thin
line (admins and viewers; `ui/forms/reports.rs`, `services/reports.rs`,
`services/xlsx.rs`: a PDF page in the browser, a real .xlsx); Arrange is a
small ghost button at the hero's top right on the Overview.

Overview round 3 (2026-11-07, approved): admins see "Cards Option B", six
small cards with the business's totals (`hero_six`: portfolio, available
capital, lent out, available interest, interest earned, overdue; one row,
3 + 3 below 1,100px; amounts shrink to fit, never cut). Collectors and
viewers keep four cards they pick themselves, saved to their account like
the web (`services::hero_layout`, `app/prefs.rs`, `prefs:mine`/`prefs:save`,
also Interest earned's period; since P2-5c, below, the figures are per
business and the account's copy is only read); while arranging, those cards are pickers.
The top bar's counts are corner badges on the icons (`kit::Badge`): red for
overdue loans, amber for collector payments to confirm (admins), blue for
new messages on the bell.

Brand (2026-11-07): the ring-and-dot mark everywhere (`kit::Logo`,
`kit::paint_mark`, the web's `public/logo.svg` on its 512 grid); the app
icon `assets/icons/acervus.ico` is made from that SVG and is also the setup
program's icon. The installer is Option D (Visual Evolution P1-11,
2026-12-06): "Acervus Finance Setup", a white wizard (`WizardBackColor`,
Inno Setup 6.7 or newer, checked at compile time), opening on "Welcome to
Acervus" / "Lending, organized."; its side area is light neutral (#F4F6F9)
with the ring in Midnight and ACERVUS FINANCE under it, the pages between
show the ring alone on white. `scripts/make-installer-art.ps1` draws them
from `assets/logo.svg` (a copy of the web's `public/logo.svg`; copy it again
when the mark changes). Next stays Windows' own button (a Midnight one needs
a custom style file). VZ Labs stays the publisher in the version info and
Windows › Apps only. The launch splash (Visual Evolution P1-4b,
2026-12-06; replaced "Orbit") is the web's (`public/splash.js`, `#boot`):
on the colour theme's Mist (`Palette::boot`) the ring draws, the dot lands
and Acervus rolls up; a light sweeps the name if the app is still loading
1.85 s in, "Still loading…" after 10 s; once ready (`ready_to_show`: the
businesses' list has come and the books are on this PC or the cloud copy has
arrived; never later than 20 s) the screen fades in while the logo flies to
the rail's ring (`Motion::rail_mark`), else fades. Its timing is
`kit::SplashPlan`, run each frame by `tick_splash`; with Windows' animation
effects off it shows still and fades in 250 ms. The sign-in screen and the business welcome show one solid card
on a wash (below).

Overview look (Visual Evolution P1-5, 2026-12-07, the owner's picks 1A 2A
3A): the six figures have their lines again under the amount, as on the
web (gain on what was invested, share of the portfolio, loans out,
expenses, earned vs the period before, loans behind; `Caption`, arrows
`ArrowUpRight`/`ArrowDownRight`); their names are dotted (`kit::NameTip`)
with what each means on hover, no "i". Settings › Appearance has "Welcome
card: Light / Colored", this PC's `welcome_colored` (off by default, not
sent to the cloud): colored, the Overview's top card takes the theme's deep
colour (`Palette::welcome_card`, `WelcomeCard`; its tools take those
colours through `head_tools(h)`).
Slim welcome card (the owner's list, 2026-12-09; the web's computer card,
`src/overview.css` at 900px and wider, owner R1 · A and R5): the logo tile
52 (its logo 34, letters 17), the greeting 13 (the first name 14.5), the
business 24, the line under it 12.5; Search, Team and the bell 32
(`head_tools(h, Some(CARD_TOOL))`; other pages keep their own sizes); one
status line, a 28 icon and its title, no second line or page dots (the
first only with reduced motion). No switcher under the logo: businesses
switch in the profile panel. The week beside it is the web's compact one
(15 title, 26 arrows, 10.5/13 days) without the Next due line (the
Calendar has it). Light, dark and the colour theme paint from the new
settings at once (`update_settings` paints the settings it saved, not the
snapshot `reload` refreshes after; from P1-2a to
here a pick showed the previous one).
Motion that loops for as long as it shows (the rail's glow, the welcome
card's status line, the growth chart's pulse) runs at most
`motion::AMBIENT_FPS` (15) frames a second, `Animation::with_max_fps`:
each frame redraws the whole window, so uncapped they kept about a core
busy (owner's pick A, 2026-12-09). A new endless animation takes the cap.

Overview cards per business (Project 02 P2-5a, the owner's picks "P2: all
A", 2026-12-08): the layout is kept in the format both apps share
(`services::overview_web`, the PWA's `convex/overview.ts`: JSON blocks,
hidden, size), sizes Small, Medium or Large (a quarter, half or whole row;
`Size`, `Block::sizes`: Loans and capital and Clients S or M, the rest M or
L, reminders L), in the business's own settings (`overview_cards`; the
older `overview_layout2` line is still written for an older build). This
app's Needs attention today is the web's `attention`; Late and due soon,
Loans by status and the figures have no web card. Cards a newer app has
keep their place, hidden state and size through a save here. The new
default: Needs attention today beside Payments (a collector's own payments
in that place), then the chart beside where the money is, then Loans and
capital, Clients and the rest. On a cloud business the cards go with the
account per person and business (`app/overview_cards.rs`:
`overview:mine` when the business opens or the cloud comes back,
`overview:save` on Done); a change waits as its author's (their email,
`overview_pending`, "Saved on this PC") until the account takes it, so a
shared PC never sends one person's as another's; otherwise the account's
copy wins. The first time a person opens a business with nothing there,
this PC's layout goes up if it was arranged, else the default (pick 7A,
`OverviewLayout::carried`). Books kept only on this PC send nothing.
Arranging (P2-5b, pick 5A; `ui/screens/customize.rs`) works on a draft
(`overview_draft`, `shown_layout`) shown on the Overview itself: each card
framed with its bar (drag, arrows, its sizes, Hide) and its own links and
buttons off (an occluding layer), the hidden ones in Add a card (P2-6c). Done keeps
it ("Overview saved", or "Saved on this PC…" when the account hasn't taken
it); Cancel, Escape, Back or leaving the page ask "Discard your changes?"
when something changed; Restore default changes the draft only; switching
business or signing out drops it. While a change waits, a note under
Arrange says it is saved on this PC. The four figure pickers still save at
once. Debug start: `customize`.
Figures per business (P2-5c, pick 3A): the four figures collectors and
accountants pick are kept per person and business, in the same account row
as the cards (`overview:save`'s `hero`; `hero_owner`, `hero_pending`,
`figures_step`), and wait as their author's like the cards. A business with
none there starts from this PC's if they are known to be this person's
(`hero_owner`; an older build's have none), else from the account's older
copy (`prefs:mine`'s `hero`, now only read: `starting_figures`). They go up
only once the person's cards there are settled with the account (a row made
by the figures alone would read as the default cards), and an answer asked
for before a pick never undoes it (`figure_picks`). The interest period and
the tour stay per account.
Card links (P2-6a, the plan's table): every Overview card opens its section
(`card_opens`, `kit::Opens`: the hand, the figures' arrow on hover; not
while arranging): Needs attention today the late loans, Payments and My
recent payments Payments, the growth chart Portfolio, Where your money is
and Loans and capital Money, Clients Clients, the reminders the Calendar's
week on today (`CardLink::LateLoans`, `CardLink::CalendarToday`). Rows and
buttons inside keep their own clicks: the kit's `Button` and `ListRow`,
`open_row` and the cards' own links stop theirs from reaching the card.
None starts a money action. A card a role may no longer see leaves the page
and keeps its place. Anything new that takes a click inside an Overview card
stops it (`cx.stop_propagation()`, or use a kit control), else the card
opens too.
The six newer cards (P2-6b, the web's item 10; `Block::NEW`, drawn in
`ui/screens/more_cards.rs`, the sums in `services::more_cards`, which only
add up what the Calendar, the late loans, each loan's payoff and the
payments hold): Due today (S keeps the total, M lists four, L ten; opens the
Calendar on today), Overdue loans (behind in all, then 1–30, 31–90 and over
90 days; the late loans), Next 7 days (a bar a day, today's in the accent,
the total and the busiest day; the Calendar's week) for everyone; Collected
this month (against the same days of last month; Payments, this month), Cash
on hand (the two accounts; Money) and Top balances (the active loans with
the most to pay off, five at M, ten at L; open loans) for those who see the
books. They are hidden until added (the default, and a saved layout that
never named them: `unseen_hidden`, the web's `parseLayout`). Their web
names are due, late, week, coll, cash, top; the older line (`key`) leaves
them out (an older build has none). Who may have which card is
`blocks_for(role)` in `customize.rs`. Loan rows on the Overview's cards are
`loan_row`.
Add a card (P2-6c, pick 9A; the web's `overview-gallery.tsx`): while
arranging, "Add a card" in the bar (marked New while some are) opens a
drawer from the right (`ui/screens/card_library.rs`, the drawers' glass)
with the cards the person may have and the draft hides: New ones first, then
"Hidden from your Overview", each drawn small (`preview`), with what it is,
its sizes and Add (to the draft, at the end: `add_card`). It replaced the
hidden tray. New is a newer card (`Block::NEW`) the person hasn't seen in
the library; opening it marks them all seen (`services::card_library`),
per person and business: this PC's `overview_seen` with `seen_owner`, and
the account's row (`overview:save`'s `seen`, the web's names, at most 40;
with the cards on Done, else alone at the next answer once the cards are
settled, `may_go_alone`; both copies count). Ending arranging or switching
business closes it. Debug start: `library`.
Sticky Notes (P2-7, pick 8A; `Block::Notes`, web name `notes`, S/M/L, in
`Block::NEW` so it starts in the library; everyone may have it; it opens
nothing): one plain-text note per person and business, typed in the card
(`notes_card` in `more_cards.rs`, a gpui-component `Textarea` with no frame).
At most 2,000 characters as the account counts them (UTF-16; a longer paste
is cut, `sticky_note::cut`), control characters but tabs and line breaks
dropped (`clean`). It is kept on this PC 1 second after typing stops, when
the box loses focus, on leaving the Overview, before the books change and
when the window closes (`app/sticky_note.rs`, `keep_typed_note`), under the
person's email (`note:<email>`, `Store::pref`; `note:` on books kept only on
this PC, where nothing goes up), so on a shared PC one person's note never
shows for another. On a cloud business it then goes up (`notes:save`) and
says "Saved on this PC" until the account takes it, then "Saved"; near the
limit it says how many characters are left. The account's copy
(`notes:mine`) is read with the cards and when the Overview opens (Back
too), only while the card is on it; it wins unless a change waits here, the
box is being typed in or has focus, or a note was kept here since it was
asked for (`note_keeps`; `services::sticky_note::step`). Restore, Move
books and the data export never send it; the daily and Drive copies, being
copies of the whole file, carry every note this PC keeps for that business
(on a shared PC, others' too, in the Owner's Drive copy; the owner kept
this, 2026-12-09). Debug start: `notes`
(the card first, with a made-up note).

Drawers (Visual Evolution P1-6, 2026-12-07, the owner's picks 1A–5A): the
profile panel (the web's item 9, `render_profile_panel` in `app/account.rs`;
replaced the account menu) and the Team drawer (`app/team.rs`) are
`kit::GlassDrawer`s: full height, the profile panel 560 wide from the rail,
the Team drawer 470 from the right, in the drawers' glass
(`Palette::glass`: the surface at 92%, since Windows can't blur behind it;
the web is 76% with a blur), the inner edge fading into the page over 84px
and the whole window faded towards the ground (62%) behind, rail included.
The panel: who you are (Edit profile, Close); Sync with how the app is
doing and each problem under it with its button (opens Settings › Data),
Help, Change history (not collectors), Reports (those who may); Businesses; This app (Back up database for
those who could before, Take the tour, Sign out with the version); a bar with
New business (online), light/dark (this PC's, System stays in Appearance) and
Settings. Change history has its own page since P1-8a (below). No
soft light in the corner (GPUI has no radial gradient). Debug starts:
`account`, `team-drawer-open`.

Pickers (Visual Evolution P1-7a, 2026-12-07, the owner's picks 1A 2B): the
web's item 6 rows. Record payment's loan and installment and New loan's
client stay gpui-component `Select`s (search, keys, Escape closing only the
list) whose choices draw on two lines (`kit::PickRow`; the wording is
`ui::pick_rows`, the web's `src/lib/pick-rows.ts`): the name with the
amount that pays it off, then the reference and its status in words (red
late, amber due); "#3 · Dec 4" with what it owes; "Client #0104 · 2 open
loans". The chosen one shows the same two lines in the field. One typed
letter finds the names starting with it, more finds the name or the
reference. A choice counts as typing (`Changed::ask_or`, the forms'
`chose`). The loans stay A–Z by client (2B, not the web's overdue first).
The collector menu lists No collector, you, then the others A–Z, each with
their clients (`collector_people`, counted once per screen); the Clients
filter lists the people in the same order.

Sheets and saving (Visual Evolution P1-7b, 2026-12-07, the owner's picks
3A–6A): the six money forms (client, loan, payment, capital, entry, adjust)
confirm on their Save button: it turns into a check with "Saved" in the
positive colour, or "Saved here" in the accent while the app is offline
(`forms::saved_answer`, `kit::Saved`, `Button::saved`, `sheet::save_footer`),
holds `Saved::pause` (about 1.2 s; the hold alone with reduced motion) and
the form closes by itself (`sheet::hold_then`); the payment's Undo toast comes
after. Saves here are instant, so there is no spinning phase. While it holds,
the form takes no second save (the guard is in the loan's `submit_with`, so
"Lend and add capital" too), no clicks or keys (`Changed::watch_held`, so
nothing opens over it before `hold_then` closes the dialog on top), and
Escape and Cancel wait (`dialogs::Held`, `Changed::ask_form`). If the window
goes away during the hold, the save is kept and only its message and
follow-ups are skipped. The payment's Undo takes its operation id at the
save, not after the hold. The old centre "Payment saved" check (`SavedCheck`) is
gone: the button says it. Every dialog rises in (`FadeSlide`, the receipt
window too) over the window faded towards the page colour, as behind the
drawers (the gpui theme's `overlay` is `Palette::glass().fade`; the
Settings veil too); "grow from where you tapped" is a recorded Windows
difference. The B3 dialogs (Drive key, Drive trash, Backup key) take the
sheet look (`sheet::frame`, `sheet::tall` fields), words and behaviour
unchanged. Small controls take clicks over a 44 × 44 area without changing
how they look (the web's U8): `kit::interact::reach`, an invisible absolute
layer that carries the click, tooltip and cursor (not negative margins: a
row sized to its content counts such a child as nothing wide), and
`Button::reach`/`Dropdown::reach` for icon-only buttons (the face keeps
Enter and Space, the area takes the pointer). Used on the
Overview calendar's arrows (now 12 apart, so their areas don't overlap), the
interest-period button, and search, Team and the bell.

Lists and screens (Visual Evolution P1-8a, 2026-12-07, the owner's picks
1A 2A): Change history (`Route::History`, `ui/screens/history_next.rs`; the
web's `history.tsx`) opens from the profile panel for everyone but
collectors, on a cloud business. It reads the cloud's `data:changes` 40 at a
time with Load more (the change log on this PC has no "who"), names records
from the books on this PC by their cloud ids (`Store::cloud_ids`) and the
team from `businesses:members`, and writes each change in plain words with
`ui::history_text` (a port of the web's `history-text.ts`; the app's own late
fee updates on a loan fold into one row). Created / Changed / Deleted, old →
new, date · who, the reason. While the first page loads, `kit::Skeleton`
rows show (only past 300 ms, then at least 400 ms: `SkeletonClock`); offline
or unreachable, "The history needs a connection." (an unreachable read gets
Try again); a refusal says so with Try again; none yet, "No changes yet.".
Opened offline, it reads once the app is back online. The one-off empty and
notice blocks are gone: `kit::Empty` (the web's `.empty`: a faded glyph, an
optional title, the words, an optional action) and `kit::Banner` with the
web's five tones (`BannerTone`: Offline, Warn, Error, Info, Ok; an icon,
the words, an optional action) on every screen and form (`forms::error_banner`
is a Banner), words and buttons unchanged. Debug starts: `history`,
`history-demo` (made-up changes), `history-skeleton` (still loading),
`history-offline` (the page with no answer from the cloud); the last three
only in the isolated demo.
Motion and small matches (P1-8b, the owner's picks 3A–6A): the + crossfades
into a × (each turning a quarter, no blur: `fab::swap_icon`) and its choices
come up out of the button, the nearest first, 30 ms apart (`motion::arrival`;
GPUI can't scale a box, so they rise and fade without growing). When an
Overview figure changes after it first showed, the new amount is uncovered
from the left over 640 ms (`kit::Wipe`, the web's `.mask-wipe`: clipped twice
for a soft edge; `CountUp::wipe` on the six, `GlassFigure` on the four); the
first showing still counts up. When the unread messages rise, the bell swings
0.8 s and its count pops (`Cloud::bell_rings`; never for the first list after
launch or a business switch). All of these are still with reduced motion.
Small matches: the Calendar page's arrows take the 44 px reach; an archived
client's page says "Archived client."; deleting a client says only clients
without loans can be deleted and the deletion stays in the history; the
Spanish Money tabs are Entradas/Salidas and Portfolio says "rendimiento";
To confirm, empty, says "No payments waiting for confirmation.".
Sync and updates (P1-9a, the owner's picks 1A 3A 4A): only what is shown
changed; sending, retrying and refusing stay as they were. A banner over
every page says how sync stands (the web's `StatusBanner`,
`sync_banner`/`banner_says` in `ui/screens/sync.rs`): offline (with what
waits; a hairline, since its grey is the page's ground), "Syncing n
change(s)…" with a turning icon (`Banner::spinning`) and View, "Up to date.
Your changes reached the server." for 2 s once nothing waits and the cloud
accepted one of them for this business (`SyncStatus::waiting`, offline ones
included; `Cloud::accepted_here`, so a switch or Undo of an unsent change
never says it), or changes to review with Review; nothing while all is well, before a business is chosen or
when the version is too old (the profile panel says that). Settings › Data
says when the copy last came ("Connected. Last sync …",
`Cloud::synced_at`), lists "Needs your review" and "Waiting to sync" (each
change with what it is and Pending, or Sending… while online), and Discard
asks first (`ask_discard`). The update download lives in the app
(`Updates::download`/`download_error`), so Settings › About shows the same
bar and closing the update window loses nothing; only one runs. The app
closes for the installer only while the update window is open, as before;
closed, a form may hold unsaved work, so it says the installer is open and
leaves closing to the person. The review banner says "need your review"
without the web's "made offline": on Windows refused changes aren't only
offline ones. Debug starts (isolated demo): `sync-offline`, `sync-sending`,
`sync-review`, `sync-done` (made-up waiting changes, `Store::demo_outbox`)
and `about-download`.
Row markers (P1-9b, the owner's pick 2A): on a linked business, a client,
payment or money entry the cloud's copy hasn't got yet (no `remote_ids` row:
`replica::not_in_cloud`, `Store::not_in_cloud(entity)`, each screen asking
for its own) shows an amber "Pending" on
its row in Clients, Payments and Money (`pending_mark`; a click opens
Settings › Data, not the row) and "Saved on this PC · not synced yet" in
place of the contact on Clients, "not synced" after the other details on
Payments and Money. It goes when the next copy from the cloud has it, not at
the answer. Refused changes aren't replayed here, so their rows don't show:
the banner and Settings › Data cover them. Books kept only on this PC never
show it. Debug start (isolated demo): `sync-pending` (`Store::demo_as_replica`
marks the demo's books as the cloud's copy, then a client, payment and
expense are saved here, offline, with nothing in the outbox; the demo
helpers refuse a database not marked synthetic). Money marks only its
entries: a new payment shows Pending on Payments, not on Money.

Quick look (Visual Evolution P1-10a, the owner's pick 1A; the web's
`src/first-run.css`): the tour (`kit::Tour`) dims the page
(`Palette::tour_dim`, navy at 55% in every theme) with a rounded hole around
what a step explains, a soft glow and a 3px ring in `Palette::primary`
(Ocean in Midnight), all drawn as paths since GPUI's shadows fill their
box; a line draws from the card's nearest side to it (420 ms, the card
marks itself as `tour-card` so the line knows where it is); the card sits
beside the target on windows 700 wide or more, else under or over it
(kept inside the window, so it may cover part of a very tall target). Each
middle step shows its group as a chip ("Your numbers", "Doing things", "Finding things", "Your work", "After you collect", `TourStep::group`)
and the steps as linked groups of dots (`kit::tour::chain`, the web's), with
Skip tutorial in the actions row on the welcome, under the card on the middle
steps and none on the last. Nothing behind takes clicks while it shows, but
the page still scrolls under the dim; Escape skips it on the Overview when no
settings popup or dialog is open. "Needs attention today" on the Overview is
a target again (`today`). With reduced motion the line is drawn at once. Debug start:
`tour-<n>` (the tour at step n).

First sign-in (Visual Evolution P1-10b, the owner's picks 2A–5A; the web's
`src/screens/setup-card.tsx`, `src/lib/first-run.ts`): while the setup waits
(`setup_waits`: someone who may add capital and lend, so the Owner and
Admins; online; a business with no loan, once its copy from the cloud has
come, so a business just opened on this PC never flashes it), the tour opens on a new owner's
welcome ("Welcome, {first}", the two parts linked, Set up your book marked
Must do, "Skip to the setup"; `kit::TourWelcome`) and ends on "Now, set up
your book" / "On to the setup" (`kit::TourFinish`). The old checklist in
the Arrange editor is gone: the Overview shows "Set up your lending book"
after the banners (`ui/screens/setup_card.rs`): Your money (capital) and
Your first loan (client, loan), "n of 3 done", the next step lit with the
primary button, done ones with a check, a dashed line through the numbers
that fills to the next step (700 ms). Ending or skipping the tour, or once a
start for someone who has seen it (1.4 s after the Overview opens), brings
it forward as a must-do: the page dims around the card as the tour lights a
step (`kit::spotlight_only`; only the card takes clicks, the page still
scrolls), with "Do it later" (until the next start) and Escape. Its forms
open over it. The first loan saved on that business while it showed brings
"Your book is ready" once ("Go to my Overview", Escape; `setup_after`). The web shows the
setup to Managers too; here they can't add capital, so they don't see it.
Debug starts (isolated demo): `setup` (the card over the demo's books, the
loan to do), `setup-must`, `setup-ready`; with `sync-pending+setup+tour-0`
the welcome, `tour-7` the last card.

Window sizes (Visual Evolution P1-12a, 2026-12-07, the owner's picks 1A–5A;
measured by logical window size on a 100% screen, not on real 125–200%
screens): under 660px of window height the rail keeps its sections and the
profile face, Help and Settings stay in the profile panel
(`frame::rail_has_foot`). Money's top row is the web's (`TopFit`): under 700
of content, Cash on hand across the row and the two accounts side by side;
amounts never wrap and shrink to fit. Sheet forms keep Cancel and Save in
view: the fields scroll above the footer (`sheet::pinned(fields, footer,
window)`, `fields_room`, sized for a sheet opened over another; the footer
carries the `sheet-footer` debug selector). Every sheet form with a footer
uses it except Delete my account and the Drive key's last step, left as they
were (short). The Loans table shows Next and then Lent with Paid back only
while the client's name keeps 160px (`loan_columns`). The six figures' lines
wrap at their spaces only (GPUI also breaks after "(" and "+"); a Settings
row puts its control under the words when they'd get less than 200px.

Signed-out look (V1, 2026-11-25, the owner's D51; ships as 0.16.2; its
colors replaced by Midnight in P1-4a, end of this paragraph): the
sign-in screen and the business welcome take the web sign-in's colors,
`Palette::signed_out(dark)` (Deep Emerald on a sage wash, `Palette::wash`;
mint in dark), the mark on a Deep Emerald tile (`Logo::colors`), soft
fields with a green focus ring (`sign_in.rs` `field`). Their buttons draw
from that set with `Button::palette`. The owner approved trying these two
builders on the sign-in screen instead of the Overview, which must stay
graphite. The signed-in app keeps its colors until its own redesign. The
fields' caret and selection still come from the app theme. The browser
page after Google (`sync::google_page`, D48) has the same look in the app's
light or dark: one self-contained page, a check that draws once (amber when
it didn't finish), and every reply from the local port carries a CSP that
loads nothing else (`auth::CSP`).
Midnight since Visual Evolution P1-4a (2026-12-06): `Palette::signed_out` and
the Google page take the web's `.auth` colors (navy #101D35 on the Mist,
a two-colour wash here; #1E2F4A tile in dark), whatever colour theme the
person picked; their buttons stay navy, not the app's Ocean.

Clean look (2026-11-09, the owner's pick from a drawing; replaces the
hero picture and glass): a plain grey page (#F2F2F0; #0E1012 in dark) with
white cards (#17191C) and thin edges, no picture, no panel. A bar on top
(`app/hero.rs`) holds the mark and "Acervus.", the sections as pills (the
open one filled black, white in dark; counts after the word), search in the
middle, the bell and the account; the page starts with the greeting, the
business (opens the switcher) · the date, and Arrange on the Overview.
Graphite is the accent; colors only mean something (green paid, red late,
amber waiting, blue lent and news). The Overview gained "Needs attention
today" and "Loans by status" (`ui/screens/today.rs`); the old list is
"Late and due soon". The web's twin is `src/clean.css`.
Life (2026-11-10, the owner's list; Overview first): the six cards count
up (`CountUp`, waiting at zero under the splash) and lift under the
pointer (`GlassFigure::compact`), the money and status bars fill
(`kit::motion::fill_in`), the growth chart's newest point glows and
pulses (`charts/line.rs`), and search is a round magnifying glass beside
the bell. Screens already fade in (`motion::rise`). The web does the same
at the end of `src/clean.css`, with its screens fading instead of sliding.

Usability round (2026-11-10, the owner approved all 14 review items and a
welcome tour; both apps): status words explain themselves (`DisplayStatus::hint`,
a tooltip on the loan page, a line for defaulted or restructured loans); the
six cards' names say what each means under the pointer (`six_hint`;
a dotted underline, `kit::NameTip`, since Visual Evolution P1-5); the payment form
starts with oldest first and says in plain words what the amount pays
(`covers_line`), the other ways under "Apply it another way", the charge
under "+ Add a charge"; the loan form says the loan in one sentence
(`loan_sentence`) and who each type suits (`Method::suits`); short of
capital, "Add … of capital" opens the capital form over the loan form
(`open_capital_for`, `CapitalForm::prefilled`); a new payment's toast offers
Undo (`notify_with_action`; `kit::Toast` takes clicks only on its button;
`kit::Callback`); clearer unexpected errors; the receipt pages are "Business
and client details" and "What receipts show" (the format leads it); search
is a real box from any screen (`app/search.rs`, Ctrl+F); Help
(`open_help`, the account panel and Settings › About); the welcome tour
(`kit::Tour`, `tour_mark` on what it points at, `app/tour.rs`: offered once,
finished or skipped kept with the account as `prefs.tour`, replayed from the
account panel, Settings and Help); and the Calendar (`Route::Calendar`,
`services::calendar`). Debug starts: `calendar`, `tour`, `help`.
Undo after a new payment goes by the change's operation id, never the PC's
number for it (`undo_payment`: unsent, it leaves the outbox; sent, an
admin's is deleted by its cloud id, a collector's is taken back with
`payments:withdraw`). Profile (roadmap 41, `app/profile.rs`,
`ui/forms/profile.rs`): the account panel shows the name, the email under it
and the photo (`StatusAvatar::photo`), from `account:profile`; Edit profile
changes them. Icons are bundled one by one (`icon_assets!` in main.rs): a new
`IconName` draws nothing until it is listed there. WhatsApp buttons show
WhatsApp's own mark in its green (`ui::pictures::whatsapp`,
`assets/whatsapp.svg`). Settings › Receipts and messages, under the receipt settings for the Owner
and Admins (`ui/forms/wa_text.rs`): the business's own wording, `ReceiptText.wa` by
`WaMsg`, stored as `receipt_wa_*` with the receipt wording (every form that
saves `ReceiptText` must keep `wa`). Cloud sync is a status band and a
Google Drive card (`ui/screens/sync.rs`); the businesses list shows only
while none is chosen; "Delete this business" is in Settings › Business.

Money round (0.15, 2026-11-10, the owner approved the proposals at
https://claude.ai/artifact/1Nx1BVFvq29LnuuXGJKpWn): each loan's way of
charging late fees (`FeeMode`: installment, monthly, overdue, balance;
`Plan::fee_mode`, `InstallmentState::fee_assessed`/`fee_charges`), its
interest reinvested from a date (`Loan::reinvest`, `portfolio::Reinvest`,
split in the cash accounts' moves; late fees stay profit), both stored in
migration 9 and synced (`lateFeeMode`, `reinvest`, the settings'
`lateFeeMode`/`defaultReinvest`), and "Lend and add capital"
(`LoanChoices::add_capital`, `addCapital` to the cloud). The web engine
(shared/domain) is cross-checked against these files by
tools/engine-oracle in the PWA repo: regenerate its vectors after any engine
change.

Loan numbers and count-up (2026-11-10, the owner's call; for the next
update, both apps): a loan is named by its number among its client's loans
(#01, #02…, `Snapshot::loan_no`, `number_loans`; the PWA's `numberLoans`),
never the record number, which would tell a client how many loans the
business has. The loan id stays the key everywhere else (routes, sync,
the data export).

Loan references (V2 slice 4, the owner's picks R1–R6 and W1–W3,
2026-12-05; replaces "worked out on the device, nothing stored" above):
each client has a permanent number from 0100 and each loan its number for
that client and a frozen reference, "PA-0128-03" (migration 14:
`clients.client_number`/`next_loan_number`, `loans.loan_number`/`ref`;
the rule is `domain::references`, the web's `shared/references.ts`).
It was 13 until 0.17.2's chosen splits (`payments.split_choice`) took 13
on `main` and were merged in (2026-12-07); a file a pre-release build left
at 13 with the references gets the split column and is recorded as 14
(`repair_pre_release_v2` in `database/mod.rs`).
Counters only go forward, so a deleted loan leaves a gap; a reference once
given never changes, not even when the letters do (new loans only). A
linked business takes its numbers from the cloud (`sync::replica`; its
letters are app setting `ref_prefix`, and it has no counter here). Books
kept only on this PC number themselves (`services::numbering`): in the
transaction that saves the client or loan, and once for older books when
they open or are restored (oldest first, so each loan keeps its "#02").
Their counter is app setting `next_client_number`; their letters are
`ref_prefix` if set, else from the business name. Moving them to the cloud
sends the numbers and `numbering` (`sync::import`; numbers the cloud would
refuse are left for it to give). No MIN_DESKTOP_VERSION raise: older
builds ignore the new fields. The figures on the
client and loan pages, Portfolio, and the Loans and Payments headers count
up like the Overview's (`Stat::counting_money`, `CountUp`).

Team roles (0.16, roadmap 45, the owner approved all eight decisions
2026-11-11: https://claude.ai/artifact/NSuCXjhMTVrkb2BfhG8Pp3): Owner,
Admin, Manager, Accountant, Collector (`wire::Role`; a stored "viewer" reads
as Accountant). What each may do is `Role::allows(Need)`, the same list as
the PWA's `shared/roles.ts` (change both together; the cloud checks every
function, the apps only hide). Exactly one Owner: only they delete the
business or hand it to an Admin (`businesses:transferOwnership`, Settings ›
Team); nobody can remove or demote them. Managers lend, confirm collectors'
payments and manage collectors, without capital (not even "Lend and add
capital"), settings or deletions; Accountants see the books and record
expenses and income. Screens ask `self.can(Need::…)` for the specific thing.
Existing teams move once (`migrations:roles`, run by the PWA's deploy
workflow). MIN_DESKTOP_VERSION is 0.16.0.

Team section (roadmap 58, step 1, the owner approved the proposal and the
web look 2026-11-11: https://claude.ai/artifact/JbAJr5H8wxLFWmujp8SQDe):
businesses with more than one person get a Team column on the right of
every screen in windows 1,600px and wider (`app/team.rs`, folds to faces,
this PC's `team_folded`; the page beside it is up to 1,640px,
`hero::page_pad`), else a people button by the bell opening the same list.
The list is `team:list` (worker subscription, `Event::Team`; collectors
see only the Owner, Admins and Managers), ordered and worded by
`services::team`. "I'm here" (`team:beat`) once a minute while the window
is in front, `team:leave` when it goes to the back. Edit profile has the
phone teams see (Copy number, WhatsApp) and "Show my team when I'm online".
The web's twin is src/ui/team.tsx. Debug starts: `team` (made-up people),
`team-open`, `team-drawer`, `team-drawer-open`; `confirm-demo` (Payments › To
confirm with made-up collected payments; with `+settings-team`, Settings ›
Team with made-up people; both only in the isolated demo); `collector-demo` and
`accountant-demo` (the same payments as that role gets them, on the Overview;
add `+confirm-tab` for Payments › To confirm); `scroll-end` (the page scrolled to
its end). To confirm is for everyone on a
cloud business; only those who may confirm get Confirm, Reject, Confirm all.

Platform administrators (roadmap 46, the owner approved all six decisions
2026-11-11: https://claude.ai/artifact/6vSuRTf7kHk6C6cPiLX33Q): VZ Labs'
people live only in the cloud (the PWA's `convex/platform.ts` and
`docs/PLATFORM-ADMINS.md`). The desktop's part is the Owner's row in
Settings › Business, "Let Acervus support see your books": 1 hour unless
they pick 24 hours or 7 days, granted by "Allow for …" (the button names the
length, P1 of 2026-11-12), "End support access", what support will see, and
the latest opening; plus a notice on the Overview for the Owner and Admins
while it lasts, with "End now" for the Owner (`app/support.rs`, asked again
every 5 minutes; `platform:supportAccess`/`grantSupport`/`endSupport`).

Phase A on Windows: the support row and
notice above, and account deletion waits 30 days (`ui/forms/business.rs`);
when `account:profile` says a deletion is waiting, the app says so once per
session with "Keep my account" (`app/profile.rs`, `tell_deletion`).

Motion and Customize (2026-11-03, approved and rolled out): the Overview can
be arranged (blocks shown, hidden, reordered, half or full width; figures
shown, hidden, reordered), saved as this PC's `overview_layout` setting
(sizes and the account since P2-5a, a draft kept only on Done since P2-5b,
above).
Lists rise in (`kit::motion::row_in`, a just-recorded payment glows),
confirmed or rejected collector payments fold away, Settings pages slide,
loan paid-back bars fill (`components::filling_bar`), both growth charts are
animated, and every `StatCards` lifts under the pointer. Debug builds
optimize dependencies (`[profile.dev.package."*"]`) so motion stays smooth.

Kit contents: `Button` (Primary, Secondary, Ghost, Danger, DangerGhost;
Mini/Small/Medium; `.loading`, `.selected`, `.suffix`, `.prefix` for a mark
in its own colors, `.wide` for a full-width button, `.rest_ink` for a
button's ink at rest on a picture or a card; approved 2026-10-30;
`.palette` for the signed-out screens' colors, 2026-11-25; `.saved` with
`Saved` for a form's check, `.reach` for a 44 × 44 area, P1-7b),
`Banner` (a notice in a `BannerTone`, `.icon`, `.glyph`, `.action`), `Empty`
(an empty list's glyph and words, `.title`, `.action`), `Skeleton` +
`SkeletonClock` (rows while a cloud page loads, P1-8a), `Wipe` (a changed
amount uncovered from the left, P1-8b), `Banner::spinning` (P1-9a),
`Card` (+ `face` for its shaded fill), `Stat` (`.chip`), `GlassFigure`
(the hero's figures: `.big`, `.row` with a `FigureTone`, `.action`,
`.body` for other content, `.compact` for the six small cards), `Badge`
(a count with a `BadgeTone`: Alert, Waiting, Info; placed on an icon's
corner), `Logo` (the mark, `.edge` on dark backgrounds, `.colors` for
another tile and ink),
`StatCards` (`.lifting` lifts cards under the pointer, `.keys`, `.frame`,
`.glide`), `ListRow` (`.muted`, `.boxed`, `.rise(i)`, `.fresh`), `Chip`
(`.spinning`, `.done`), `CountUp`, `GlassDrawer` (a full-height panel from one side in the
drawers' glass, the window faded behind; `DrawerSide`), `NameTip` (a name with a dotted underline that explains
itself on hover), `Glide` (slides a block to its new place
while armed), `Splash` (the launch splash, also after signing
in), `Toast` (the bottom-center message from `notify_success`/`notify_error`;
it takes no clicks, so it never blocks a button), `kit::motion` (rise, shake, pop, swing), `Segmented` (`Segmented::pick`, cells
fit their labels), `Dropdown` + `DropdownItem` (`.danger`, `.disabled`,
`.hint`), `Opens` (a whole card that opens its place, P2-6a), `Overlay`, `PickRow` (a picker's choice on two lines,
`PickTone`), `SortHeader` + `Sort` (sortable column header, `.right`
for number columns; used on Clients and Loans, approved 2026-10-27), and
`kit::interact` (hover state, color mixing) for custom elements that need
the same springs. Searching and sorting rules live in `ui::lists`.

## Principles

- **SOLID**: a component does one job and is extended through builder
  methods (`.suffix()`, `.action()`), not by editing it for each caller.
  Screens depend on `ui::kit` and `ui::theme`, never on raw values.
- **DRY**: if a pattern appears a third time, it becomes a kit component or
  a token. No copy-pasted rows, cards or buttons.
- **KISS**: the smallest API that covers real uses. No speculative options.

## Styling rules

- Colors come from `Palette` (`theme::palette(cx)`). No hex values in screens.
- Type comes from `theme::text::*` roles via `.typeset(...)`. No raw
  `text_size` + `font_weight` pairs in new code.
- Depth comes from `theme::Elevation` (`Flat`, `Raised`, `Lifted`, `Floating`).
- Motion comes from `theme::motion` springs (`CONTROL`, `GLIDE`, `RISE`,
  `FADE`). No linear or fixed-duration transitions on controls.
- Numbers: tabular figures (`theme::tabular()`) always; amounts in lists,
  tables and columns are right-aligned. Money is never truncated.
- Layout: branch on `theme::Width` (`Compact`/`Medium`/`Wide`/`Ultra`) from
  `VzApp::content_width`. The content column uses the full window width.
- Text: every string goes through `t(...)` / `tr!(...)` with English and Spanish.
  Papiamentu and Dutch (Beta) come from `src/translations.json`, keyed by the
  English text; a new string needs its entry there or `cargo test` fails.

## Checks before handing back

- `cargo fmt`, `cargo clippy --all-targets`, `cargo test`.
- The user keeps the app open from `target/debug` or `target/release`.
  Windows locks a running exe, so close it, rebuild, and relaunch it after
  UI changes.
- Receipts (`src/services/receipt.rs`) are US Letter pages, except a payment
  receipt on a receipt printer's roll (`Settings::receipt_paper`, this PC's:
  58, 80 or 112 mm), which is always the short "next payment" receipt
  (`render_next`, also the business's `receipt_format` choice, synced as
  `receiptFormat`); the web's twin is `src/receipts/receipt.ts`. `PAYMENT_PAGE_ROWS`
  and `LOAN_PAGE_ROWS` were measured by printing sample receipts to PDF with
  headless Edge (`msedge --headless=new --no-pdf-header-footer
  --print-to-pdf=<out.pdf> file:///<receipt.html>`) from a scratch database.
  After changing receipt CSS, measure again so the "continues on the next
  page" note matches the real page count. The loan receipt's note uses
  `LOAN_TEXT_PT` and friends, measured the same way with long custom wording.
  A receipt opens in the receipt window (V2 slice 3, `app/receipt_window.rs`):
  its facts, this PC's paper, WhatsApp (payment receipts), Save PDF (headless
  Edge prints a Letter page, `services/edge_pdf.rs`; the print window when Edge
  fails) and Print (the browser's print window); nothing prints by itself.
- The privacy screen (V2 slice 5, `app/privacy.rs`) covers the whole window,
  popups included, after the minutes without use this PC chose (Settings ›
  Privacy, 2 by default, Off) and when the window is minimized; not when it
  only loses focus. Keys are watched with `cx.intercept_keystrokes` (they
  reach dialogs without passing through the app's tree), and the cover takes
  the keyboard while it shows: GPUI still hands a stopped key to the first
  capture listener on the focus path, which would mark an open form as typed
  in. Its `deferred` priority, 1000, keeps it above popups (100).
- Form tests run in a GPUI test window (`#[gpui::test]`, dev-dependency
  `gpui-pre` with `test-support`). In a test module that does `use super::*`
  over the kit's glob import, add `use core::prelude::v1::test;` and
  `use ::gpui;`, or the macro recurses or is ambiguous. Never let a test print
  a receipt: an in-memory store writes files next to the working directory.
  `ui::forms::test_app` builds the app in a test window.
- The Windows Open window is `file_picker` (not GPUI's `prompt_for_paths`,
  which fails with 0x80004005 on some PCs) and opening files or folders is
  `shell` (not `open_with_system`/`reveal_path`, which fail silently).
  `cargo test -- --ignored file_windows_open` shows and closes every kind of
  Open window for a moment.
- The app runs once per database (`instance`): a second start brings the open
  window forward and exits, and a demo database (`ACERVUS_DB`) still runs beside it.
- For screenshots use a demo database, never the user's data:
  `cargo run --example seed_demo -- <new.db>` and launch with
  `ACERVUS_DB=<new.db>`; in debug builds `ACERVUS_START` opens a screen
  or dialog at launch (`clients`, `loans`, `analytics`, `settings`, `payments`, `messages`, `loan-<n>`, `client-<n>`,
  `new-record`, `new-income`, `new-payment`, `wording`, `settings-receipts`, `settings-team`,
  `settings-business`, `settings-formats`, `customize` (arranging the Overview), `library` (with Add a card open), `notes` (the Sticky Notes card first, with a made-up note), `reports` (the Reports window), `account` (the profile panel open), `add` (the "+" stack open), `pay-<loan>[-<amount>]` (the payment form on that loan, amount typed), `receipt-<payment>` and `loan-receipt-<loan>` (the receipt window), `privacy` (the privacy screen's cover), `saved` (the "Payment saved" message); several join with "+" (`switcher+account`), `toasts` (a form with two messages over it), `sign-in`, `sign-up` (both as the required screen, with no way back), `move-books` (the offer to move the PC's own books to the cloud), `update` (the "Update available" window with made-up notes), `welcome`, `choose`, `switcher`, `drive` and `restore` (the business welcome: none yet with an invitation, or two to pick from; then the header's business switcher with the demo database as the first; then Settings with the Google Drive card; then the restore warning, which needs a demo database with a `sync_state` row for business `b1`; signed in offline as a made-up person), `drive-key` and `drive-enter` (the Google Drive recovery key dialog: a new made-up key, or asking for the key of copies already in Drive), `restore-key` (asking for the recovery key of an encrypted Drive copy being restored), `drive-trash` (asking before old unencrypted Drive copies go to Drive's trash), `settings-data`, `settings-appearance`, `settings-language`, `settings-receipt-look`,
  `settings-receipt-parts`, `splash-<ms>` (the launch splash held still loading at
  that moment), `splash-open-<ms>` (held at that moment with the app ready from the start). Capture the window with `PrintWindow`, which works
  even when it is covered. Never send synthetic keystrokes or clicks: when the
  app isn't the foreground window they land in the user's other programs.
