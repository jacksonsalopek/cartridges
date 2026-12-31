//! The controller keyboard edits the regular search field. Its live results
//! use the same generation checks as a query typed on a physical keyboard.
use super::*;
use ui::{ACCENT, ACTIVE, Cx, LINE, MAIN, RED, col, hit, icon, label, meta, row};

const ROWS: [&[u8; 10]; 4] = [b"1234567890", b"qwertyuiop", b"asdfghjkl'", b"zxcvbnm-.:"];
const COLS: usize = ROWS[0].len();

#[derive(Clone, Copy, Debug)]
pub enum Key {
    Letter(char),
    Space,
    Delete,
    Done,
}

impl Launcher {
    pub fn open_search_pad(&mut self, w: &mut Window, cx: &mut Cx) {
        self.show(
            Panel::ControllerSearch {
                original: self.text(0, cx),
                selected: self.view.selected.clone(),
            },
            w,
            cx,
        );
        self.cursor = 2 * COLS; // A, just below Q
        self.input_focus(0, w, cx);
        let [select, back, delete, space] = self.controller.faces;
        self.speak(format!("Search games. Move to a key and press {select}. {delete} deletes, {space} adds a space, Menu shows results and {back} cancels."), w);
    }

    pub fn finish_search(&mut self, keep: bool, w: &mut Window, cx: &mut Cx) {
        let Panel::ControllerSearch { original, selected } = &self.panel else {
            return;
        };
        if !keep {
            self.view.selected = selected.clone();
            self.set_text(0, original.clone(), cx);
        }
        // A final edit can still be in the background queue. Reconcile now so
        // the next Play can never target a game from an earlier search.
        self.view.query = self.text(0, cx);
        self.refresh();
        self.close(w);
        w.focus(&self.focus);
        self.announce_selection(w);
        cx.notify();
    }

    pub fn search_key(&mut self, key: Key, w: &mut Window, cx: &mut Cx) {
        if !matches!(self.panel, Panel::ControllerSearch { .. }) {
            return;
        }
        let ch = match key {
            Key::Letter(ch) => Some(ch),
            Key::Space => Some(' '),
            Key::Delete => None,
            Key::Done => return self.finish_search(true, w, cx),
        };
        self.inputs[0].update(cx, |field, cx| field.type_key(ch, w, cx));
        self.input_focus(0, w, cx);
        cx.notify();
    }

    pub fn search_pad_input(&mut self, button: gamepad::Button, w: &mut Window, cx: &mut Cx) {
        use gamepad::Button::*;
        let (r, c) = (self.cursor / COLS, self.cursor % COLS);
        let rows = ROWS.len();
        let next = match button {
            Left => r * COLS + (c + COLS - 1) % COLS,
            Right => r * COLS + (c + 1) % COLS,
            Up => (r + rows - 1) % rows * COLS + c,
            Down => (r + 1) % rows * COLS + c,
            South => return self.search_key(Key::Letter(ROWS[r][c] as char), w, cx),
            West => return self.search_key(Key::Delete, w, cx),
            North => return self.search_key(Key::Space, w, cx),
            Start | LeftTrigger => return self.finish_search(true, w, cx),
            _ => return,
        };
        self.cursor = next;
        self.input_focus(0, w, cx);
        self.speak((ROWS[next / COLS][next % COLS] as char).to_string(), w);
        cx.notify();
    }

    pub fn search_keyboard(&self, cx: &Cx) -> Div {
        let small = self.width < 540.;
        let pad = self.using_pad();
        let gap = if small { 4. } else { 6. };
        let count = self.ids.len();
        let mut keyboard = col()
            .id("search-keyboard")
            .track_focus(&self.panel_focus)
            .occlude()
            .w(px((self.width - 24.).min(604.)))
            .p(px(if small { 10. } else { 16. }))
            .gap(px(gap))
            .bg(rgb(0x111111))
            .border_1()
            .border_color(rgb(LINE))
            .rounded(px(10.))
            .shadow_lg()
            .child(
                row()
                    .gap(px(10.))
                    .mb(px(6.))
                    .child(
                        row()
                            .h(px(38.))
                            .flex_1()
                            .gap(px(9.))
                            .px(px(10.))
                            .bg(rgb(0x090909))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(rgb(ACCENT))
                            .child(icon("search", 16.))
                            .child(self.inputs[0].clone())
                            .child(meta(if count == 1 {
                                "1 result".into()
                            } else {
                                format!("{count} results")
                            })),
                    )
                    .child(
                        hit("Cancel search", Cmd::Dismiss, cx)
                            .gap(px(6.))
                            .h(px(34.))
                            .px(px(4.))
                            .hover(|s| s.bg(rgb(0x282828)))
                            .when(!small, |d| d.child(label("Cancel")))
                            .when(pad, |d| d.child(self.pad_key("B")))
                            .when(small && !pad, |d| d.child(icon("x", 18.))),
                    ),
            );

        for (r, keys) in ROWS.iter().enumerate() {
            let mut line = row().gap(px(gap));
            for (c, &byte) in keys.iter().enumerate() {
                let active = pad && r * COLS + c == self.cursor;
                let ch = byte as char;
                line = line.child(
                    hit(ch.to_string(), Cmd::SearchKey(Key::Letter(ch)), cx)
                        .flex_1()
                        .h(px(if small { 34. } else { 40. }))
                        .justify_center()
                        .bg(rgb(if active { ACTIVE } else { 0x242424 }))
                        .border_1()
                        .border_color(rgb(if active { ACCENT } else { 0x333333 }))
                        .hover(|d| d.bg(rgb(0x393939)))
                        .child(
                            label(ch.to_ascii_uppercase().to_string())
                                .text_size(px(14.))
                                .text_color(rgb(MAIN)),
                        ),
                );
            }
            keyboard = keyboard.child(line);
        }

        let mut actions = row().mt(px(6.)).gap(px(gap)).when(!small, |d| {
            d.child(
                row()
                    .w(px(68.))
                    .gap(px(6.))
                    .when(pad, |d| d.child(self.pad_key("A")).child(meta("Type"))),
            )
        });
        for (name, hint, key) in [
            ("Delete", "X", Key::Delete),
            ("Space", "Y", Key::Space),
            ("Done", "Menu", Key::Done),
        ] {
            let done = matches!(key, Key::Done);
            actions = actions.child(
                hit(name, Cmd::SearchKey(key), cx)
                    .flex_1()
                    .h(px(36.))
                    .gap(px(6.))
                    .justify_center()
                    .bg(rgb(if done { RED } else { 0x222222 }))
                    .hover(move |d| d.bg(rgb(if done { 0xec232d } else { 0x333333 })))
                    .when(pad, |d| d.child(self.pad_key(hint)))
                    .child(label(name)),
            );
        }
        row()
            .absolute()
            .inset_0()
            .occlude()
            .items_end()
            .justify_center()
            .pb(px(if small { 12. } else { 24. }))
            .bg(rgba(0x00000065))
            .child(keyboard.child(actions))
    }
}
