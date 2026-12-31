//! The two library dividers share a single drag. A preview or temporary
//! window constraint never replaces either saved width.
use super::*;
use paths::PaneWidths;
use ui::{ACCENT, Cx, LINE, TOOLBAR_HEIGHT};

pub(super) const DEFAULT_WIDTH: f32 = 256.;
pub(super) const RAIL_WIDTH: f32 = 64.;
const MIN_WIDTH: f32 = 200.;
const MAX_WIDTH: f32 = 400.;
const MIN_DETAILS: f32 = 320.;
const MAX_DETAILS: f32 = 720.;
// Two full gallery columns beside Game Details, or the full playlist table.
const MIN_CONTENT: f32 = 720.;
const MIN_GALLERY: f32 = 360.;
pub(super) const HANDLE: f32 = 12.;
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
            Details => (MIN_DETAILS, MAX_DETAILS, MIN_GALLERY),
        };
        (min, (available - reserve).floor().clamp(min, max))
    }

    fn fit(self, width: f32, available: f32) -> f32 {
        let (min, max) = self.limits(available);
        width.round().clamp(min, max)
    }

    // A positive pointer delta widens the left pane and narrows the right.
    fn delta(self, dx: f32) -> f32 {
        match self {
            Sidebar => dx,
            Details => -dx,
        }
    }

    fn hint(self, collapsed: bool) -> &'static str {
        match self {
            Sidebar => "Resize sidebar. Drag the edge or use Left and Right when focused.",
            Details if collapsed => "Show Game Details. Click, drag left or press Left.",
            Details => {
                "Resize Game Details. Drag or use Left and Right. Move past the minimum to hide."
            }
        }
    }
}

struct Drag {
    divider: Divider,
    start_x: f32,
    available: f32,
    initial: f32,
    preview: f32,
    moved: bool,
}

impl Drag {
    fn width(&self, x: f32) -> f32 {
        let width = self.initial + self.divider.delta(x - self.start_x);
        if self.divider == Details {
            // Snap open on a short pull. The user needn't drag through the
            // entire minimum width before seeing the pane again.
            let threshold = if self.initial == 0. {
                DRAG_THRESHOLD
            } else {
                MIN_DETAILS
            };
            if width < threshold {
                return 0.;
            }
        }
        self.divider.fit(width, self.available)
    }
}

pub(super) struct Layout {
    pub(super) widths: PaneWidths,
    pub(super) systems_open: bool,
    sidebar_focus: FocusHandle,
    details_focus: FocusHandle,
    drag: Option<Drag>,
}

impl Layout {
    pub(super) fn new(paths: &Paths, window: &mut Window, cx: &mut Cx) -> Self {
        let layout = Self {
            widths: paths.widths(),
            systems_open: false,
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
            && (self.sidebar_layout.systems_open
                || matches!(
                    self.view.scope,
                    Scope::Source(Source::RetroArch) | Scope::Platform(_)
                ))
    }

    /// A compact drawer overlays the library without consuming more space.
    pub(super) fn sidebar_space(&self) -> f32 {
        let layout = &self.sidebar_layout;
        match self.navigation() {
            fluid_ui::Sidebar::Compact { .. } if self.mobile() => 0.,
            fluid_ui::Sidebar::Docked { collapsed: false } => {
                layout.preview(Sidebar).unwrap_or_else(|| {
                    Sidebar.fit(
                        layout.widths.sidebar_width.unwrap_or(DEFAULT_WIDTH),
                        self.width,
                    )
                })
            }
            _ => RAIL_WIDTH,
        }
    }

    fn can_dock_details(&self) -> bool {
        self.width >= 1020.
            && self.import.is_none()
            && self.playlist().is_none()
            && self.selected().is_some()
    }

    pub(super) fn details_width(&self) -> Option<f32> {
        if !self.can_dock_details() {
            return None;
        }
        let layout = &self.sidebar_layout;
        if let Some(width) = layout.preview(Details) {
            return (width > 0.).then_some(width);
        }
        // Focusing a hidden pane opens it temporarily without changing the preference.
        if layout.widths.details_collapsed && !matches!(self.panel, Panel::Details) {
            return None;
        }
        let available = self.content_width();
        let preferred = layout
            .widths
            .details_width
            .unwrap_or_else(|| (available * 0.42).clamp(360., 565.));
        Some(Details.fit(preferred, available))
    }

    pub(super) fn details_handle(&self) -> bool {
        self.can_dock_details() && self.details_width().is_none()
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
            Details => self.content_width(),
        }
    }

    fn pane_width(&self, divider: Divider) -> f32 {
        match divider {
            Sidebar => self.sidebar_space(),
            Details => self.details_width().unwrap_or_default(),
        }
    }

    fn commit_width(&mut self, divider: Divider, width: f32, w: &mut Window) {
        let mut next = self.sidebar_layout.widths;
        if width == self.pane_width(divider) {
            return;
        }
        match divider {
            Sidebar => next.sidebar_width = Some(width),
            Details => {
                next.details_collapsed = width == 0.;
                if !next.details_collapsed {
                    next.details_width = Some(width);
                }
            }
        }
        self.save_widths(next, divider, w);
    }

    fn restore_details(&mut self, w: &mut Window) {
        let mut next = self.sidebar_layout.widths;
        next.details_collapsed = false;
        self.save_widths(next, Details, w);
    }

    fn save_widths(&mut self, next: PaneWidths, divider: Divider, w: &mut Window) {
        if let Err(error) = self.paths.save_with_widths(&self.view, next) {
            self.error = error.to_string();
            self.speak(self.error.clone(), w);
        } else {
            self.sidebar_layout.widths = next;
            if divider == Details && next.details_collapsed && matches!(self.panel, Panel::Details)
            {
                self.close(w);
                w.focus(self.sidebar_layout.focus(Details));
            }
            let width = self.pane_width(divider);
            self.speak(
                match divider {
                    Sidebar => format!("Sidebar width {width} pixels"),
                    Details if next.details_collapsed => {
                        "Game Details hidden. Press Left to restore.".into()
                    }
                    Details => format!("Game Details width {width} pixels"),
                },
                w,
            );
        }
    }

    pub(super) fn divider_hint(&self, divider: Divider) -> &'static str {
        divider.hint(self.pane_width(divider) == 0.)
    }

    pub(super) fn divider(&self, divider: Divider, cx: &Cx) -> Stateful<Div> {
        let width = self.pane_width(divider);
        let collapsed = width == 0.;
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
            .cursor(CursorStyle::ResizeLeftRight)
            .when(divider == Sidebar, |d| {
                d.left(px(width - 4.)).top_0().bottom_0()
            })
            .when(divider == Details, |d| {
                d.right(px((width - 4.).max(0.)))
                    .top(px(TOOLBAR_HEIGHT))
                    .bottom(fluid_ui::FOOTER_HEIGHT)
            })
            .w(px(if collapsed { HANDLE } else { 8. }))
            .focus(|s| s.bg(Hsla::from(rgb(ACCENT)).opacity(0.22)))
            .when(collapsed, |d| {
                d.child(
                    ui::row()
                        .justify_center()
                        .w_full()
                        .h(px(76.))
                        .rounded_l(px(6.))
                        .bg(rgb(0x292929))
                        .when(active, |s| s.bg(rgb(ui::ACTIVE)))
                        .group_hover(id, |s| s.bg(rgb(ui::ACTIVE)))
                        .child(
                            div()
                                .w(px(3.))
                                .h(px(32.))
                                .rounded_full()
                                .bg(rgb(ui::MUTED))
                                .group_hover(id, |s| s.bg(rgb(ACCENT))),
                        ),
                )
            })
            .when(!collapsed, |d| {
                d.child(
                    div()
                        .w(px(2.))
                        .h_full()
                        .when(divider == Sidebar, |s| s.border_l_1())
                        .when(divider == Details, |s| s.border_r_1())
                        .border_color(rgb(LINE))
                        .when(active, |line| {
                            line.bg(rgb(ACCENT)).border_color(rgb(ACCENT))
                        })
                        .group_hover(id, |line| line.bg(rgb(ACCENT)).border_color(rgb(ACCENT))),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |app, e: &MouseDownEvent, w, cx| {
                    w.focus(app.sidebar_layout.focus(divider));
                    app.sidebar_layout.drag = Some(Drag {
                        divider,
                        start_x: e.position.x.into(),
                        available: app.available(divider),
                        initial: width,
                        preview: width,
                        moved: false,
                    });
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(move |app, e: &KeyDownEvent, w, cx| {
                let key = e.keystroke.key.as_str();
                let width = app.pane_width(divider);
                let available = app.available(divider);
                let (min, max) = divider.limits(available);
                if app.sidebar_layout.dragging().is_some() {
                    if matches!(key, "left" | "right" | "home" | "end") {
                        cx.stop_propagation();
                    }
                    return;
                }
                if width == 0. && matches!(key, "left" | "enter" | "space") {
                    app.restore_details(w);
                } else {
                    let next = match key {
                        "right" if divider == Details && width <= min => 0.,
                        "left" => divider.fit(width - divider.delta(16.), available),
                        "right" => divider.fit(width + divider.delta(16.), available),
                        "home" => min,
                        "end" => max,
                        _ => return,
                    };
                    app.commit_width(divider, next, w);
                }
                cx.notify();
                cx.stop_propagation();
            }))
    }

    pub(super) fn move_sidebar(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Cx) {
        let Some(drag) = &mut self.sidebar_layout.drag else {
            return;
        };
        cx.stop_propagation();
        if e.pressed_button == Some(MouseButton::Left) {
            let x = f32::from(e.position.x);
            drag.moved |= (x - drag.start_x).abs() >= DRAG_THRESHOLD;
            let next = drag.width(x);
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
            let x = f32::from(e.position.x);
            if drag.initial == 0. && !drag.moved && (x - drag.start_x).abs() < DRAG_THRESHOLD {
                self.restore_details(w);
            } else {
                let width = drag.width(x);
                self.commit_width(drag.divider, width, w);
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
    assert_eq!(Details.fit(720., 720.), 360.);
    assert_eq!(Details.fit(800., 1920.), 720.);
    assert_eq!(Details.fit(100., 1024.), 320.);
}
