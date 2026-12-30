//! Application-neutral GPUI components. Callers supply theme colors, spacing,
//! commands, focus and persistence. No app globals or asset roots are required.
use gpui::{Axis, Div, Pixels, Rems, SharedString, Svg, div, prelude::*, px, rgb, svg};

// Keep hit targets in logical pixels and scale the surrounding space with type.
pub const CONTROL: Pixels = px(30.);
pub const CONTROL_RADIUS: Rems = Rems(0.375);
pub const GLYPH: Pixels = px(16.);
pub const SIDEBAR_TOGGLE: Pixels = px(32.);

/// Total height of the sidebar footer and neighboring action bar, including
/// the divider. Keep their contents centered as text-relative insets change.
pub const FOOTER_HEIGHT: Pixels = px(64.);
const FOOTER_DIVIDER: Pixels = px(1.);

/// Align Routing's floating toggle with the button in the expanded sidebar.
pub fn sidebar_toggle_bottom() -> Pixels {
    (FOOTER_HEIGHT - FOOTER_DIVIDER - SIDEBAR_TOGGLE) / 2.
}

pub fn sidebar_footer(border: u32) -> Div {
    row()
        .flex_none()
        .h(FOOTER_HEIGHT)
        .px_3()
        .gap_0()
        .border_t(FOOTER_DIVIDER)
        .border_color(rgb(border))
}

pub fn row() -> Div {
    div().flex().flex_row().items_center().min_w_0()
}

pub fn column() -> Div {
    div().flex().flex_col().min_w_0()
}

pub fn separator(axis: Axis, color: u32) -> Div {
    let line = div().flex_none().bg(rgb(color));
    match axis {
        Axis::Horizontal => line.h(px(1.)),
        Axis::Vertical => line.w(px(1.)),
    }
}

pub fn glyph(path: impl Into<SharedString>, size: f32, color: u32) -> Svg {
    svg()
        .path(path)
        .text_color(rgb(color))
        .size(px(size))
        .flex_none()
}

pub struct SwitchColors {
    pub accent: u32,
    pub accent_hover: u32,
    pub on_accent: u32,
    pub muted: u32,
    pub control: u32,
    pub text: u32,
}

/// Place the track in a clickable row with group "switch" for hover feedback.
pub fn switch_track(enabled: bool, colors: SwitchColors) -> Div {
    row()
        .flex_none()
        .w(px(31.))
        .h(px(18.))
        .px(px(2.))
        .rounded_full()
        .border_1()
        .border_color(rgb(if enabled { colors.accent } else { colors.muted }))
        .bg(rgb(if enabled {
            colors.accent
        } else {
            colors.control
        }))
        .group_hover("switch", move |style| {
            if enabled {
                style
                    .bg(rgb(colors.accent_hover))
                    .border_color(rgb(colors.accent_hover))
            } else {
                style.border_color(rgb(colors.text))
            }
        })
        .when(enabled, |track| track.justify_end())
        .child(div().size(px(12.)).rounded_full().bg(rgb(if enabled {
            colors.on_accent
        } else {
            colors.muted
        })))
}

/// Compact windows switch between navigation and content without touching the
/// desktop preference. Only the docked variant should trigger a disk write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sidebar {
    Compact { open: bool },
    Docked { collapsed: bool },
}

impl Sidebar {
    pub fn for_window(compact: bool, open: bool, collapsed: bool) -> Self {
        if compact {
            Self::Compact { open }
        } else {
            Self::Docked { collapsed }
        }
    }
    pub fn expanded(self) -> bool {
        match self {
            Self::Compact { open } => open,
            Self::Docked { collapsed } => !collapsed,
        }
    }
    pub fn toggled(self) -> Self {
        match self {
            Self::Compact { open } => Self::Compact { open: !open },
            Self::Docked { collapsed } => Self::Docked {
                collapsed: !collapsed,
            },
        }
    }
}

#[test]
fn footer_toggle_stays_centered_when_floating() {
    let mut footer = sidebar_footer(0);
    let style = footer.style();
    assert_eq!(style.size.height, Some(px(64.).into()));
    assert_eq!(style.align_items, Some(gpui::AlignItems::Center));
    let divider = style.border_widths.top.unwrap().to_pixels(px(16.));
    assert_eq!(divider, px(1.));
    assert_eq!(
        sidebar_toggle_bottom() * 2. + SIDEBAR_TOGGLE + divider,
        FOOTER_HEIGHT
    );
}

#[test]
fn narrow_navigation_is_independent_of_saved_layout() {
    for saved in [true, false] {
        let compact = Sidebar::for_window(true, false, saved);
        assert!(!compact.expanded());
        assert!(compact.toggled().expanded());
        assert_eq!(compact.toggled().toggled(), compact);
        let docked = Sidebar::for_window(false, true, saved);
        assert_eq!(docked.expanded(), !saved);
        assert_eq!(docked.toggled().expanded(), saved);
    }
}

mod scrollbar;
pub use scrollbar::vertical_scrollbar;
