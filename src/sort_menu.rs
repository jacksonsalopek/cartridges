//! The sort popover belongs to the toolbar. Its position follows the button
//! during layout, including when the mobile toolbar wraps onto two lines.
use super::*;
use ui::{ACCENT, ACTIVE, Cx, LINE, MAIN, col, grow, hit, icon, pad_key, row};

const OPTIONS: [(Sort, &str); 3] = [
    (Sort::Played, "Last played"),
    (Sort::Added, "Date added"),
    (Sort::Title, "Title"),
];

fn option_index(sort: Sort) -> usize {
    OPTIONS.iter().position(|(item, _)| *item == sort).unwrap()
}

impl Launcher {
    pub fn open_sort_menu(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.playlist().is_some() || self.import.is_some() || self.panel.visible() {
            return;
        }
        self.show(Panel::Sort, w, cx);
        self.cursor = option_index(self.view.sort);
        self.speak(format!("Sort by, {} selected", OPTIONS[self.cursor].1), w);
    }

    /// Handle both keyboard and controller input without moving the game selection.
    pub fn sort_key(&mut self, key: &str, w: &mut Window, cx: &mut Cx) -> bool {
        if !matches!(self.panel, Panel::Sort) {
            return false;
        }
        let n = OPTIONS.len();
        let next = match key {
            "up" | "left" => Some((self.cursor + n - 1) % n),
            "down" | "right" => Some((self.cursor + 1) % n),
            "home" => Some(0),
            "end" => Some(n - 1),
            "enter" | "space" => {
                self.dispatch(Cmd::Sort(OPTIONS[self.cursor].0), w, cx);
                None
            }
            "escape" | "tab" => {
                self.dispatch(Cmd::Dismiss, w, cx);
                None
            }
            _ => None,
        };
        if let Some(next) = next {
            self.cursor = next;
            self.speak(format!("{}, {} of {n}", OPTIONS[next].1, next + 1), w);
            cx.notify();
        }
        true
    }

    pub fn sort_button(&self, narrow: bool, cx: &Cx) -> Div {
        let open = matches!(self.panel, Panel::Sort);
        let pad = self.using_pad();
        let width = if narrow { 36. } else { 140. } + if pad { 32. } else { 0. };
        let button = hit("Sort games", Cmd::SortMenu, cx)
            .size_full()
            .justify_center()
            .px(px(if narrow { 6. } else { 9. }))
            .gap(px(6.))
            .bg(rgb(if open { 0x303030 } else { 0x212121 }))
            .hover(|d| d.bg(rgb(0x303030)))
            .when(open, |d| d.border_1().border_color(rgb(ACCENT)))
            .child(icon("sort", 16.))
            .when(!narrow, |d| {
                d.child(OPTIONS[option_index(self.view.sort)].1)
                    .child(grow())
            })
            .when(pad, |d| d.child(pad_key("RT")))
            .when(!narrow, |d| d.child(icon("down", 14.)))
            .on_key_down(cx.listener(|app, event: &KeyDownEvent, w, cx| {
                if matches!(
                    event.keystroke.key.as_str(),
                    "enter" | "space" | "down" | "up"
                ) {
                    cx.stop_propagation();
                    if !event.is_held {
                        app.dispatch(Cmd::SortMenu, w, cx);
                    }
                }
            }))
            // GPUI buttons otherwise activate on key release, which can reopen
            // the menu after Enter restores focus to this button.
            .capture_key_up(|event, w, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    w.prevent_default();
                    cx.stop_propagation();
                }
            });
        div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(34.))
            .child(button)
            .when(open, |d| d.child(deferred(self.sort_options(cx))))
    }

    fn sort_options(&self, cx: &Cx) -> Div {
        col()
            .absolute()
            .right_0()
            .top(px(40.))
            .w(px(172.))
            .p(px(5.))
            .gap(px(2.))
            .border_1()
            .border_color(rgb(LINE))
            .rounded(px(8.))
            .shadow_lg()
            .bg(rgb(0x151515))
            .track_focus(&self.panel_focus)
            .occlude()
            .children(
                OPTIONS
                    .into_iter()
                    .enumerate()
                    .map(|(index, (sort, name))| {
                        let checked = sort == self.view.sort;
                        row()
                            .id(("sort-option", index))
                            .h(px(34.))
                            .px(px(10.))
                            .rounded(px(5.))
                            .cursor_pointer()
                            .when(self.cursor == index, |d| d.bg(rgb(ACTIVE)))
                            .when(!self.using_pad() && self.cursor != index, |d| {
                                d.hover(|d| d.bg(rgb(0x353535)))
                            })
                            .text_color(rgb(if checked { ACCENT } else { MAIN }))
                            .child(name)
                            .child(grow())
                            .when(checked, |d| d.child(icon("check", 14.)))
                            .on_click(cx.listener(move |app, _, w, cx| {
                                cx.stop_propagation();
                                app.dispatch(Cmd::Sort(sort), w, cx);
                            }))
                    }),
            )
    }

    /// Intercept the initial press outside the deferred menu, so dismissing
    /// above a Play button cannot activate it on release.
    pub fn sort_dismiss_target(&self, cx: &Cx) -> Div {
        div()
            .absolute()
            .inset_0()
            .block_mouse_except_scroll()
            .on_any_mouse_down(cx.listener(|app, _, w, cx| {
                cx.stop_propagation();
                w.prevent_default();
                app.dispatch(Cmd::Dismiss, w, cx);
            }))
    }
}
