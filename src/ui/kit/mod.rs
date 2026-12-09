//! The component kit: the interactive and structural pieces every screen is
//! built from. Each component reads its colors from the palette and its
//! sizes, type, depth and motion from `ui::theme`, so a screen never styles
//! a button, card or menu by hand.
//!
//! Smaller presentational helpers (pills, avatars, selectable text) live in
//! `ui::components`. See DESIGN.md for when to use what.

mod badge;
mod banner;
mod button;
mod card;
mod chip;
mod count_up;
mod dropdown;
mod empty;
mod fab;
mod glass_drawer;
mod glass_figure;
mod glide;
pub mod interact;
mod list_row;
mod logo;
mod menu;
pub mod motion;
mod name_tip;
mod opens;
mod overlay;
mod pick_row;
mod segmented;
mod skeleton;
mod sort_header;
mod splash;
mod stat;
mod stat_cards;
mod status_avatar;
mod toast;
mod tour;
mod wipe;

pub use badge::{Badge, BadgeTone};
pub use banner::{Banner, BannerTone};
pub use button::{Button, ButtonKind, ButtonSize, Saved};
pub use card::{Card, face};
pub use chip::Chip;
pub use count_up::CountUp;
pub use dropdown::{Dropdown, DropdownItem};
pub use empty::Empty;
pub use fab::{Fab, FabItem};
pub use glass_drawer::{DrawerSide, GlassDrawer};
pub use glass_figure::{FigureTone, GlassFigure};
pub use glide::Glide;
pub use list_row::ListRow;
pub use logo::{Logo, MarkLook, paint_mark};
pub use menu::{MenuItem, MenuLead, menu_heading};
pub use name_tip::NameTip;
pub use opens::Opens;
pub use overlay::{Overlay, OverlayAlign};
pub use pick_row::{PickRow, PickTone};
pub use segmented::Segmented;
pub use skeleton::{Skeleton, SkeletonClock, Wait};
pub use sort_header::{Sort, SortHeader};
pub use splash::{Splash, SplashPlan};
pub use stat::Stat;
pub use stat_cards::StatCards;
pub use status_avatar::StatusAvatar;
pub use toast::{Callback, Toast, ToastAction};
pub use tour::{Tour, TourFinish, TourPart, TourStep, TourTargets, TourWelcome, spotlight_only, tour_mark};
pub use wipe::Wipe;

use std::rc::Rc;

use gpui_kit::*;

/// What every clickable component calls. The same shape as a GPUI click
/// listener, so `cx.listener(...)` plugs straight in.
pub type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
