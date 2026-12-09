//! How a person arranged their Overview: which cards show, in what order and
//! how wide (Small, Medium or Large: a quarter, half or the whole of a row of
//! four columns, Project 02 pick 4A), and the figures' order. It is kept per
//! business: in that business's books on this PC, and for a cloud business
//! with the account too (`app::overview_cards`, the web's `overviewPrefs`).
//! `services::overview_web` is the format both apps share.
//!
//! The line this PC kept before Project 02 (`overview_layout2`, e.g.
//! `blocks=figures,growth,…;hidden=;half=growth,money;figures=…;hidden_figures=`)
//! is still written beside it for an older build, and read to carry an
//! arranged layout over once (pick 7A). Unknown names are skipped and
//! anything missing comes back at the end, so an older or newer app reads it
//! without losing a block.

use std::collections::HashMap;

use crate::i18n::t;

/// A block on the Overview below the title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Block {
    Figures,
    Growth,
    Money,
    /// "Late and due soon": no longer shown (WD-2), no web card.
    Attention,
    Recent,
    /// Today's WhatsApp reminders (2026-11-09).
    Reminders,
    /// The clean look (2026-11-09): up to three things to deal with today.
    /// The web's `attention` card.
    Today,
    /// The clean look: the loans in each state. No longer shown, no web card.
    Status,
    /// The redesign (WD-2): the web's Loans and
    /// capital and Clients cards, a quarter of a row each.
    Capital,
    Clients,
    /// A collector's own collected payments (the web's `mine`, 2026-11-29).
    Mine,
    /// The web's six newer cards (item 10, P2-6b), hidden until added:
    /// Due today, Overdue loans and Next 7 days for everyone, Collected this
    /// month, Cash on hand and Top balances the office's.
    DueToday,
    Overdue,
    NextDays,
    Collected,
    Cash,
    TopBalances,
    /// Sticky Notes (P2-7, pick 8A): the person's own note, typed in the
    /// card; hidden until added, like the six.
    Notes,
}

impl Block {
    /// Every block, in the order the older line completes a layout with.
    pub const ALL: [Block; 18] = [
        Block::Figures,
        Block::Growth,
        Block::Today,
        Block::Status,
        Block::Recent,
        Block::Attention,
        Block::Money,
        Block::Reminders,
        Block::Capital,
        Block::Clients,
        Block::Mine,
        Block::DueToday,
        Block::Overdue,
        Block::NextDays,
        Block::Collected,
        Block::Cash,
        Block::TopBalances,
        Block::Notes,
    ];

    /// The newer cards: on nobody's Overview until they add them (the web's
    /// `NEW_BLOCKS`, and Sticky Notes).
    pub const NEW: [Block; 7] =
        [Block::DueToday, Block::Overdue, Block::NextDays, Block::Collected, Block::Cash, Block::TopBalances, Block::Notes];

    /// Its name in the older line (`overview_layout2`); the shared format
    /// has its own names (`overview_web::web_name`).
    pub fn key(self) -> &'static str {
        match self {
            Block::Figures => "figures",
            Block::Growth => "growth",
            Block::Money => "money",
            Block::Attention => "attention",
            Block::Recent => "recent",
            Block::Reminders => "reminders",
            Block::Today => "today",
            Block::Status => "status",
            Block::Capital => "capital",
            Block::Clients => "clients",
            Block::Mine => "mine",
            Block::DueToday => "due",
            Block::Overdue => "late",
            Block::NextDays => "week",
            Block::Collected => "coll",
            Block::Cash => "cash",
            Block::TopBalances => "top",
            Block::Notes => "notes",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Block::Figures => t("Key figures", "Cifras clave"),
            Block::Growth => t("Portfolio growth", "Crecimiento de la cartera"),
            Block::Money => t("Where your money is", "Dónde está tu dinero"),
            Block::Attention => t("Late and due soon", "Atrasados y por vencer"),
            Block::Recent => t("Recent payments", "Pagos recientes"),
            Block::Reminders => t("WhatsApp reminders", "Recordatorios por WhatsApp"),
            Block::Today => t("Needs attention today", "Requiere atención hoy"),
            Block::Status => t("Loans by status", "Préstamos por estado"),
            Block::Capital => t("Loans and capital", "Préstamos y capital"),
            Block::Clients => t("Clients", "Clientes"),
            Block::Mine => t("My recent payments", "Mis cobros recientes"),
            Block::DueToday => t("Due today", "Vence hoy"),
            Block::Overdue => t("Overdue loans", "Préstamos atrasados"),
            Block::NextDays => t("Next 7 days", "Próximos 7 días"),
            Block::Collected => t("Collected this month", "Cobrado este mes"),
            Block::Cash => t("Cash on hand", "Efectivo disponible"),
            Block::TopBalances => t("Top balances", "Saldos más altos"),
            Block::Notes => t("Sticky Notes", "Notas adhesivas"),
        }
    }

    /// The sizes it takes, smallest first (the plan's card table): the
    /// single-figure cards Small or Medium, charts and lists Medium or Large.
    /// The figures always span the row.
    pub fn sizes(self) -> &'static [Size] {
        match self {
            Block::Capital | Block::Clients | Block::Overdue | Block::Collected | Block::Cash => &[Size::S, Size::M],
            // Its total alone when Small, the payments from Medium; a note
            // takes any width.
            Block::DueToday | Block::Notes => &[Size::S, Size::M, Size::L],
            Block::Figures => &[Size::L],
            _ => &[Size::M, Size::L],
        }
    }

    /// Whether it can take more than one size.
    pub fn sizable(self) -> bool {
        self.sizes().len() > 1
    }

    /// The size it ships at: the reminders a whole row, the rest their
    /// smallest.
    pub fn usual_size(self) -> Size {
        match self {
            Block::Reminders | Block::Figures => Size::L,
            Block::DueToday | Block::Notes => Size::M,
            b => b.sizes()[0],
        }
    }

    /// The largest size it takes.
    fn largest(self) -> Size {
        *self.sizes().last().unwrap_or(&Size::L)
    }
}

/// How wide a card is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Size {
    S,
    M,
    L,
}

impl Size {
    /// Its share of a row of four columns.
    pub fn units(self) -> usize {
        match self {
            Size::S => 1,
            Size::M => 2,
            Size::L => 4,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Size::S => "s",
            Size::M => "m",
            Size::L => "l",
        }
    }

    pub fn from_key(key: &str) -> Option<Size> {
        [Size::S, Size::M, Size::L].into_iter().find(|s| s.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Size::S => t("Small", "Pequeño"),
            Size::M => t("Medium", "Mediano"),
            Size::L => t("Large", "Grande"),
        }
    }
}

/// A figure card at the top of the Overview. Admins see the business's
/// totals; collectors see their work (active, due soon, overdue).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Figure {
    PortfolioValue,
    LentOut,
    InterestEarned,
    AvailableCapital,
    AvailableInterest,
    ActiveLoans,
    DueSoon,
    Overdue,
}

impl Figure {
    pub const ALL: [Figure; 8] = [
        Figure::PortfolioValue,
        Figure::LentOut,
        Figure::InterestEarned,
        Figure::AvailableCapital,
        Figure::AvailableInterest,
        Figure::ActiveLoans,
        Figure::DueSoon,
        Figure::Overdue,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Figure::PortfolioValue => "portfolio_value",
            Figure::LentOut => "lent_out",
            Figure::InterestEarned => "interest_earned",
            Figure::AvailableCapital => "available_capital",
            Figure::AvailableInterest => "available_interest",
            Figure::ActiveLoans => "active_loans",
            Figure::DueSoon => "due_soon",
            Figure::Overdue => "overdue",
        }
    }
}

/// The new default's order (P2 pick 6A): Needs attention today beside
/// Payments (a collector's own payments take that place: they can't see
/// Payments on the web), then the chart beside where the money is, then
/// Loans and capital, Clients and the rest. The last two are never shown.
pub const DEFAULT_ORDER: [Block; 18] = [
    Block::Figures,
    Block::Today,
    Block::Mine,
    Block::Recent,
    Block::Growth,
    Block::Money,
    Block::Capital,
    Block::Clients,
    Block::Reminders,
    Block::DueToday,
    Block::Overdue,
    Block::NextDays,
    Block::Collected,
    Block::Cash,
    Block::TopBalances,
    Block::Notes,
    Block::Attention,
    Block::Status,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverviewLayout {
    /// Every block, in the order shown (hidden ones keep their place).
    pub blocks: Vec<Block>,
    pub hidden: Vec<Block>,
    /// Every block's size.
    pub size: HashMap<Block, Size>,
    /// Every figure, in the order shown.
    pub figures: Vec<Figure>,
    pub hidden_figures: Vec<Figure>,
    /// Cards this version doesn't know (a newer app's), kept as they came.
    pub other: super::overview_web::Unknown,
}

impl Default for OverviewLayout {
    fn default() -> Self {
        Self {
            blocks: DEFAULT_ORDER.to_vec(),
            hidden: Block::NEW.to_vec(),
            size: Block::ALL.into_iter().map(|b| (b, b.usual_size())).collect(),
            figures: Figure::ALL.to_vec(),
            hidden_figures: Vec::new(),
            other: Default::default(),
        }
    }
}

fn names<T: Copy + PartialEq>(all: &[T], key: fn(T) -> &'static str, text: &str) -> Vec<T> {
    let mut out = Vec::new();
    for name in text.split(',').map(str::trim) {
        if let Some(x) = all.iter().copied().find(|x| key(*x) == name)
            && !out.contains(&x)
        {
            out.push(x);
        }
    }
    out
}

fn join<T: Copy>(xs: &[T], key: fn(T) -> &'static str) -> String {
    xs.iter().map(|x| key(*x)).collect::<Vec<_>>().join(",")
}

/// The hidden cards, with the newer ones a saved layout has never named
/// (one saved before they came): they stay in the library until added.
pub(super) fn unseen_hidden(mut hidden: Vec<Block>, named: &[Block]) -> Vec<Block> {
    for b in Block::NEW {
        if !named.contains(&b) && !hidden.contains(&b) {
            hidden.push(b);
        }
    }
    hidden
}

/// `order` with anything missing from `all` added at the end.
pub(super) fn complete<T: Copy + PartialEq>(mut order: Vec<T>, all: &[T]) -> Vec<T> {
    for x in all {
        if !order.contains(x) {
            order.push(*x);
        }
    }
    order
}

impl OverviewLayout {
    /// Reads the older line. Half becomes the block's smallest size (the
    /// single-figure cards drew a quarter, the rest half), full its largest.
    pub fn from_key(text: &str) -> Self {
        let part = |name: &str| text.split(';').find_map(|p| p.trim().strip_prefix(name)?.strip_prefix('='));
        let blocks = |name: &str| part(name).map(|v| names(&Block::ALL, Block::key, v));
        let figures = |name: &str| part(name).map(|v| names(&Figure::ALL, Figure::key, v));
        // The half blocks the older build shipped with.
        let half = blocks("half")
            .unwrap_or_else(|| vec![Block::Growth, Block::Today, Block::Status, Block::Recent, Block::Attention, Block::Money]);
        let named = blocks("blocks").unwrap_or_default();
        Self {
            hidden: unseen_hidden(blocks("hidden").unwrap_or_default(), &named),
            blocks: complete(named, &Block::ALL),
            size: Block::ALL
                .into_iter()
                .map(|b| {
                    let size = if Block::NEW.contains(&b) {
                        // Never in the older line (`key`).
                        b.usual_size()
                    } else if half.contains(&b) {
                        b.sizes()[0]
                    } else {
                        b.largest()
                    };
                    (b, size)
                })
                .collect(),
            figures: complete(figures("figures").unwrap_or_default(), &Figure::ALL),
            hidden_figures: figures("hidden_figures").unwrap_or_default(),
            other: Default::default(),
        }
    }

    /// The older line, for an older build on this PC: a block below its
    /// largest size reads there as half. The newer cards stay out of it: an
    /// older build has none, and half can't say Due today's middle size.
    pub fn key(&self) -> String {
        let old = |xs: &[Block]| xs.iter().copied().filter(|b| !Block::NEW.contains(b)).collect::<Vec<_>>();
        let blocks = old(&self.blocks);
        let half: Vec<Block> = blocks.iter().copied().filter(|b| b.sizable() && self.size_of(*b) != b.largest()).collect();
        format!(
            "blocks={};hidden={};half={};figures={};hidden_figures={}",
            join(&blocks, Block::key),
            join(&old(&self.hidden), Block::key),
            join(&half, Block::key),
            join(&self.figures, Figure::key),
            join(&self.hidden_figures, Figure::key),
        )
    }

    /// What a PC that kept only the older line starts with (pick 7A): that
    /// layout if its cards were arranged, else the new default; its figures
    /// either way.
    pub fn carried(legacy: Option<&str>) -> Self {
        let Some(old) = legacy.map(Self::from_key) else { return Self::default() };
        if !old.same_cards(&Self::from_key("")) {
            return old;
        }
        Self { figures: old.figures, hidden_figures: old.hidden_figures, ..Self::default() }
    }

    /// The same cards, order, hidden ones and sizes (the figures aside).
    pub fn same_cards(&self, other: &Self) -> bool {
        super::overview_web::to_text(self) == super::overview_web::to_text(other)
    }

    pub fn shows(&self, b: Block) -> bool {
        !self.hidden.contains(&b)
    }

    pub fn shows_figure(&self, f: Figure) -> bool {
        !self.hidden_figures.contains(&f)
    }

    pub fn size_of(&self, b: Block) -> Size {
        self.size.get(&b).copied().unwrap_or(b.usual_size())
    }

    /// The shown blocks among `allowed`, in rows of four columns (the web's
    /// `layoutRows`): blocks share a row while they fit, a half and two
    /// quarters, or two halves.
    pub fn rows(&self, allowed: &[Block]) -> Vec<Vec<Block>> {
        let mut rows: Vec<Vec<Block>> = Vec::new();
        let mut used = 0;
        for b in self.blocks.iter().copied().filter(|b| allowed.contains(b) && self.shows(*b)) {
            let units = self.size_of(b).units();
            match rows.last_mut() {
                Some(row) if used + units <= 4 => {
                    row.push(b);
                    used += units;
                }
                _ => {
                    rows.push(vec![b]);
                    used = units;
                }
            }
        }
        rows
    }

    /// Moves a block one place among the `allowed` ones (`by` is -1 or 1),
    /// skipping hidden blocks so every press visibly moves it.
    pub fn nudge(&mut self, b: Block, by: i32, allowed: &[Block]) {
        let shown: Vec<Block> = self.blocks.iter().copied().filter(|x| allowed.contains(x) && self.shows(*x)).collect();
        if let Some(other) = neighbor(&shown, b, by) {
            swap(&mut self.blocks, b, other);
        }
    }

    pub fn nudge_figure(&mut self, f: Figure, by: i32, allowed: &[Figure]) {
        let shown: Vec<Figure> = self.figures.iter().copied().filter(|x| allowed.contains(x)).collect();
        if let Some(other) = neighbor(&shown, f, by) {
            swap(&mut self.figures, f, other);
        }
    }

    /// Puts `moved` where `onto` is (a drag dropped on another block).
    pub fn drop_onto(&mut self, moved: Block, onto: Block) {
        place(&mut self.blocks, moved, onto);
    }

    pub fn drop_figure_onto(&mut self, moved: Figure, onto: Figure) {
        place(&mut self.figures, moved, onto);
    }

    pub fn set_shown(&mut self, b: Block, shown: bool) {
        self.hidden.retain(|x| *x != b);
        if !shown {
            self.hidden.push(b);
        }
    }

    /// Puts a card from the library back on the Overview, at the end (the
    /// web's `addCard`).
    pub fn add_card(&mut self, b: Block) {
        self.blocks.retain(|x| *x != b);
        self.blocks.push(b);
        self.set_shown(b, true);
    }

    pub fn set_figure_shown(&mut self, f: Figure, shown: bool) {
        self.hidden_figures.retain(|x| *x != f);
        if !shown {
            self.hidden_figures.push(f);
        }
    }

    /// Sets a block's size; one it doesn't take is ignored.
    pub fn set_size(&mut self, b: Block, size: Size) {
        if b.sizes().contains(&size) {
            self.size.insert(b, size);
        }
    }
}

fn neighbor<T: Copy + PartialEq>(shown: &[T], x: T, by: i32) -> Option<T> {
    let i = shown.iter().position(|s| *s == x)? as i32 + by;
    shown.get(usize::try_from(i).ok()?).copied()
}

fn swap<T: Copy + PartialEq>(all: &mut [T], a: T, b: T) {
    if let (Some(i), Some(j)) = (all.iter().position(|x| *x == a), all.iter().position(|x| *x == b)) {
        all.swap(i, j);
    }
}

/// Takes `moved` out and puts it in `onto`'s place: before it when moving
/// up, after it when moving down, so it lands where it was dropped.
fn place<T: Copy + PartialEq>(all: &mut Vec<T>, moved: T, onto: T) {
    let (Some(from), Some(to)) = (all.iter().position(|x| *x == moved), all.iter().position(|x| *x == onto)) else { return };
    if from == to {
        return;
    }
    all.remove(from);
    all.insert(to, moved);
}

#[cfg(test)]
mod tests {
    use super::*;
    use Block::*;

    /// A card a person may no longer see (their role changed) leaves the
    /// page but keeps its place, size and hidden state; given back, it
    /// returns where it was (P2-6).
    #[test]
    fn a_revoked_card_keeps_its_place() {
        let mut l = OverviewLayout::default();
        l.set_size(Block::Money, Size::L);
        let all: Vec<Block> = Block::ALL.into_iter().filter(|b| *b != Block::Figures).collect();
        let before = l.rows(&all);
        let without: Vec<Block> = all.iter().copied().filter(|b| *b != Block::Money).collect();
        assert!(l.rows(&without).iter().flatten().all(|b| *b != Block::Money));
        assert_eq!(l.size_of(Block::Money), Size::L, "the layout itself is untouched");
        assert_eq!(l.rows(&all), before);
    }

    /// What an admin's Overview may show (`overview_blocks`), the figures aside.
    const ADMIN: [Block; 8] = [Growth, Today, Recent, Money, Reminders, Capital, Clients, Figures];
    /// A collector's.
    const COLLECTOR: [Block; 5] = [Today, Recent, Reminders, Clients, Mine];

    #[test]
    fn the_new_default_puts_attention_and_payments_first() {
        let l = OverviewLayout::default();
        assert_eq!(l.rows(&ADMIN), vec![vec![Figures], vec![Today, Recent], vec![Growth, Money], vec![Capital, Clients], vec![Reminders]]);
        // A collector's own payments take Payments' place.
        assert_eq!(l.rows(&COLLECTOR), vec![vec![Today, Mine], vec![Recent, Clients], vec![Reminders]]);
        assert_eq!((l.size_of(Capital), l.size_of(Reminders), l.size_of(Today)), (Size::S, Size::L, Size::M));
    }

    /// A card added from the library shows again, at the end.
    #[test]
    fn an_added_card_goes_last() {
        let mut l = OverviewLayout::default();
        l.add_card(Cash);
        assert!(l.shows(Cash));
        assert_eq!(l.blocks.last(), Some(&Cash));
        l.set_shown(Growth, false);
        l.add_card(Growth);
        assert!(l.shows(Growth));
        assert_eq!(l.blocks[l.blocks.len() - 2..], [Cash, Growth]);
        assert_eq!(l.blocks.len(), Block::ALL.len());
    }

    /// The six newer cards and Sticky Notes are on nobody's Overview until
    /// added, take the plan's sizes, and a layout that shows one keeps
    /// showing it.
    #[test]
    fn the_newer_cards_start_in_the_library() {
        let mut l = OverviewLayout::default();
        assert!(Block::NEW.iter().all(|b| !l.shows(*b)));
        assert_eq!(
            Block::NEW.map(|b| (b.sizes().to_vec(), b.usual_size())),
            [
                (vec![Size::S, Size::M, Size::L], Size::M),
                (vec![Size::S, Size::M], Size::S),
                (vec![Size::M, Size::L], Size::M),
                (vec![Size::S, Size::M], Size::S),
                (vec![Size::S, Size::M], Size::S),
                (vec![Size::M, Size::L], Size::M),
                (vec![Size::S, Size::M, Size::L], Size::M),
            ]
        );
        // The older line leaves them out: they come back hidden, at their usual size.
        l.set_shown(DueToday, true);
        l.set_size(TopBalances, Size::L);
        let back = OverviewLayout::from_key(&l.key());
        let line = l.key();
        let named: Vec<&str> = line
            .split(';')
            .filter(|p| !p.starts_with("figures") && !p.starts_with("hidden_figures"))
            .flat_map(|p| p.split(['=', ',']))
            .collect();
        assert!(Block::NEW.iter().all(|b| !named.contains(&b.key())), "{line}");
        assert!(Block::NEW.iter().all(|b| !back.shows(*b) && back.size_of(*b) == b.usual_size()));
    }

    #[test]
    fn an_older_line_reads_with_sizes() {
        // Half is the smallest size, full the largest the card takes.
        let l = OverviewLayout::from_key("blocks=recent,figures;hidden=money;half=growth,capital;figures=;hidden_figures=");
        assert_eq!(l.blocks[..2], [Recent, Figures]);
        assert_eq!(l.blocks.last(), Some(&Notes));
        // The newer cards it never named stay in the library.
        assert_eq!(l.hidden, [vec![Money], Block::NEW.to_vec()].concat());
        assert_eq!([l.size_of(Growth), l.size_of(Capital), l.size_of(Clients), l.size_of(Today)], [Size::M, Size::S, Size::M, Size::L]);
        // The line written for an older build reads back the same.
        assert_eq!(OverviewLayout::from_key(&l.key()), l);
    }

    #[test]
    fn only_an_arranged_layout_is_carried_over() {
        assert_eq!(OverviewLayout::carried(None), OverviewLayout::default());
        // The shipped one, saved before Capital, Clients and Mine existed, with only its figures changed.
        let shipped = "blocks=figures,growth,today,status,recent,attention,money,reminders;hidden=;half=growth,today,status,recent,attention,money;figures=overdue;hidden_figures=lent_out";
        let l = OverviewLayout::carried(Some(shipped));
        assert!(l.same_cards(&OverviewLayout::default()));
        assert_eq!((l.figures[0], l.hidden_figures.clone()), (Figure::Overdue, vec![Figure::LentOut]));
        // Moving Late and due soon or Loans by status (never shown) isn't arranging.
        let moved = "blocks=status,attention;half=growth,today,status,recent,attention,money";
        assert!(OverviewLayout::carried(Some(moved)).same_cards(&OverviewLayout::default()));
        // A real change is kept.
        let arranged = "blocks=figures,recent,growth;hidden=money";
        assert_eq!(OverviewLayout::carried(Some(arranged)), OverviewLayout::from_key(arranged));
    }

    #[test]
    fn rows_pack_quarters_and_halves() {
        let mut l = OverviewLayout::default();
        l.set_size(Recent, Size::L);
        assert_eq!(l.rows(&ADMIN)[1..3], [vec![Today], vec![Recent]]);
        // Sizes a card doesn't take are ignored.
        l.set_size(Capital, Size::L);
        l.set_size(Figures, Size::S);
        assert_eq!((l.size_of(Capital), l.size_of(Figures)), (Size::S, Size::L));
        l.set_size(Growth, Size::L);
        l.set_size(Clients, Size::M);
        assert_eq!(l.rows(&ADMIN)[3..], [vec![Growth], vec![Money, Capital], vec![Clients], vec![Reminders]]);
    }

    #[test]
    fn moving_skips_hidden_blocks_and_drops_land_in_place() {
        let mut l = OverviewLayout::default();
        l.set_shown(Recent, false);
        l.nudge(Growth, -1, &ADMIN);
        assert_eq!(l.blocks[..5], [Figures, Growth, Mine, Recent, Today]);
        let mut l = OverviewLayout::default();
        l.drop_onto(Figures, Money);
        assert_eq!(l.blocks[..6], [Today, Mine, Recent, Growth, Money, Figures]);
        l.drop_onto(Recent, Today);
        assert_eq!(l.blocks[..3], [Recent, Today, Mine]);
        l.nudge_figure(Figure::LentOut, -1, &Figure::ALL);
        assert_eq!(l.figures[..2], [Figure::LentOut, Figure::PortfolioValue]);
    }
}
