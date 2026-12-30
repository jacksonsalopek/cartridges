//! Routing-style desktop sidebar splitter. A temporary fit or an unfinished
//! drag never replaces the preferred width used by layout saves.
use super::*;
use ui::{ACCENT, Cx, LINE};

pub(super) const DEFAULT_WIDTH: f32 = 256.;
const MIN_WIDTH: f32 = 200.;
const MAX_WIDTH: f32 = 400.;
// Four gallery columns, or the playlist's source and playtime columns.
const MIN_CONTENT: f32 = 720.;
pub(super) const HINT: &str = "Resize sidebar. Drag the edge or use Left and Right when focused.";

fn fit(width: f32, window: f32) -> f32 {
    let limit = (window - MIN_CONTENT).floor().clamp(MIN_WIDTH, MAX_WIDTH);
    width.round().clamp(MIN_WIDTH, limit)
}

struct Drag {
    offset: f32,
    preview: f32,
}

pub(super) struct Layout {
    pub(super) preferred: f32,
    pub(super) focus: FocusHandle,
    drag: Option<Drag>,
}

impl Layout {
    pub(super) fn new(paths: &Paths, window: &mut Window, cx: &mut Cx) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        cx.on_blur(&focus, window, |app, _, cx| {
            if app.sidebar_layout.cancel() {
                cx.notify();
            }
        })
        .detach();
        cx.observe_window_activation(window, |app, w, cx| {
            if !w.is_window_active() && app.sidebar_layout.cancel() {
                cx.notify();
            }
        })
        .detach();
        Self {
            preferred: paths.sidebar_width().round().clamp(MIN_WIDTH, MAX_WIDTH),
            focus,
            drag: None,
        }
    }

    pub(super) fn resizing(&self) -> bool {
        self.drag.is_some()
    }

    pub(super) fn cancel(&mut self) -> bool {
        self.drag.take().is_some()
    }
}

impl Launcher {
    /// A compact drawer overlays the library without consuming more space.
    pub(super) fn sidebar_space(&self) -> f32 {
        match self.navigation() {
            fluid_ui::Sidebar::Compact { .. } if self.mobile() => 0.,
            fluid_ui::Sidebar::Docked { collapsed: false } => {
                let layout = &self.sidebar_layout;
                layout
                    .drag
                    .as_ref()
                    .map_or_else(|| fit(layout.preferred, self.width), |d| d.preview)
            }
            _ => 64.,
        }
    }

    fn commit_sidebar(&mut self, next: f32, w: &Window) {
        let width = fit(next, self.width);
        if width == fit(self.sidebar_layout.preferred, self.width) {
            return;
        }
        if let Err(error) = self.paths.save_with_sidebar(&self.view, width) {
            self.error = error.to_string();
            self.speak(self.error.clone(), w);
        } else {
            self.sidebar_layout.preferred = width;
            self.speak(format!("Sidebar width {width} pixels"), w);
        }
    }

    pub(super) fn sidebar_divider(&self, cx: &Cx) -> Stateful<Div> {
        const ID: &str = "sidebar-divider";
        let width = self.sidebar_space();
        div()
            .id(ID)
            .track_focus(&self.sidebar_layout.focus)
            .group(ID)
            .absolute()
            .flex()
            .justify_center()
            .cursor(CursorStyle::ResizeLeftRight)
            .left(px(width - 4.))
            .top_0()
            .bottom_0()
            .w(px(8.))
            .focus(|s| s.bg(Hsla::from(rgb(ACCENT)).opacity(0.22)))
            .child(
                div()
                    .w(px(2.))
                    .h_full()
                    .border_l_1()
                    .border_color(rgb(LINE))
                    .when(self.sidebar_layout.resizing(), |line| {
                        line.bg(rgb(ACCENT)).border_color(rgb(ACCENT))
                    })
                    .group_hover(ID, |line| line.bg(rgb(ACCENT)).border_color(rgb(ACCENT))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |app, e: &MouseDownEvent, w, cx| {
                    w.focus(&app.sidebar_layout.focus);
                    app.sidebar_layout.drag = Some(Drag {
                        offset: f32::from(e.position.x) - width,
                        preview: width,
                    });
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|app, e: &KeyDownEvent, w, cx| {
                let width = app.sidebar_space();
                let next = match e.keystroke.key.as_str() {
                    "left" => width - 16.,
                    "right" => width + 16.,
                    "home" => MIN_WIDTH,
                    "end" => MAX_WIDTH,
                    _ => return,
                };
                if !app.sidebar_layout.resizing() {
                    app.commit_sidebar(next, w);
                    cx.notify();
                }
                cx.stop_propagation();
            }))
    }

    pub(super) fn move_sidebar(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Cx) {
        let Some(drag) = &mut self.sidebar_layout.drag else {
            return;
        };
        cx.stop_propagation();
        if e.pressed_button == Some(MouseButton::Left) {
            let next = fit(f32::from(e.position.x) - drag.offset, self.width);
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
            self.commit_sidebar(f32::from(e.position.x) - drag.offset, w);
            cx.stop_propagation();
            cx.notify();
        }
    }
}

#[::core::prelude::v1::test]
fn sidebar_respects_the_desktop_and_workspace_limits() {
    assert_eq!(fit(156., 1280.), 200.);
    assert_eq!(fit(400., 1080.5), 360.);
    assert_eq!(fit(256.5, 1080.), 257.);
    assert_eq!(fit(480., 1280.), 400.);
}
