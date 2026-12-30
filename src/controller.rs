//! Translate gamepad input to the same commands and selection changes as GPUI.
//! Text remains owned by GPUI. No synthetic OS keys or pointer events.
use super::*;
use gamepad::Button::*;
use ui::{Controls, Cx};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InputMode {
    Pointer,
    Keyboard,
    Gamepad(Point<Pixels>),
}

impl Launcher {
    pub fn using_pad(&self) -> bool {
        matches!(self.input_mode, InputMode::Gamepad(_))
    }

    pub fn navigation_focus(&self) -> bool {
        self.input_mode != InputMode::Pointer
    }

    // Observe during capture, including over occluding dialogs and scrollable
    // children. A redraw can replay a stationary pointer over the selected tile.
    pub fn watch_pointer(&self, cx: &Cx) -> impl IntoElement {
        let view = cx.weak_entity();
        let InputMode::Gamepad(origin) = self.input_mode else {
            unreachable!()
        };
        canvas(
            |_, _, _| (),
            move |_, _, w, _| {
                let reset = move |cx: &mut App| {
                    let _ = view.update(cx, |app, cx| {
                        if app.using_pad() {
                            app.input_mode = InputMode::Pointer;
                            cx.notify();
                        }
                    });
                };
                let moved = reset.clone();
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    let delta = e.position - origin;
                    if phase.capture() && (delta.x.abs() > px(2.) || delta.y.abs() > px(2.)) {
                        moved(cx)
                    }
                });
                let scrolled = reset.clone();
                w.on_mouse_event(move |_: &ScrollWheelEvent, phase, _, cx| {
                    if phase.capture() {
                        scrolled(cx)
                    }
                });
                w.on_mouse_event(move |_: &MouseDownEvent, phase, _, cx| {
                    if phase.capture() {
                        reset(cx)
                    }
                });
            },
        )
        .absolute()
    }

    fn adjacent_scope(&self, forward: bool) -> Scope {
        // Never surface Hidden in ordinary browsing. It stays an explicit
        // choice in Settings, even when it's the only nonempty section.
        let mut scopes = vec![Scope::All, Scope::Favorites];
        scopes.extend(
            self.snap
                .playlists
                .iter()
                .map(|p| Scope::Playlist(p.id.clone())),
        );
        for source in self.visible_sources() {
            scopes.push(Scope::Source(source));
            if source == Source::RetroArch {
                scopes.extend(self.snap.platforms().keys().cloned().map(Scope::Platform));
            }
        }
        let Some(index) = scopes.iter().position(|s| *s == self.view.scope) else {
            return Scope::All;
        };
        let step = if forward { 1 } else { scopes.len() - 1 };
        scopes[(index + step) % scopes.len()].clone()
    }

    pub fn controller_input(&mut self, button: gamepad::Button, w: &mut Window, cx: &mut Cx) {
        if button == Disconnected {
            if self.using_pad() {
                self.input_mode = InputMode::Pointer;
            }
            return;
        }
        if !w.is_window_active() {
            return;
        }
        self.input_mode = InputMode::Gamepad(w.mouse_position());
        let overlay = self.panel.visible() || self.drawer || self.friends_open.is_some();
        if button == East {
            let back = if overlay
                || self.import.is_some()
                || !self.error.is_empty()
                || self.view.scope == Scope::All
                || !self.view.query.is_empty()
            {
                Cmd::Dismiss
            } else {
                Cmd::Scope(Scope::All)
            };
            if !cx.stop_active_drag(w) {
                self.dispatch(back, w, cx);
            }
            return;
        }
        // The pointer-only friends popover disappears with the keyboard bar.
        // Consume the first button so dismissing it can never launch a game.
        if self.friends_open.take().is_some() || cx.has_active_drag() {
            return;
        }
        let direction = match button {
            Up => Some("up"),
            Down => Some("down"),
            Left => Some("left"),
            Right => Some("right"),
            _ => None,
        };
        if matches!(self.panel, Panel::ControllerSearch { .. }) {
            self.search_pad_input(button, w, cx);
            return;
        }
        if matches!(self.panel, Panel::Sort) {
            if let Some(key) = direction.or(match button {
                South => Some("enter"),
                RightTrigger => Some("escape"),
                _ => None,
            }) {
                self.sort_key(key, w, cx);
            }
            return;
        }
        let picker = matches!(
            self.panel,
            Panel::Rail | Panel::Memberships(_) | Panel::Picker(_)
        );
        // A modal consumes all gamepad buttons, even if its first control
        // hasn't been painted yet. Never fall through to Play.
        if overlay {
            if let Some(key) = direction {
                if picker && !self.choices.is_empty() {
                    let columns = if matches!(self.panel, Panel::Picker(_)) {
                        self.picker_columns()
                    } else {
                        1
                    };
                    self.move_option(key, columns, self.choices.len(), w, cx);
                } else if matches!(self.panel, Panel::Help | Panel::Details) {
                    let controls = cx.global::<Controls>();
                    let scroll = if matches!(self.panel, Panel::Details) {
                        &controls.detail_scroll
                    } else {
                        &controls.dialog_scroll
                    };
                    let y = if matches!(button, Up | Left) {
                        56.
                    } else {
                        -56.
                    };
                    scroll.set_offset(scroll.offset() + point(px(0.), px(y)));
                } else {
                    self.focus_control(matches!(button, Up | Left), w, cx);
                }
                return;
            }
            let cmd = match button {
                South if picker && self.panel_focus.is_focused(w) => self.option_command(),
                South
                    if self.panel_focus.contains_focused(w, cx)
                        || self.drawer_focus.contains_focused(w, cx) =>
                {
                    cx.global::<Controls>().focused_command(w)
                }
                Start
                    if matches!(
                        self.panel,
                        Panel::Memberships(_) | Panel::Picker(_) | Panel::Rename(_) | Panel::Editor
                    ) =>
                {
                    Some(Cmd::Save)
                }
                North if matches!(self.panel, Panel::Memberships(_) | Panel::Rail) => {
                    Some(Cmd::New(matches!(self.panel, Panel::Memberships(_))))
                }
                Back if matches!(self.panel, Panel::Settings) => Some(Cmd::Help),
                _ => None,
            };
            if let Some(cmd) = cmd {
                self.dispatch(cmd, w, cx);
            }
            return;
        }
        if let Some(import) = &self.import {
            if let Some(key) = direction {
                self.move_option(key, self.import_columns(), import.choices.len(), w, cx);
            } else {
                let cmd = match button {
                    South if import.choices.is_empty() && !import.loading => Cmd::Scan,
                    South => Cmd::Mark(self.cursor),
                    West => Cmd::MarkAll,
                    North => Cmd::Sources,
                    Start if !import.loading => Cmd::Commit,
                    _ => return,
                };
                self.dispatch(cmd, w, cx);
            }
            return;
        }
        if !self.error.is_empty() {
            return;
        }
        if !self.focus.is_focused(w) {
            // Returning from Tab or text input takes one press. Never launch
            // while another control is focused.
            w.focus(&self.focus);
            if button == South {
                return;
            }
        }
        if let Some(key) = direction {
            self.move_selection(key, false, w, cx);
            return;
        }
        w.focus(&self.focus);
        let cmd = match button {
            LeftTrigger => Cmd::Search,
            RightTrigger if self.playlist().is_none() => Cmd::SortMenu,
            LeftShoulder | RightShoulder => {
                Cmd::Scope(self.adjacent_scope(button == RightShoulder))
            }
            South if !self.ids.is_empty() => {
                let Some(id) = self
                    .view
                    .selected
                    .as_ref()
                    .filter(|id| self.ids.contains(id))
                else {
                    return;
                };
                Cmd::Play(id.clone())
            }
            South if !self.view.query.is_empty() => Cmd::Clear,
            South if self.playlist().is_some() => Cmd::EditGames,
            South if self.view.scope == Scope::All => Cmd::Import,
            West if self.selected().is_some() => Cmd::Favorite,
            North if self.selected().is_some() || self.playlist().is_some() => Cmd::More,
            Start => Cmd::Settings,
            Back => Cmd::Help,
            _ => return,
        };
        self.dispatch(cmd, w, cx);
    }
}
