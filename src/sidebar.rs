//! The two library dividers share a single drag. A preview or temporary
//! window constraint never replaces the saved sidebar width or details height.
use super::*;
use paths::PaneSizes;
use ui::{ACCENT, Cx, LINE, TOOLBAR_HEIGHT};

pub(super) const DEFAULT_WIDTH: f32 = 256.;
pub(super) const RAIL_WIDTH: f32 = 64.;
const MIN_WIDTH: f32 = 200.;
const MAX_WIDTH: f32 = 400.;
const MIN_DETAILS: f32 = 144.;
const MAX_DETAILS: f32 = 480.;
const DEFAULT_DETAILS: f32 = 240.;
// Reserve horizontal space for the toolbar and playlist table, and
// vertical space for browsing even with the bottom bar fully expanded.
const MIN_CONTENT: f32 = 720.;
const MIN_GALLERY_HEIGHT: f32 = 160.;
const DRAG_THRESHOLD: f32 = 4.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Divider {
    Sidebar,
    Details,
}
use Divider::*;

impl Divider {
    fn limits(self, available: f32) -> (f32, f32) {
        let (min, max, reserve) = match self {
            Sidebar => (MIN_WIDTH, MAX_WIDTH, MIN_CONTENT),
            Details => (MIN_DETAILS, MAX_DETAILS, MIN_GALLERY_HEIGHT),
        };
        (min, (available - reserve).floor().clamp(min, max))
    }

    fn fit(self, size: f32, available: f32) -> f32 {
        let (min, max) = self.limits(available);
        size.round().clamp(min, max)
    }

    // Moving right widens navigation. Moving up expands the bottom bar.
    fn position(self, point: Point<Pixels>) -> f32 {
        match self {
            Sidebar => point.x.into(),
            Details => -f32::from(point.y),
        }
    }

    pub(super) fn cursor(self) -> CursorStyle {
        match self {
            Sidebar => CursorStyle::ResizeLeftRight,
            Details => CursorStyle::ResizeUpDown,
        }
    }

    fn hint(self, collapsed: bool) -> &'static str {
        match self {
            Sidebar => "Resize sidebar. Drag the edge or use Left and Right when focused.",
            Details if collapsed => "Show Game Details. Click, drag up or press Up.",
            Details => {
                "Hide Game Details. Click or press Enter. Drag or use Up and Down to resize."
            }
        }
    }
}

struct Drag {
    divider: Divider,
    start: f32,
    available: f32,
    initial: f32,
    preview: f32,
    moved: bool,
}

impl Drag {
    fn size(&self, delta: f32) -> f32 {
        let size = self.initial + delta;
        if self.divider == Details {
            // Snap open on a short pull. The user needn't drag through the
            // entire minimum height before seeing the details again.
            let threshold = if self.initial == 0. {
                DRAG_THRESHOLD
            } else {
                MIN_DETAILS
            };
            if size < threshold {
                return 0.;
            }
        }
        self.divider.fit(size, self.available)
    }
}

pub(super) struct Layout {
    pub(super) sizes: PaneSizes,
    sidebar_focus: FocusHandle,
    details_focus: FocusHandle,
    drag: Option<Drag>,
}

impl Layout {
    pub(super) fn new(paths: &Paths, window: &mut Window, cx: &mut Cx) -> Self {
        let layout = Self {
            sizes: paths.sizes(),
            sidebar_focus: cx.focus_handle().tab_stop(true),
            details_focus: cx.focus_handle().tab_stop(true),
            drag: None,
        };
        for divider in [Sidebar, Details] {
            cx.on_blur(layout.focus(divider), window, move |app, _, cx| {
                if app.sidebar_layout.dragging() == Some(divider) && app.sidebar_layout.cancel() {
                    cx.notify();
                }
            })
            .detach();
        }
        cx.observe_window_activation(window, |app, w, cx| {
            if !w.is_window_active() && app.sidebar_layout.cancel() {
                cx.notify();
            }
        })
        .detach();
        layout
    }

    fn focus(&self, divider: Divider) -> &FocusHandle {
        match divider {
            Sidebar => &self.sidebar_focus,
            Details => &self.details_focus,
        }
    }

    pub(super) fn focused(&self, w: &Window) -> Option<Divider> {
        [Sidebar, Details]
            .into_iter()
            .find(|&d| self.focus(d).is_focused(w))
    }

    pub(super) fn dragging(&self) -> Option<Divider> {
        self.drag.as_ref().map(|d| d.divider)
    }

    fn preview(&self, divider: Divider) -> Option<f32> {
        self.drag
            .as_ref()
            .filter(|d| d.divider == divider)
            .map(|d| d.preview)
    }

    pub(super) fn cancel(&mut self) -> bool {
        self.drag.take().is_some()
    }
}

impl Launcher {
    pub(super) fn systems_visible(&self) -> bool {
        !self.rail
            && matches!(
                self.view.scope,
                Scope::Source(Source::RetroArch) | Scope::Platform(_)
            )
    }

    /// A compact drawer overlays the library without consuming more space.
    pub(super) fn sidebar_space(&self) -> f32 {
        let layout = &self.sidebar_layout;
        match self.navigation() {
            fluid_ui::Sidebar::Compact { .. } if self.mobile() => 0.,
            fluid_ui::Sidebar::Docked { collapsed: false } => {
                layout.preview(Sidebar).unwrap_or_else(|| {
                    Sidebar.fit(
                        layout.sizes.sidebar_width.unwrap_or(DEFAULT_WIDTH),
                        self.width,
                    )
                })
            }
            _ => RAIL_WIDTH,
        }
    }

    pub(super) fn can_dock_details(&self) -> bool {
        self.width >= 1020.
            && self.import.is_none()
            && self.playlist().is_none()
            && self.selected().is_some()
    }

    pub(super) fn details_height(&self) -> Option<f32> {
        if !self.can_dock_details() {
            return None;
        }
        let layout = &self.sidebar_layout;
        if let Some(height) = layout.preview(Details) {
            return (height > 0.).then_some(height);
        }
        // Focusing a hidden pane opens it temporarily without changing the preference.
        if layout.sizes.details_collapsed && !matches!(self.panel, Panel::Details) {
            return None;
        }
        let preferred = layout.sizes.details_height.unwrap_or(DEFAULT_DETAILS);
        Some(Details.fit(preferred, self.available(Details)))
    }

    pub(super) fn resizable(&self, divider: Divider) -> bool {
        !self.drawer
            && self.friends_open.is_none()
            && match divider {
                Sidebar => !self.rail && !self.panel.visible(),
                Details => {
                    self.can_dock_details() && matches!(self.panel, Panel::None | Panel::Details)
                }
            }
    }

    fn available(&self, divider: Divider) -> f32 {
        match divider {
            Sidebar => self.width,
            Details => self.height - TOOLBAR_HEIGHT - f32::from(fluid_ui::FOOTER_HEIGHT),
        }
    }

    fn pane_size(&self, divider: Divider) -> f32 {
        match divider {
            Sidebar => self.sidebar_space(),
            Details => self.details_height().unwrap_or_default(),
        }
    }

    fn commit_size(&mut self, divider: Divider, size: f32, w: &mut Window) {
        let mut next = self.sidebar_layout.sizes;
        if size == self.pane_size(divider) {
            return;
        }
        match divider {
            Sidebar => next.sidebar_width = Some(size),
            Details => {
                next.details_collapsed = size == 0.;
                if !next.details_collapsed {
                    next.details_height = Some(size);
                }
            }
        }
        self.save_sizes(next, divider, w);
    }

    fn toggle_details(&mut self, w: &mut Window) {
        let mut next = self.sidebar_layout.sizes;
        next.details_collapsed = self.details_height().is_some();
        self.save_sizes(next, Details, w);
    }

    fn save_sizes(&mut self, next: PaneSizes, divider: Divider, w: &mut Window) {
        if let Err(error) = self.paths.save_with_sizes(&self.view, next) {
            self.error = error.to_string();
            self.speak(self.error.clone(), w);
        } else {
            self.sidebar_layout.sizes = next;
            if divider == Details && next.details_collapsed && matches!(self.panel, Panel::Details)
            {
                self.close(w);
                w.focus(self.sidebar_layout.focus(Details));
            }
            let size = self.pane_size(divider);
            self.speak(
                match divider {
                    Sidebar => format!("Sidebar width {size} pixels"),
                    Details if next.details_collapsed => {
                        "Game Details hidden. Press Up to restore.".into()
                    }
                    Details => format!("Game Details height {size} pixels"),
                },
                w,
            );
        }
    }

    pub(super) fn divider_hint(&self, divider: Divider) -> &'static str {
        divider.hint(self.pane_size(divider) == 0.)
    }

    pub(super) fn divider(&self, divider: Divider, cx: &Cx) -> Stateful<Div> {
        let size = self.pane_size(divider);
        let id = match divider {
            Sidebar => "sidebar-divider",
            Details => "details-divider",
        };
        let active = self.sidebar_layout.dragging() == Some(divider);
        div()
            .id(id)
            .track_focus(self.sidebar_layout.focus(divider))
            .group(id)
            .absolute()
            .flex()
            .justify_center()
            .items_center()
            .cursor(divider.cursor())
            .focus(|s| s.bg(Hsla::from(rgb(ACCENT)).opacity(0.22)))
            .when(divider == Sidebar, |d| {
                d.left(px(size - 4.)).w(px(8.)).top_0().bottom_0().child(
                    div()
                        .w(px(2.))
                        .h_full()
                        .border_l_1()
                        .border_color(rgb(LINE))
                        .when(active, |line| {
                            line.bg(rgb(ACCENT)).border_color(rgb(ACCENT))
                        })
                        .group_hover(id, |line| line.bg(rgb(ACCENT)).border_color(rgb(ACCENT))),
                )
            })
            .when(divider == Details, |d| {
                // Center on the Gallery, leaving the action buttons and both
                // scrollbars outside the handle's hit area.
                d.right(px(self.content_width() / 2. - 48.))
                    .bottom(fluid_ui::FOOTER_HEIGHT + px(size - 14.))
                    .w(px(96.))
                    .h(px(18.))
                    .rounded_full()
                    .hover(|s| s.bg(rgb(ui::ACTIVE)))
                    .child(
                        div()
                            .w(px(44.))
                            .h(px(4.))
                            .rounded_full()
                            .bg(rgb(if active { ACCENT } else { ui::MUTED }))
                            .group_hover(id, |s| s.bg(rgb(ACCENT))),
                    )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |app, e: &MouseDownEvent, w, cx| {
                    w.focus(app.sidebar_layout.focus(divider));
                    app.sidebar_layout.drag = Some(Drag {
                        divider,
                        start: divider.position(e.position),
                        available: app.available(divider),
                        initial: size,
                        preview: size,
                        moved: false,
                    });
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(move |app, e: &KeyDownEvent, w, cx| {
                let key = e.keystroke.key.as_str();
                let size = app.pane_size(divider);
                let available = app.available(divider);
                let (min, max) = divider.limits(available);
                let next = match (divider, key) {
                    (Details, "enter" | "space") => None,
                    (Details, "up") if size == 0. => None,
                    (Details, "down") if size <= min => Some(0.),
                    (Sidebar, "right") | (Details, "up") => {
                        Some(divider.fit(size + 16., available))
                    }
                    (Sidebar, "left") | (Details, "down") => {
                        Some(divider.fit(size - 16., available))
                    }
                    (_, "home") => Some(min),
                    (_, "end") => Some(max),
                    _ => return,
                };
                cx.stop_propagation();
                if app.sidebar_layout.dragging().is_some() {
                    return;
                }
                if let Some(size) = next {
                    app.commit_size(divider, size, w);
                } else if !e.is_held {
                    app.toggle_details(w);
                }
                cx.notify();
            }))
    }

    pub(super) fn move_sidebar(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Cx) {
        let Some(drag) = &mut self.sidebar_layout.drag else {
            return;
        };
        cx.stop_propagation();
        if e.pressed_button == Some(MouseButton::Left) {
            let delta = drag.divider.position(e.position) - drag.start;
            drag.moved |= delta.abs() >= DRAG_THRESHOLD;
            if drag.divider == Details && !drag.moved {
                return;
            }
            let next = drag.size(delta);
            if next == drag.preview {
                return;
            }
            drag.preview = next;
        } else {
            self.sidebar_layout.cancel();
        }
        cx.notify();
    }

    pub(super) fn release_sidebar(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Cx) {
        if let Some(drag) = self.sidebar_layout.drag.take() {
            let delta = drag.divider.position(e.position) - drag.start;
            if drag.divider == Details && !drag.moved && delta.abs() < DRAG_THRESHOLD {
                self.toggle_details(w);
            } else {
                self.commit_size(drag.divider, drag.size(delta), w);
            }
            cx.stop_propagation();
            cx.notify();
        }
    }
}

#[::core::prelude::v1::test]
fn sidebar_respects_the_desktop_and_workspace_limits() {
    assert_eq!(Sidebar.fit(156., 1280.), 200.);
    assert_eq!(Sidebar.fit(400., 1080.5), 360.);
    assert_eq!(Sidebar.fit(256.5, 1280.), 257.);
    assert_eq!(Sidebar.fit(480., 1280.), 400.);
    assert_eq!(Details.fit(240., 322.), 162.);
    assert_eq!(Details.fit(800., 922.), 480.);
    assert_eq!(Details.fit(100., 602.), 144.);
}
