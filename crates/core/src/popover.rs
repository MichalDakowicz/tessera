use crate::popover_compact::COMPACT;
use crate::popover_soft::SOFT;
use crate::popover_square::SQUARE;
pub use crate::popover_windows::WINDOWS;
use crate::PopoverStyle;

pub type Token = u32;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopoverTokens {
    pub surface: Token, // Start body
    pub band: Token,    // Start search band and footer
    pub flyout: Token,  // group, overflow, tray, menus
    pub divider: Token,
    pub border: Token, // DWM border
    pub card: Token,
    pub card_edge: Token,
    pub text: Token,
    pub text_secondary: Token,
    pub text_tertiary: Token,
    pub text_disabled: Token,
    pub hover: Token,
    pub pressed: Token,
    pub field: Token,
    pub field_edge: Token,
    pub scroll_thumb: Token,
}

/// Sizes in DIPs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopoverMetrics {
    pub radius: u16,
    pub item_radius: u16,
    /// Inset of tile labels and of the section action ("Show all") inside their boxes.
    pub item_pad: u16,
    pub gap: u16,
    pub flyout_pad: u16,
    /// Group and overflow popup width: at least `flyout_min_w`, grown to fit the widest row
    /// up to `flyout_max_w`, past which row text ends in an ellipsis.
    pub flyout_min_w: u16,
    pub flyout_max_w: u16,
    pub start_w: u16,
    pub start_h: u16,
    pub band_h: u16,
    pub footer_h: u16,
    pub content_x: u16,
    pub field_h: u16,
    /// Corner radius of the search box.
    pub field_radius: u16,
    pub field_x: u16,
    pub field_glyph: u16,
    pub field_text_x: u16,
    pub header_text: u16,
    pub header_x: u16,
    pub header_top: u16,
    pub header_gap: u16,
    pub section_gap: u16,
    pub tile_w: u16,
    pub tile_h: u16,
    pub tile_icon: u16,
    pub tile_icon_top: u16,
    pub tile_label_gap: u16,
    pub row_h: u16,
    pub row_icon: u16,
    pub col_pitch: u16,
    pub list_row: u16,
    pub list_icon: u16,
    pub list_text_x: u16,
    pub cell: u16,
    pub cell_icon: u16,
    pub foot_pad: u16,
    pub foot_btn: u16,
    pub foot_gap: u16,
    pub avatar: u16,
    /// Inset and gap around the footer account's picture and name.
    pub user_pad: u16,
    pub glyph: u16,
    /// The chevron of a section action ("Show all ›").
    pub chevron: u16,
    pub body_text: u16,
    pub caption_text: u16,
    pub focus_outer: u16,
    pub focus_inner: u16,
    pub sel_pill_w: u16,
    pub sel_pill_h: u16,
    pub thumb_w: u16,
    pub thumb_inset: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Centre {
    WorkArea,
    Anchor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopoverFlags {
    pub dwm_round: bool,
    pub dwm_shadow: bool,
    pub bands: bool,          // tint the Start search band and footer
    pub start_centre: Centre, // Start with a centred bar
    pub flyout_centre: Centre,
    pub anim: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PopoverDef {
    pub metrics: PopoverMetrics,
    pub dark: PopoverTokens,
    pub light: PopoverTokens,
    pub flags: PopoverFlags,
}

pub fn def(style: &PopoverStyle) -> &'static PopoverDef {
    match style {
        PopoverStyle::Compact => &COMPACT,
        PopoverStyle::Square => &SQUARE,
        PopoverStyle::Soft => &SOFT,
        PopoverStyle::Windows | PopoverStyle::Other(_) => &WINDOWS,
    }
}
