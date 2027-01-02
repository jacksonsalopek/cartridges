//! Translate gamepad input to the same commands and selection changes as GPUI.
//! Text remains owned by GPUI. No synthetic OS keys or pointer events.
use super::*;
use gamepad::Button::*;
use ui::{Controls, Cx};

#[derive(Clone, Debug, PartialEq)]
pub enum InputMode {
    Pointer,
    Keyboard,
    Gamepad(Point<Pixels>),
    Sidebar(Point<Pixels>, SidebarItem),
}

// Keep a logical target, not a row index. Playlist rows can be offscreen,
// and a scan may add or remove source rows while the sidebar is focused.
#[derive(Clone, Debug, PartialEq)]
pub enum SidebarItem {
    Scope(Scope),
    Playlists,
    NewPlaylist,
    Sources,
    Help,
    Settings,
    Toggle,
}

impl SidebarItem {
    pub(super) fn in_browse_section(&self) -> bool {
        matches!(
            self,
            Self::NewPlaylist
                | Self::Scope(
                    Scope::Playlist(_) | Scope::Source(Source::RetroArch) | Scope::Platform(_)
                )
        )
    }
}

impl Launcher {
    pub fn using_pad(&self) -> bool {
        matches!(
            self.input_mode,
            InputMode::Gamepad(_) | InputMode::Sidebar(..)
        )
    }

    pub fn navigation_focus(&self) -> bool {
        self.input_mode != InputMode::Pointer
    }

    // Observe during capture, including over occluding dialogs and scrollable
    // children. A redraw can replay a stationary pointer over the selected tile.
    pub fn watch_pointer(&self, cx: &Cx) -> impl IntoElement {
        let view = cx.weak_entity();
        let (InputMode::Gamepad(origin) | InputMode::Sidebar(origin, _)) = self.input_mode else {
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

    pub fn sidebar_action(&self, item: &SidebarItem) -> (String, Cmd) {
        use SidebarItem as Item;
        match item {
            Item::Scope(scope) => {
                let cmd = if (self.rail || self.drawer)
                    && *scope == Scope::Source(Source::RetroArch)
                    && !self.snap.platforms().is_empty()
                {
                    Cmd::Systems
                } else {
                    Cmd::Scope(scope.clone())
                };
                (ui::caption(scope, &self.snap), cmd)
            }
            Item::Playlists => ("Browse playlists".into(), Cmd::Playlists),
            Item::NewPlaylist => ("New Playlist".into(), Cmd::New(false)),
            Item::Sources => ("Manage Sources".into(), Cmd::ManageSources),
            Item::Settings => ("Settings".into(), Cmd::Settings),
            Item::Help => ("Controller shortcuts".into(), Cmd::Help),
            Item::Toggle => (
                if self.rail {
                    "Expand sidebar"
                } else {
                    "Collapse sidebar"
                }
                .into(),
                Cmd::Sidebar,
            ),
        }
    }

    fn sidebar_items(&self) -> Vec<SidebarItem> {
        use SidebarItem as Item;
        let mut items = vec![
            Item::Scope(Scope::All),
            Item::Scope(Scope::Favorites),
            Item::Scope(Scope::Hidden),
        ];
        if self.rail {
            items.push(Item::Playlists);
        } else {
            items.push(Item::NewPlaylist);
            items.extend(
                self.snap
                    .playlists
                    .iter()
                    .map(|p| Item::Scope(Scope::Playlist(p.id.clone()))),
            );
            items.push(Item::Sources);
        }
        for source in self.visible_sources() {
            items.push(Item::Scope(Scope::Source(source)));
            if source == Source::RetroArch && self.systems_visible() {
                items.extend(
                    self.snap
                        .platforms()
                        .keys()
                        .cloned()
                        .map(|name| Item::Scope(Scope::Platform(name))),
                );
            }
        }
        if self.rail {
            items.push(Item::Sources);
        }
        items.extend([Item::Help, Item::Settings]);
        if self.mobile() {
            items.insert(0, Item::Toggle);
        } else {
            items.push(Item::Toggle);
        }
        items
    }

    pub(super) fn reveal_sidebar_item(&mut self, item: SidebarItem, w: &mut Window, cx: &mut Cx) {
        if let SidebarItem::Scope(Scope::Playlist(id)) = &item
            && let Some(i) = self.snap.playlists.iter().position(|p| p.id == *id)
        {
            cx.global::<Controls>()
                .nav_playlists
                .scroll_to_item(i, ScrollStrategy::Center);
        }
        self.reveal_sidebar_control(item.clone(), w, cx);
        if !self.using_pad() {
            cx.notify();
            return;
        }
        let (name, _) = self.sidebar_action(&item);
        let [select, back, toggle, _] = self.controller.faces;
        let action = if self.rail { "expands" } else { "collapses" };
        self.speak(
            format!(
                "Sidebar. {name}. {select} selects, {back} returns, {toggle} {action} the sidebar."
            ),
            w,
        );
        self.input_mode = InputMode::Sidebar(w.mouse_position(), item);
        cx.notify();
    }

    pub fn focus_sidebar(&mut self, w: &mut Window, cx: &mut Cx) {
        self.input_mode = InputMode::Gamepad(w.mouse_position());
        if self.mobile() {
            self.drawer = true;
            self.rail = false;
        }
        w.focus(if self.drawer {
            &self.drawer_focus
        } else {
            &self.focus
        });
        let current = match &self.view.scope {
            Scope::Playlist(_) if self.rail => SidebarItem::Playlists,
            Scope::Platform(_) if self.rail => SidebarItem::Scope(Scope::Source(Source::RetroArch)),
            scope => SidebarItem::Scope(scope.clone()),
        };
        let item = self
            .sidebar_items()
            .into_iter()
            .find(|i| i == &current)
            .unwrap_or(SidebarItem::Scope(Scope::All));
        self.reveal_sidebar_item(item, w, cx);
    }

    pub(super) fn move_sidebar_focus(
        &mut self,
        item: &SidebarItem,
        down: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let items = self.sidebar_items();
        let Some(i) = items.iter().position(|nav| nav == item) else {
            if self.using_pad() {
                self.focus_sidebar(w, cx);
            }
            return;
        };
        let next = if down {
            (i + 1).min(items.len() - 1)
        } else {
            i.saturating_sub(1)
        };
        if self.using_pad() || items[next].in_browse_section() {
            self.reveal_sidebar_item(items[next].clone(), w, cx);
        }
    }

    fn sidebar_input(&mut self, button: gamepad::Button, w: &mut Window, cx: &mut Cx) {
        let InputMode::Sidebar(_, item) = &self.input_mode else {
            return;
        };
        if matches!(button, Up | Down) {
            self.move_sidebar_focus(&item.clone(), button == Down, w, cx);
            return;
        }
        if !self.sidebar_items().contains(item) {
            // Never activate a replacement for a target that just disappeared.
            self.focus_sidebar(w, cx);
            return;
        }
        match button {
            West => {
                let item = item.clone();
                self.dispatch(Cmd::Sidebar, w, cx);
                self.rail = !self.navigation().expanded();
                // The smallest layout has no rail to focus once closed.
                if self.mobile() && !self.drawer {
                    self.input_mode = InputMode::Gamepad(w.mouse_position());
                    self.announce_selection(w);
                    return;
                }
                let item = match item {
                    SidebarItem::NewPlaylist | SidebarItem::Scope(Scope::Playlist(_))
                        if self.rail =>
                    {
                        SidebarItem::Playlists
                    }
                    SidebarItem::Playlists if !self.rail => self
                        .playlist()
                        .or_else(|| self.snap.playlists.first())
                        .map_or(SidebarItem::NewPlaylist, |p| {
                            SidebarItem::Scope(Scope::Playlist(p.id.clone()))
                        }),
                    SidebarItem::Scope(Scope::Platform(_)) if self.rail => {
                        SidebarItem::Scope(Scope::Source(Source::RetroArch))
                    }
                    other => other,
                };
                self.reveal_sidebar_item(item, w, cx);
            }
            North
                if matches!(
                    item,
                    SidebarItem::NewPlaylist | SidebarItem::Scope(Scope::Playlist(_))
                ) =>
            {
                self.input_mode = InputMode::Gamepad(w.mouse_position());
                self.dispatch(Cmd::New(false), w, cx);
            }
            South | Right | East => {
                let (_, cmd) = self.sidebar_action(item);
                self.input_mode = InputMode::Gamepad(w.mouse_position());
                // Browsing the sidebar never changes view.selected. A reflow
                // or background refresh may have moved that ID to another row.
                self.anchor = true;
                if button == South {
                    self.dispatch(cmd, w, cx);
                } else {
                    self.drawer = false;
                    w.focus(&self.focus);
                    self.announce_selection(w);
                }
            }
            _ => {}
        }
    }

    pub fn controller_input(&mut self, button: gamepad::Button, w: &mut Window, cx: &mut Cx) {
        if button == Disconnected {
            if matches!(self.input_mode, InputMode::Sidebar(..)) {
                self.drawer = false;
                w.focus(&self.focus);
            }
            if self.using_pad() {
                self.input_mode = InputMode::Pointer;
            }
            return;
        }
        if !w.is_window_active() {
            return;
        }
        if let Scroll(delta) = button {
            if !self.using_pad() {
                self.input_mode = InputMode::Gamepad(w.mouse_position());
            }
            if !cx.has_active_drag() && self.sidebar_layout.dragging().is_none() {
                self.scroll_controller(delta, w, cx);
            }
            return;
        }
        if matches!(self.input_mode, InputMode::Sidebar(..))
            && !self.panel.visible()
            && self.import.is_none()
            && self.error.is_empty()
        {
            self.sidebar_input(button, w, cx);
            return;
        }
        self.input_mode = InputMode::Gamepad(w.mouse_position());
        let overlay = self.panel.visible() || self.drawer || self.friends_open.is_some();
        if button == East {
            if cx.stop_active_drag(w) {
                return;
            }
            if overlay
                || self.import.is_some()
                || !self.error.is_empty()
                || !self.view.query.is_empty()
            {
                self.dispatch(Cmd::Dismiss, w, cx);
            } else {
                self.focus_sidebar(w, cx);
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
        let picker = matches!(self.panel, Panel::Memberships(_) | Panel::Picker(_));
        // A modal consumes all gamepad buttons, even if its first control
        // hasn't been painted yet. Never fall through to Play.
        if overlay {
            if let Some(key) = direction {
                if matches!(self.panel, Panel::GalleryDetails) {
                    // Browse the Gallery without leaving the expanded bar.
                    self.move_selection(key, false, w, cx);
                } else if picker && !self.choices.is_empty() {
                    let columns = if matches!(self.panel, Panel::Picker(_)) {
                        self.picker_columns()
                    } else {
                        1
                    };
                    self.move_option(key, columns, self.choices.len(), w, cx);
                } else if matches!(self.panel, Panel::Help) || self.panel.is_details() {
                    self.scroll_panel(matches!(button, Up | Left), cx);
                } else {
                    self.focus_control(matches!(button, Up | Left), w, cx);
                }
                return;
            }
            let cmd = match button {
                // The drawer may already be open when switching to a pad.
                West if self.drawer => Some(Cmd::Sidebar),
                West if self.panel.is_details() => Some(Cmd::Favorite),
                North if self.panel.is_details() => Some(Cmd::More),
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
                        Panel::Memberships(_)
                            | Panel::Picker(_)
                            | Panel::Rename(_)
                            | Panel::Editor
                            | Panel::ManageSources
                    ) =>
                {
                    Some(Cmd::Save)
                }
                North if matches!(self.panel, Panel::Memberships(_)) => Some(Cmd::New(true)),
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
        if button == Left && self.position().is_multiple_of(self.library_columns()) {
            self.focus_sidebar(w, cx);
            return;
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
            West if self.selected().is_some() => Cmd::Details,
            North if self.selected().is_some_and(|g| !g.prefs.hidden) => Cmd::Memberships,
            North if self.selected().is_some() || self.playlist().is_some() => Cmd::More,
            Start => Cmd::Settings,
            Back => Cmd::Help,
            _ => return,
        };
        self.dispatch(cmd, w, cx);
    }
}
