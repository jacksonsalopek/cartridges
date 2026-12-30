use super::*;
pub const MAIN: u32 = 0xeeeeee;
pub const MUTED: u32 = 0xa7a7a7;
pub const LINE: u32 = 0x3e3e3e;
pub const ACCENT: u32 = 0xe48182;
pub const RED: u32 = 0xd6131c;
pub const ACTIVE: u32 = 0x351718;
pub const NAV: u32 = 0x0b0b0b;
pub type Button = Stateful<Div>;
pub type Cx<'a> = Context<'a, Launcher>;
pub use fluid_ui::{column as col, row};
pub fn grow() -> Div {
    div().flex_1().min_w_0()
}
pub fn line() -> Div {
    fluid_ui::separator(Axis::Vertical, LINE).h(px(20.))
}
pub fn label(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .truncate()
        .child(text.into())
}
pub fn meta(text: impl Into<SharedString>) -> Div {
    div()
        .text_color(rgb(MUTED))
        .text_size(px(12.))
        .line_height(px(18.))
        .truncate()
        .child(text.into())
}
pub fn icon(name: &str, n: f32) -> impl IntoElement {
    img(ImageSource::Resource(Resource::Embedded(
        format!("icons/{name}.png").into(),
    )))
    .size(px(n))
    .object_fit(ObjectFit::Contain)
    .flex_none()
}
pub fn source(s: Source, n: f32) -> Div {
    row()
        .gap(px(6.))
        .child(icons::source(s, n, false))
        .child(meta(s.label()))
}
pub fn game_source(g: &Game, n: f32) -> Div {
    let name = g
        .entry
        .data
        .platform
        .as_deref()
        .map(system_name)
        .unwrap_or(g.source().label());
    row()
        .gap(px(6.))
        .child(icons::game(g, n, false))
        .child(meta(name.to_owned()).min_w_0())
}
/// Match the printed face, shoulder and center buttons on the controller.
pub fn pad_key(key: &'static str) -> Div {
    let symbol = match key {
        "View" => Some("icons/pad-view.svg"),
        "Menu" => Some("icons/pad-menu.svg"),
        _ => None,
    };
    let face = key.len() == 1;
    row()
        .flex_none()
        .h(px(19.))
        .when(face, |d| d.w(px(19.)).rounded_full())
        .when(!face, |d| d.px(px(5.)).rounded(px(5.)))
        .justify_center()
        .bg(rgb(if face { MAIN } else { 0x232323 }))
        .when(!face, |d| d.border_1().border_color(rgb(0x595959)))
        .text_color(rgb(if face { 0x151515 } else { MAIN }))
        .text_size(px(11.))
        .line_height(px(15.))
        .font_weight(FontWeight::BOLD)
        .when_some(symbol, |d, path| d.child(fluid_ui::glyph(path, 16., MAIN)))
        .when(symbol.is_none(), |d| d.child(key))
}

pub fn heading(t: &str) -> Div {
    div()
        .font_weight(FontWeight::BOLD)
        .text_size(px(26.))
        .line_height(px(34.))
        .truncate()
        .child(t.to_owned())
}
pub fn top() -> Div {
    row()
        .flex_none()
        .h(px(94.))
        .px(px(22.))
        .border_b_1()
        .border_color(rgb(LINE))
        .gap(px(12.))
}
pub fn bottom() -> Div {
    row()
        .h(fluid_ui::FOOTER_HEIGHT)
        .flex_none()
        .bg(rgb(NAV))
        .border_t_1()
        .border_color(rgb(LINE))
        .px(px(22.))
        .gap(px(12.))
}
pub fn check(on: bool) -> Div {
    row()
        .size(px(16.))
        .rounded(px(4.))
        .flex_none()
        .justify_center()
        .border_1()
        .border_color(rgb(if on { RED } else { 0x666666 }))
        .when(on, |d| d.bg(rgb(RED)).child(icon("check", 13.)))
}
pub fn toggle(on: bool) -> Div {
    fluid_ui::switch_track(
        on,
        fluid_ui::SwitchColors {
            accent: RED,
            accent_hover: 0xec232d,
            on_accent: 0xffffff,
            muted: MUTED,
            control: 0x191919,
            text: MAIN,
        },
    )
}

struct Tip(String);
impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(0x242424))
            .border_1()
            .border_color(rgb(LINE))
            .rounded(px(5.))
            .px(px(9.))
            .py(px(5.))
            .text_color(rgb(MAIN))
            .text_size(px(12.))
            .child(self.0.clone())
    }
}
#[track_caller]
pub fn hit(name: impl Into<String>, cmd: Cmd, cx: &Cx) -> Button {
    let name = name.into();
    let location = std::panic::Location::caller();
    let key = format!("{}:{}:{cmd:?}:{name}", location.file(), location.line());
    let tab = !matches!(
        cmd,
        Cmd::Select(_) | Cmd::Toggle(_) | Cmd::Mark(_) | Cmd::SearchKey(search_pad::Key::Letter(_))
    ) && !name.starts_with("Quick launch ");
    let element = row()
        .id(SharedString::from(key.clone()))
        .cursor_pointer()
        .flex_none()
        .rounded(px(5.));
    element
        .when(tab, |d| {
            let controls = cx.global::<Controls>();
            let focus = controls.register(&key, &name, &cmd, cx);
            let editor = matches!(cmd, Cmd::Pick(_) | Cmd::Gpu | Cmd::Review | Cmd::ResetCover);
            controls.reveal(d.track_focus(&focus), &focus, editor)
        })
        .tooltip(move |_, cx| cx.new(|_| Tip(name.clone())).into())
        .focus(|s| s.border_1().border_color(rgb(ACCENT)))
        .on_click(cx.listener(move |app, event: &ClickEvent, w, cx| {
            cx.stop_propagation();
            app.input_mode = match event {
                ClickEvent::Keyboard(_) => controller::InputMode::Keyboard,
                ClickEvent::Mouse(_) => controller::InputMode::Pointer,
            };
            app.dispatch(cmd.clone(), w, cx)
        }))
}
#[track_caller]
pub fn button(text: impl Into<String>, cmd: Cmd, red: bool, cx: &Cx) -> Button {
    let text = text.into();
    hit(text.clone(), cmd, cx)
        .justify_center()
        .px(px(16.))
        .h(px(34.))
        .bg(rgb(if red { RED } else { 0x242424 }))
        .hover(move |s| s.bg(rgb(if red { 0xec232d } else { 0x333333 })))
        .child(label(text))
}
#[track_caller]
pub fn link(text: impl Into<String>, cmd: Cmd, cx: &Cx) -> Button {
    let text = text.into();
    hit(text.clone(), cmd, cx)
        .text_color(rgb(ACCENT))
        .h(px(30.))
        .gap(px(8.))
        .hover(|s| s.text_color(rgb(MAIN)))
        .child(text)
}
#[track_caller]
pub fn tool(name: &str, asset: &str, n: f32, cmd: Cmd, cx: &Cx) -> Button {
    hit(name, cmd, cx)
        .size(px(32.))
        .justify_center()
        .hover(|s| s.bg(rgb(0x282828)))
        .child(icon(asset, n))
}
pub fn elapsed(g: &Game) -> String {
    let Some(t) = g.last_played else {
        return if g.seconds == Some(0) {
            "Never played".into()
        } else {
            String::new()
        };
    };
    let seconds = (now() - t).max(0);
    let (n, unit) = match seconds {
        0..60 => return "Just now".into(),
        60..3600 => return format!("{} min ago", seconds / 60),
        3600..86400 => (seconds / 3600, "hour"),
        86400..172800 => return "Yesterday".into(),
        172800..604800 => (seconds / 86400, "day"),
        604800..1209600 if seconds / 86400 > 7 => (seconds / 86400, "day"),
        604800..2592000 => (seconds / 604800, "week"),
        _ => (seconds / 2592000, "month"),
    };
    format!("{n} {unit}{} ago", if n > 1 { "s" } else { "" })
}
fn duration(g: &Game) -> String {
    match g.seconds {
        Some(n) if n >= 3600 => format!("{}h {}m", n / 3600, (n / 60) % 60),
        Some(n) if n > 0 => format!("{}m", n / 60),
        _ => String::new(),
    }
}
pub fn system_name(name: &str) -> &str {
    let short = name
        .strip_prefix("Nintendo - ")
        .or_else(|| name.strip_prefix("Sony - "))
        .unwrap_or(name);
    match short {
        "Super Nintendo Entertainment System" => "Super Nintendo",
        "Nintendo Entertainment System" => "NES",
        _ => short,
    }
}
fn caption(scope: &Scope, snap: &Snapshot) -> String {
    match scope {
        Scope::All => "All Games",
        Scope::Favorites => "Favorites",
        Scope::Hidden => "Hidden",
        Scope::Playlist(id) => snap.playlist(id).map_or("Playlist", |p| p.name.as_str()),
        Scope::Source(s) => s.label(),
        Scope::Platform(name) => system_name(name),
    }
    .to_owned()
}

#[derive(Clone)]
struct Move {
    playlist: Id,
    from: usize,
    game: Id,
    rev: u64,
    title: String,
}
impl Render for Move {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        row()
            .px(px(14.))
            .h(px(42.))
            .gap(px(10.))
            .rounded(px(6.))
            .border_1()
            .border_color(rgb(ACCENT))
            .bg(rgb(ACTIVE))
            .text_color(rgb(MAIN))
            .child(icon("grip", 16.))
            .child(label(self.title.clone()))
    }
}

impl Launcher {
    pub fn mosaic(&self, p: &Playlist) -> Div {
        let games = p
            .games
            .iter()
            .filter_map(|id| self.snap.game(id))
            .filter(|g| !g.prefs.hidden)
            .take(4);
        row()
            .flex_wrap()
            .size(px(24.))
            .flex_none()
            .bg(rgb(0x252525))
            .rounded(px(4.))
            .overflow_hidden()
            .children(games.map(|g| self.gallery.cover(g, 12., 12.)))
    }
    fn nav(&self, scope: Scope, cx: &Cx) -> Button {
        let active = self.import.is_none()
            && (self.view.scope == scope
                || (self.rail
                    && scope == Scope::Source(Source::RetroArch)
                    && matches!(self.view.scope, Scope::Platform(_))));
        let name = caption(&scope, &self.snap);
        let mark = match &scope {
            Scope::Playlist(id) => self
                .mosaic(self.snap.playlist(id).unwrap())
                .into_any_element(),
            _ => icons::scope(&scope, if self.rail { 17. } else { 16. }, active).into_any_element(),
        };
        let count = self.snap.count(&scope);
        let action = if (self.rail || self.drawer)
            && scope == Scope::Source(Source::RetroArch)
            && !self.snap.platforms().is_empty()
        {
            Cmd::Systems
        } else {
            Cmd::Scope(scope)
        };
        hit(name.clone(), action, cx)
            .gap(px(if self.rail { 0. } else { 12. }))
            .when(active, |d| d.bg(rgb(ACTIVE)))
            .hover(move |d| d.bg(rgb(if active { 0x462022 } else { 0x1c1c1c })))
            .when(self.rail, |d| d.size(px(40.)).justify_center())
            .when(!self.rail, |d| d.w_full().h(px(42.)).px(px(12.)))
            .child(mark)
            .when(!self.rail, |d| {
                d.child(div().flex_1().truncate().child(name))
                    .child(meta(count.to_string()).when(active, |d| d.text_color(rgb(0xf0b2b2))))
            })
    }
    pub fn visible_sources(&self) -> impl Iterator<Item = Source> + '_ {
        Source::SCANNABLE
            .into_iter()
            .chain([
                Source::Desktop,
                Source::Flatpak,
                Source::Manual,
                Source::Legacy,
            ])
            .filter(|&s| self.snap.count(&Scope::Source(s)) > 0)
    }
    fn sidebar(&self, cx: &Cx) -> Div {
        let rail = self.rail;
        let mut nav = col()
            .flex_1()
            .min_h_0()
            .id("navigation")
            .overflow_y_scroll()
            .px(px(if rail { 12. } else { 8. }))
            .when(rail, |d| d.items_center().gap(px(4.)));
        let section = |name: &str, action: Option<Cmd>| {
            row()
                .flex_none()
                .mt(px(19.))
                .h(px(38.))
                .pl(px(12.))
                .pr(px(5.))
                .child(meta(name.to_owned()).font_weight(FontWeight::SEMIBOLD))
                .child(grow())
                .when_some(action, |d, cmd| {
                    d.child(tool(&format!("Add to {name}"), "navplus", 18., cmd, cx))
                })
        };
        let empty_action = |title: &'static str, detail: &'static str, asset: &str, cmd| {
            hit(title, cmd, cx)
                .w_full()
                .h(px(60.))
                .px_3()
                .gap_3()
                .rounded(fluid_ui::CONTROL_RADIUS)
                .bg(rgb(0x151515))
                .border_1()
                .border_color(rgb(0x2a2a2a))
                .hover(|s| s.bg(rgb(0x202020)))
                .child(icon(asset, fluid_ui::GLYPH.into()))
                .child(
                    col()
                        .flex_1()
                        .gap(px(2.))
                        .child(label(title))
                        .child(meta(detail)),
                )
        };
        if !rail {
            nav = nav.child(
                row()
                    .flex_none()
                    .h(px(37.))
                    .pl(px(12.))
                    .child(meta("Library").font_weight(FontWeight::SEMIBOLD)),
            )
        }
        nav = nav.children(
            [Scope::All, Scope::Favorites, Scope::Hidden]
                .into_iter()
                .map(|scope| self.nav(scope, cx)),
        );
        if rail {
            nav = nav
                .child(
                    hit("Browse playlists", Cmd::Playlists, cx)
                        .size(px(40.))
                        .justify_center()
                        .hover(|s| s.bg(rgb(0x282828)))
                        .child(icons::scope(
                            &Scope::Playlist(String::new()),
                            18.,
                            self.playlist().is_some(),
                        )),
                )
                .child(
                    div()
                        .flex_none()
                        .my(px(9.))
                        .w(px(32.))
                        .h(px(1.))
                        .bg(rgb(LINE)),
                )
        } else {
            let count = self.snap.playlists.len();
            nav = nav.child(section("Playlists", (count > 0).then_some(Cmd::New(false))));
            if count == 0 {
                nav = nav.child(empty_action(
                    "New Playlist",
                    "Group games across sources",
                    "navplus",
                    Cmd::New(false),
                ));
            } else {
                let height = (count as f32 * 42.).min((self.height * 0.45).max(126.));
                nav = nav.child(
                    div().h(px(height)).flex_none().child(
                        uniform_list(
                            "nav-playlists",
                            count,
                            cx.processor(|app, range: std::ops::Range<usize>, _, cx| {
                                range
                                    .map(|i| {
                                        app.nav(
                                            Scope::Playlist(app.snap.playlists[i].id.clone()),
                                            cx,
                                        )
                                    })
                                    .collect()
                            }),
                        )
                        .size_full(),
                    ),
                )
            }
        }
        let mut sources = self.visible_sources().peekable();
        if !rail {
            let empty = sources.peek().is_none();
            let has_games = !self.snap.games.is_empty();
            nav = nav.child(section("Sources", has_games.then_some(Cmd::Import)));
            if empty {
                nav = nav.child(if has_games {
                    empty_action(
                        "View Hidden Games",
                        "Restore games to see sources",
                        "hidden",
                        Cmd::Scope(Scope::Hidden),
                    )
                } else {
                    empty_action(
                        "Import Games",
                        "Find installed games",
                        "download",
                        Cmd::Import,
                    )
                });
            }
        }
        for s in sources {
            nav = nav.child(self.nav(Scope::Source(s), cx));
            if !rail
                && s == Source::RetroArch
                && matches!(
                    &self.view.scope,
                    Scope::Source(Source::RetroArch) | Scope::Platform(_)
                )
            {
                for name in self.snap.platforms().keys() {
                    nav = nav.child(
                        self.nav(Scope::Platform(name.clone()), cx)
                            .h(px(34.))
                            .pl(px(28.)),
                    );
                }
            }
        }
        let utilities = || {
            [
                ("Rescan sources", "refresh", Cmd::Import),
                ("Keyboard shortcuts", "keyboard", Cmd::Help),
                ("Settings", "settings", Cmd::Settings),
            ]
            .map(|(title, asset, cmd)| {
                let item = if self.using_pad() && matches!(cmd, Cmd::Help) {
                    hit("Controller shortcuts", cmd, cx)
                        .justify_center()
                        .hover(|s| s.bg(rgb(0x282828)))
                        .child(fluid_ui::glyph("icons/controller.svg", 17., MAIN))
                } else {
                    tool(title, asset, fluid_ui::GLYPH.into(), cmd, cx)
                };
                item.size(fluid_ui::CONTROL)
                    .rounded(fluid_ui::CONTROL_RADIUS)
            })
        };
        if rail {
            nav = nav
                .child(tool("Import Games", "plus", 18., Cmd::Import, cx).size(px(40.)))
                .child(grow())
                .children(utilities().map(|b| b.size(px(38.))))
                .child(div().h(px(10.)).flex_none())
        }
        col()
            .h_full()
            .w(px(if self.drawer {
                sidebar::DEFAULT_WIDTH
            } else {
                self.sidebar_space()
            }))
            .flex_none()
            .bg(rgb(NAV))
            .child(
                row()
                    .h(px(if rail { 80. } else { 69. }))
                    .flex_none()
                    .gap(px(12.))
                    .px(px(20.))
                    .child(icon("brand", 25.))
                    .when(!rail, |d| {
                        d.child(
                            label("Cartridges")
                                .text_size(px(18.))
                                .line_height(px(25.))
                                .font_weight(FontWeight::BOLD),
                        )
                    }),
            )
            .child(nav)
            .child(
                fluid_ui::sidebar_footer(LINE)
                    .when(rail, |d| d.justify_center())
                    .child(
                        tool(
                            if rail {
                                "Expand sidebar"
                            } else {
                                "Collapse sidebar"
                            },
                            if rail { "open" } else { "close" },
                            fluid_ui::GLYPH.into(),
                            Cmd::Sidebar,
                            cx,
                        )
                        .size(fluid_ui::SIDEBAR_TOGGLE)
                        .rounded(fluid_ui::CONTROL_RADIUS)
                        .bg(rgb(0x161616))
                        .border_1()
                        .border_color(rgb(LINE)),
                    )
                    .when(!rail, |d| d.child(grow()).children(utilities())),
            )
            .child(
                div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(px(1.))
                    .bg(rgb(LINE)),
            )
            .relative()
    }
    fn toolbar(&self, w: &Window, cx: &Cx) -> Div {
        let width = self.content_width();
        let compact = width < 930.;
        let narrow = width < 756.;
        let editing = matches!(self.panel, Panel::ControllerSearch { .. });
        let count = self.ids.len();
        let text = if !self.view.query.is_empty() {
            let noun = if count == 1 { "result" } else { "results" };
            format!("{count} {noun} for “{}”", self.view.query)
        } else if self.playlist().is_some() {
            format!("Playlist  ·  {count} games")
        } else if count == 1 {
            "1 game".to_owned()
        } else {
            format!("{count} games")
        };
        let mobile = self.mobile();
        let mut bar = top()
            .when(width < 620., |d| d.gap(px(8.)))
            .when(mobile, |d| {
                d.h(px(60.))
                    .px_0()
                    .child(tool("Expand sidebar", "open", 18., Cmd::Sidebar, cx).bg(rgb(0x191919)))
            })
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(5.))
                    .child(
                        heading(&caption(&self.view.scope, &self.snap))
                            .when(width < 620., |d| d.text_size(px(19.)).line_height(px(23.))),
                    )
                    .child(
                        row()
                            .gap(px(6.))
                            .when(self.using_pad(), |d| {
                                d.child(pad_key("LB")).child(pad_key("RB"))
                            })
                            .child(meta(text)),
                    ),
            );
        // Give the trigger prompts a stable combined width with the sort
        // button when switching between pointer and gamepad input.
        let search_width = if narrow {
            170.
        } else if compact {
            200.
        } else {
            242.
        };
        let show_trigger = self.using_pad() && self.playlist().is_none();
        let search = row()
            .id("search")
            .w(px(search_width - if show_trigger { 32. } else { 0. }))
            .h(px(34.))
            .flex_none()
            .when(mobile, |d| d.flex_1().min_w_0())
            .bg(rgb(0x121212))
            .rounded(px(5.))
            .border_1()
            .border_color(rgb(LINE))
            .when(
                !editing && self.inputs[0].focus_handle(cx).is_focused(w),
                |d| d.border_color(rgb(ACCENT)),
            )
            .px(px(9.))
            .gap(px(9.))
            .cursor_text()
            .when(
                !show_trigger || !narrow || mobile || editing || !self.view.query.is_empty(),
                |d| d.child(icon("search", 16.)),
            )
            .when_else(
                editing,
                |d| {
                    d.child(
                        meta(if self.view.query.is_empty() {
                            "Search games".to_string()
                        } else {
                            self.view.query.clone()
                        })
                        .flex_1(),
                    )
                },
                |d| d.child(self.inputs[0].clone()),
            )
            .on_click(cx.listener(|app, _, w, cx| app.input_focus(0, w, cx)))
            .when(self.using_pad() && !editing, |d| d.child(pad_key("LT")))
            .when(
                self.view.query.is_empty() && !compact && !self.using_pad(),
                |d| {
                    d.child(
                        meta("Ctrl K")
                            .text_size(px(10.))
                            .border_1()
                            .border_color(rgb(LINE))
                            .px(px(6.))
                            .rounded(px(4.)),
                    )
                },
            )
            .when(
                !self.view.query.is_empty() && !editing && !self.using_pad(),
                |d| d.child(tool("Clear Search", "x", 14., Cmd::Clear, cx).size(px(20.))),
            );
        let stack = |header: Div, controls: Div| {
            col()
                .flex_none()
                .px(px(16.))
                .pb(px(12.))
                .border_b_1()
                .border_color(rgb(LINE))
                .child(header.border_b_0())
                .child(controls)
        };
        if self.playlist().is_some() {
            let edit = hit("Edit Games", Cmd::EditGames, cx)
                .gap(px(8.))
                .h(px(34.))
                .px(px(12.))
                .bg(rgb(0x232323))
                .hover(|s| s.bg(rgb(LINE)))
                .child(icon("editgames", 15.))
                .child(label("Edit Games"));
            if mobile {
                return stack(bar.child(edit), row().child(search));
            }
            if !self.view.query.is_empty()
                || self.inputs[0].focus_handle(cx).is_focused(w)
                || compact
                || self.using_pad()
            {
                bar = bar.child(search)
            } else {
                bar = bar.child(icon("grip", 16.)).child(meta("Drag to reorder"))
            }
            return bar.child(line()).child(edit);
        }
        let sort = self.sort_button(narrow, cx);
        let views = row()
            .h(px(34.))
            .gap(px(2.))
            .border_1()
            .border_color(rgb(LINE))
            .rounded(px(5.))
            .bg(rgb(NAV))
            .px(px(3.))
            .child(
                tool(
                    "Grid view",
                    if self.view.list { "grid-off" } else { "grid" },
                    16.,
                    Cmd::List(false),
                    cx,
                )
                .w(px(30.))
                .h(px(28.))
                .when(!self.view.list, |d| d.bg(rgb(ACTIVE))),
            )
            .child(
                tool(
                    "List view",
                    if self.view.list { "list-on" } else { "list" },
                    16.,
                    Cmd::List(true),
                    cx,
                )
                .w(px(30.))
                .h(px(28.))
                .when(self.view.list, |d| d.bg(rgb(ACTIVE))),
            );
        let add = hit("Add Game", Cmd::Add, cx)
            .h(px(34.))
            .px(px(10.))
            .gap(px(7.))
            .bg(rgb(0x232323))
            .hover(|d| d.bg(rgb(LINE)))
            .child(icon("add", 18.))
            .when(!compact, |d| d.child(label("Add Game")));
        if mobile {
            return stack(
                bar.child(views).child(add),
                row().gap(px(8.)).child(search).child(sort),
            );
        }
        bar.child(search)
            .child(sort)
            .child(views)
            .child(line())
            .child(add)
    }
    fn play_button(&self, g: &Game, overlay: bool, cx: &Cx) -> Button {
        let busy = self.busy(&g.id);
        let running = self.coordinator.running(&g.id);
        let text = if busy {
            "Starting…"
        } else if running {
            "Running"
        } else {
            "Play"
        };
        hit(
            format!(
                "{}{text} {}",
                if overlay { "Quick launch " } else { "" },
                g.title()
            ),
            Cmd::Play(g.id.clone()),
            cx,
        )
        .justify_center()
        .gap(px(8.))
        .w(px(if overlay {
            88.
        } else if self.mobile() {
            82.
        } else {
            112.
        }))
        .h(px(if overlay { 36. } else { 34. }))
        .bg(rgb(if busy || running { ACTIVE } else { RED }))
        .hover(|d| d.bg(rgb(0xe6222b)))
        .when(!running && !busy, |d| {
            if self.using_pad() {
                d.child(pad_key("A"))
            } else {
                d.child(icon("play", 14.))
            }
        })
        .child(label(text))
        .when(
            !self.using_pad() && !overlay && !self.mobile() && !busy && !running,
            |d| d.child(icon("enter", 13.)),
        )
    }
    // Steam's Gamepad desktop layout maps the left pad click to right-click.
    // Resolve the game under the pointer, independent of the previous selection.
    fn game_hit(&self, name: String, game: &Game, cx: &Cx) -> Button {
        let id = game.id.clone();
        hit(name, Cmd::Select(id.clone()), cx)
            .tab_stop(false)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |app, _, w, cx| {
                    cx.stop_propagation();
                    if !app.panel.visible()
                        && !app.drawer
                        && !cx.has_active_drag()
                        && app.ids.contains(&id)
                    {
                        app.input_mode = controller::InputMode::Pointer;
                        app.dispatch(Cmd::Select(id.clone()), w, cx);
                        app.dispatch(Cmd::More, w, cx);
                    }
                }),
            )
    }
    fn tile(&self, g: &Game, cx: &Cx) -> Button {
        let selected = self.view.selected.as_ref() == Some(&g.id);
        let group = SharedString::from(g.id.clone());
        let pending = self.busy(&g.id) || self.coordinator.running(&g.id);
        let cover = div()
            .relative()
            .group(group.clone())
            .w(px(150.))
            .h(px(225.))
            .flex_none()
            .when(selected, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(-4.))
                        .left(px(-4.))
                        .w(px(158.))
                        .h(px(233.))
                        .rounded(px(10.))
                        .border_2()
                        .border_color(rgb(ACCENT)),
                )
            })
            .child(self.gallery.cover(g, 150., 225.))
            .child(
                row()
                    .absolute()
                    .inset_0()
                    .justify_center()
                    .rounded(px(6.))
                    .bg(rgba(0x00000070))
                    .when(!pending, |d| {
                        d.invisible()
                            .when(!self.using_pad(), |d| d.group_hover(group, |s| s.visible()))
                    })
                    .child(self.play_button(g, true, cx).tab_stop(false)),
            );
        let mut title = row()
            .h(px(18.))
            .w_full()
            .gap(px(7.))
            .child(icons::game(g, 13., false))
            .child(label(g.title().to_owned()).flex_1().min_w_0());
        if g.prefs.favorite {
            title = title.child(icon("favorite", 13.))
        }
        self.game_hit(format!("{} · {}", g.title(), g.source().label()), g, cx)
            .flex_col()
            .w(px(150.))
            .h(px(251.))
            .gap(px(8.))
            .child(cover)
            .child(title)
    }
    fn selection_detail(&self, game: &Game) -> String {
        if !self.status.is_empty() {
            return self.status.clone();
        }
        let last = elapsed(game);
        let time = duration(game);
        if time.is_empty() || (!last.is_empty() && self.width < 980.) {
            last
        } else if last.is_empty() {
            format!("{time} played")
        } else {
            format!("{last}  ·  {time} played")
        }
    }
    // Only the actions change when the input device changes. Keep the game
    // and its history anchored to the same two lines, even on narrow screens.
    fn selection_summary(&self) -> Div {
        let summary = col().flex_1().gap(px(2.));
        let Some(game) = self.selected() else {
            return if !self.status.is_empty() {
                summary.child(meta(self.status.clone()))
            } else if self.using_pad() && self.content_width() >= 520. {
                summary.child(meta("Use LB and RB to browse the library"))
            } else {
                summary
            };
        };
        let detail = self.selection_detail(game);
        summary
            .child(label(game.title().to_owned()).text_size(px(14.)))
            .when(!detail.is_empty(), |d| d.child(meta(detail)))
    }
    fn compact_actions(&self, mut bar: Div, g: &Game, cx: &Cx) -> Div {
        let undo = if self.removed.is_some() {
            Some(Cmd::UndoRemove)
        } else if self.db.can_undo() {
            Some(Cmd::Undo)
        } else {
            None
        };
        if let Some(command) = undo {
            bar = bar.child(link("Undo", command, cx));
        } else if g.prefs.hidden {
            bar = bar.child(link("Restore", Cmd::Hidden, cx));
        } else {
            bar = bar
                .child(tool(
                    "Toggle favorite",
                    if g.prefs.favorite {
                        "barheart"
                    } else {
                        "emptyheart"
                    },
                    16.,
                    Cmd::Favorite,
                    cx,
                ))
                .child(tool(
                    "Add to Playlist",
                    "addlist",
                    18.,
                    Cmd::Memberships,
                    cx,
                ));
        }
        bar.child(tool("More actions", "more", 18., Cmd::More, cx))
            .child(self.play_button(g, false, cx))
    }
    fn controller_actions(&self, bar: Div, cx: &Cx) -> Div {
        let width = self.content_width();
        let small = width < 520.;
        let hint = |key, name: &'static str, cmd| {
            hit(name, cmd, cx)
                .h(px(34.))
                .gap(px(7.))
                .px(px(4.))
                .hover(|s| s.bg(rgb(0x272727)))
                .child(pad_key(key))
        };
        let mut bar = bar.gap(px(if small { 4. } else { 12. }));
        if width >= 780. || self.selected().is_none() {
            bar =
                bar.child(hint("View", "Controller shortcuts", Cmd::Help).child(label("Controls")));
        }
        if width >= 910. || self.selected().is_none() {
            bar = bar.child(hint("Menu", "Settings", Cmd::Settings).child(label("Settings")));
        }
        if let Some(g) = self.selected() {
            let favorite = if g.prefs.favorite {
                "Unfavorite"
            } else {
                "Favorite"
            };
            bar = bar
                .child(
                    hint("X", favorite, Cmd::Favorite)
                        .when(!small, |d| d.child(label(favorite)))
                        .when(small, |d| {
                            d.child(icon(
                                if g.prefs.favorite {
                                    "barheart"
                                } else {
                                    "emptyheart"
                                },
                                15.,
                            ))
                        }),
                )
                .child(
                    hint("Y", "More actions", Cmd::More)
                        .when(!small, |d| d.child(label("More")))
                        .when(small, |d| d.child(icon("more", 16.))),
                )
                .child(self.play_button(g, false, cx));
        }
        bar
    }
    fn action_bar(&self, cx: &Cx) -> Div {
        let mut bar = bottom()
            .gap(px(16.))
            .when(self.mobile(), |d| d.px(px(12.)).gap(px(6.)))
            .child(self.selection_summary());
        if self.using_pad() {
            return self.controller_actions(bar, cx);
        }
        if self.mobile()
            && let Some(g) = self.selected()
        {
            return self.compact_actions(bar, g, cx);
        }
        let wide = self.width >= 980.;
        if self.removed.is_some() {
            bar = bar.child(link("Undo", Cmd::UndoRemove, cx))
        } else if self.db.can_undo() {
            bar = bar
                .when(wide, |d| d.child(icon("success", 15.)))
                .child(link(
                    if wide { "Undo import" } else { "Undo" },
                    Cmd::Undo,
                    cx,
                ))
        }
        if let Some(g) = self.selected() {
            if self.width >= 1250.
                && self.status.is_empty()
                && self.removed.is_none()
                && !self.db.can_undo()
                && let Some(activity) = self.activity()
            {
                bar = bar
                    .child(self.friends_control(g, activity, cx))
                    .child(line().h(px(16.)));
            }
            if g.prefs.hidden {
                bar = bar.child(link("Restore", Cmd::Hidden, cx))
            }
            bar = bar
                .child(
                    row()
                        .flex_none()
                        .gap(px(3.))
                        .child(tool(
                            "Toggle favorite",
                            if g.prefs.favorite {
                                "barheart"
                            } else {
                                "emptyheart"
                            },
                            16.,
                            Cmd::Favorite,
                            cx,
                        ))
                        .when(!g.prefs.hidden, |d| {
                            d.child(tool(
                                "Add to Playlist",
                                "addlist",
                                18.,
                                Cmd::Memberships,
                                cx,
                            ))
                        })
                        .when(wide, |d| {
                            d.child(tool("Edit Game", "edit", 16., Cmd::Edit, cx))
                        })
                        .child(tool("More actions", "more", 18., Cmd::More, cx)),
                )
                .child(line())
                .child(self.play_button(g, false, cx));
        } else if self.playlist().is_some() {
            bar = bar.child(button("Manage Playlist", Cmd::More, false, cx))
        }
        bar
    }
    fn list_row(&self, i: usize, g: &Game, cx: &Cx) -> Button {
        let selected = self.view.selected.as_ref() == Some(&g.id);
        let p = self.playlist();
        let width = self.content_width();
        let short = width < 720. || (p.is_none() && self.width >= 1020. && width < 880.);
        let game = g.id.clone();
        let base = self
            .game_hit(
                format!("{} · {} · {i}", g.title(), g.source().label()),
                g,
                cx,
            )
            .gap(px(if short { 8. } else { 12. }))
            .h(px(if p.is_some() { 74. } else { 48. }))
            .w_full()
            .pl(px(10.))
            .pr(px(16.))
            .when(selected, |d| d.bg(rgb(ACTIVE)))
            .hover(move |s| s.bg(rgb(if selected { 0x411e20 } else { 0x161616 })));
        let name = row()
            .gap(px(8.))
            .min_w_0()
            .flex_1()
            .child(label(g.title().to_owned()).min_w_0())
            .when(g.prefs.favorite, |d| d.child(icon("favorite", 12.)));
        let name = if short {
            col()
                .flex_1()
                .gap(px(1.))
                .child(name.flex_none())
                .child(game_source(g, 12.))
        } else {
            name
        };
        if let Some(p) = p {
            let grab = Move {
                playlist: p.id.clone(),
                from: i,
                game: game.clone(),
                rev: p.revision,
                title: g.title().into(),
            };
            let grip = row()
                .id(("grip", i))
                .cursor_move()
                .justify_center()
                .w(px(24.))
                .h_full()
                .child(icon("grip", 16.))
                .on_drag(grab, |info, _, _, cx| cx.new(|_| info.clone()));
            base.child(grip)
                .child(self.gallery.cover(g, 36., 54.))
                .child(name)
                .when(!short, |d| {
                    d.child(game_source(g, 14.).w(relative(0.155)))
                        .child(meta(elapsed(g)).w(relative(0.145)))
                        .child(meta(duration(g)).w(relative(0.18)))
                })
                .child(tool(
                    &format!("Play {} ({i})", g.title()),
                    "rowplay",
                    14.,
                    Cmd::Play(game.clone()),
                    cx,
                ))
                .child(tool(
                    &format!("Remove {} ({i})", g.title()),
                    "minus",
                    16.,
                    Cmd::Remove(game),
                    cx,
                ))
                .drag_over::<Move>(move |s, info, _, _| {
                    if info.from < i {
                        s.border_b_2().border_color(rgb(ACCENT))
                    } else {
                        s.border_t_2().border_color(rgb(ACCENT))
                    }
                })
                .on_drop(cx.listener(move |app, info: &Move, w, cx| {
                    if app.playlist().is_none_or(|p| p.id != info.playlist) {
                        return;
                    }
                    if let Err(e) = app.move_game(&info.game, info.rev, i, cx) {
                        app.error = e.to_string();
                        let _ = app.reload();
                    }
                    w.focus(&app.focus);
                    cx.notify()
                }))
        } else {
            base.child(self.gallery.cover(g, 24., 36.))
                .child(name)
                .when(!short, |d| d.child(game_source(g, 13.).w(px(110.))))
                .child(
                    meta(elapsed(g))
                        .w(px(if short { 92. } else { 108. }))
                        .text_right(),
                )
        }
    }
    pub fn details(&self, g: &Game, width: f32, cx: &Cx) -> Button {
        let target = g.target();
        let values = [
            ("Source", g.source().label().to_owned()),
            ("Command", workflow::command(target)),
            ("Working directory", workflow::cwd(target)),
        ];
        let mut info = col()
            .flex_none()
            .border_1()
            .border_color(rgb(LINE))
            .bg(rgb(0x121212))
            .rounded(px(8.));
        for (i, (k, v)) in values.into_iter().enumerate() {
            info = info.child(
                row()
                    .h(px(46.))
                    .px(px(14.))
                    .gap(px(10.))
                    .when(i > 0, |d| d.border_t_1().border_color(rgb(LINE)))
                    .child(k)
                    .child(grow())
                    .when(i == 0, |d| d.child(icons::source(g.source(), 16., false)))
                    .child(
                        meta(if v.is_empty() { "Default".into() } else { v })
                            .text_color(rgb(MAIN))
                            .max_w(px(width - 214.)),
                    ),
            )
        }
        if matches!(target, Target::Manual { .. }) {
            info = info.child(
                row()
                    .h(px(46.))
                    .px(px(14.))
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .child("Use dedicated GPU")
                    .child(grow())
                    .child(toggle(g.prefs.gpu)),
            )
        }
        let mut banner_game = g.clone();
        if let Some(path) = self
            .fixture
            .as_deref()
            .and_then(|root| fixture::banner(root, g))
        {
            banner_game.entry.data.cover = Some(path)
        }
        col()
            .id("details")
            .overflow_y_scroll()
            .flex_none()
            .w(px(width))
            .h_full()
            .bg(rgb(NAV))
            .border_l_1()
            .border_color(rgb(LINE))
            .child(
                self.gallery
                    .cover(&banner_game, width - 1., 160.)
                    .rounded_none(),
            )
            .child(
                col()
                    .flex_1()
                    .p(px(22.))
                    .gap(px(8.))
                    .child(
                        div()
                            .w_full()
                            .flex_none()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(24.))
                            .line_height(px(32.))
                            .child(g.title().to_owned()),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex_none()
                            .text_color(rgb(MUTED))
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .child(
                                [
                                    g.developer().to_string(),
                                    g.entry
                                        .data
                                        .platform
                                        .as_deref()
                                        .map(system_name)
                                        .unwrap_or_default()
                                        .to_owned(),
                                    g.entry.data.year.map(|n| n.to_string()).unwrap_or_default(),
                                ]
                                .into_iter()
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                                .join("   ·   "),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(10.))
                            .line_height(px(21.))
                            .text_color(rgb(0xbebebe))
                            .child(g.entry.data.description.clone()),
                    )
                    .child(grow())
                    .child(
                        row()
                            .child(label("Launch settings").text_color(rgb(MUTED)))
                            .child(grow())
                            .child(tool("Edit launch settings", "edit", 16., Cmd::Edit, cx)),
                    )
                    .child(info),
            )
    }
    fn library(&self, cx: &Cx) -> Div {
        let playlist = self.playlist().is_some();
        if self.ids.is_empty() {
            let empty_title = |text: &'static str| {
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(22.))
                    .line_height(px(30.))
                    .child(text)
            };
            let mut empty = col().flex_1().justify_center().items_center().gap(px(16.));
            return if !self.view.query.is_empty() {
                empty.child(empty_title("No results")).child(
                    button("Clear Search", Cmd::Clear, false, cx)
                        .when(self.using_pad(), |d| d.gap(px(8.)).child(pad_key("A"))),
                )
            } else if playlist {
                empty.child(empty_title("No visible games")).child(
                    button("Edit Games", Cmd::EditGames, false, cx)
                        .when(self.using_pad(), |d| d.gap(px(8.)).child(pad_key("A"))),
                )
            } else {
                empty = empty.child(icon("brand", 38.)).child(empty_title(
                    if self.snap.games.is_empty() {
                        "Add your first game"
                    } else if self.view.scope == Scope::Favorites {
                        "No favorites yet"
                    } else if self.view.scope == Scope::Hidden {
                        "No hidden games"
                    } else {
                        "No games here"
                    },
                ));
                empty
                    .when(self.snap.games.is_empty() && self.gtk.is_some(), |d| {
                        d.child(button(
                            "Preview existing Cartridges library",
                            Cmd::CopyDetected,
                            false,
                            cx,
                        ))
                    })
                    .child(
                        row()
                            .gap(px(12.))
                            .child(button("Add Game", Cmd::Add, false, cx))
                            .child(
                                button("Import Games", Cmd::Import, true, cx)
                                    .when(self.using_pad() && self.view.scope == Scope::All, |d| {
                                        d.gap(px(8.)).child(pad_key("A"))
                                    }),
                            ),
                    )
            };
        }
        let list = playlist || self.view.list;
        let cols = if list { 1 } else { self.grid.columns };
        let count = self.ids.len().div_ceil(cols);
        // The grid keeps its 36 px row gap. Each end gets half that gap
        // from the row and the remaining 14 px from the viewport.
        let inset = if playlist {
            8.
        } else if list {
            13.
        } else {
            14.
        };
        let rows = uniform_list(
            if playlist {
                "playlist"
            } else if list {
                "list"
            } else {
                "grid"
            },
            count,
            cx.processor(move |app, range: std::ops::Range<usize>, _, cx| {
                for idx in range.start.saturating_sub(1) * cols
                    ..((range.end + 1) * cols).min(app.ids.len())
                {
                    if let Some(g) = app.snap.game(&app.ids[idx]) {
                        app.gallery.prefetch(g)
                    }
                }
                range
                    .filter_map(|idx| {
                        if list {
                            let g = app.snap.game(app.ids.get(idx)?)?;
                            Some(app.list_row(idx, g, cx).into_any_element())
                        } else {
                            let start = idx * cols;
                            let end = (start + cols).min(app.ids.len());
                            let grid = app.grid;
                            Some(
                                row()
                                    .h(px(287.))
                                    .py(px(18.))
                                    .px(px(grid.inset))
                                    .gap(px(grid.gap))
                                    .children(
                                        app.ids[start..end]
                                            .iter()
                                            .filter_map(|id| app.snap.game(id))
                                            .map(|g| app.tile(g, cx)),
                                    )
                                    .into_any_element(),
                            )
                        }
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(self.scroll.clone())
        .size_full();
        let details = !playlist && list && self.width >= 1020.;
        let detail_width = (self.content_width() * 0.483).min(565.);
        let mut area = col()
            .flex_1()
            .min_w_0()
            .h_full()
            .when(list, |d| d.px(px(if self.mobile() { 10. } else { 22. })));
        if playlist {
            area = area.child(
                row()
                    .flex_none()
                    .h(px(48.))
                    .pl(px(10.))
                    .pr(px(16.))
                    .gap(px(12.))
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .child(meta("Game").pl(px(34.)).flex_1())
                    .when(self.content_width() >= 720., |d| {
                        d.child(meta("Source").w(relative(0.155)))
                            .child(meta("Last played").w(relative(0.145)))
                            .child(meta("Playtime").w(relative(0.18)))
                    })
                    .child(div().w(px(76.))),
            );
        }
        let scroll = self.scroll.0.borrow().base_handle.clone();
        let indicator =
            fluid_ui::vertical_scrollbar("library-scrollbar", scroll, rgb(LINE), rgb(ACCENT));
        row()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(
                area.child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        // Keep the scrollbar hit area at full height.
                        .child(div().size_full().py(px(inset)).child(rows))
                        .child(indicator),
                ),
            )
            .when_some(self.selected().filter(|_| details), |d, g| {
                d.child(self.details(g, detail_width, cx))
            })
    }

    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Cx) {
        let s = &event.keystroke;
        let key = s.key.as_str();
        let ctrl = s.modifiers.control;
        let shift = s.modifiers.shift;
        if event.is_held && matches!(self.panel, Panel::Sort) && matches!(key, "enter" | "space") {
            cx.stop_propagation();
            return;
        }
        if self.sort_key(key, w, cx) {
            cx.stop_propagation();
            return;
        }
        if matches!(key, "escape" | "tab" | "enter") {
            cx.stop_propagation();
        }
        if key == "escape" {
            if self.sidebar_layout.focus.is_focused(w) {
                self.sidebar_layout.cancel();
                w.focus(&self.focus);
                cx.notify();
            } else if !cx.stop_active_drag(w) {
                self.dispatch(Cmd::Dismiss, w, cx)
            }
            return;
        }
        if matches!(self.panel, Panel::ControllerSearch { .. }) {
            if key == "enter" && !event.is_held && self.inputs[0].focus_handle(cx).is_focused(w) {
                self.finish_search(true, w, cx);
            } else if key == "tab" {
                self.focus_control(shift, w, cx);
            }
            return;
        }
        if key == "f1" && matches!(self.panel, Panel::Settings) {
            self.dispatch(Cmd::Help, w, cx);
            return;
        }
        if !self.panel.visible() && ctrl && key == "b" {
            self.dispatch(Cmd::Sidebar, w, cx);
            return;
        }
        if key == "tab" {
            self.focus_control(shift, w, cx);
            return;
        }
        if self.drawer {
            return;
        }
        let typing = self.inputs.iter().any(|t| t.focus_handle(cx).is_focused(w));
        if self.panel.visible() {
            if ctrl && key == "enter" {
                self.dispatch(Cmd::Save, w, cx);
                return;
            }
            if typing {
                if key == "down" && matches!(self.panel, Panel::Picker(_)) {
                    w.focus(&self.panel_focus);
                    self.announce_option(w);
                    cx.notify()
                }
                return;
            }
            if matches!(
                self.panel,
                Panel::Picker(_) | Panel::Memberships(_) | Panel::Rail
            ) {
                let columns = if matches!(self.panel, Panel::Picker(_)) {
                    self.picker_columns()
                } else {
                    1
                };
                if matches!(key, "space" | "enter")
                    && self.panel_focus.is_focused(w)
                    && let Some(cmd) = self.option_command()
                {
                    self.dispatch(cmd, w, cx);
                    return;
                }
                self.move_option(key, columns, self.choices.len(), w, cx);
            }
            return;
        }
        if self.import.is_some() {
            if ctrl && key == "enter" {
                self.dispatch(Cmd::Commit, w, cx);
                return;
            }
            if let Some(imp) = &self.import {
                if key == "space" && self.focus.is_focused(w) {
                    self.dispatch(Cmd::Mark(self.cursor), w, cx)
                } else {
                    self.move_option(key, self.import_columns(), imp.choices.len(), w, cx);
                }
            }
            return;
        }
        if ctrl && key == "k" {
            self.dispatch(Cmd::Search, w, cx);
            return;
        }
        if typing {
            if key == "enter" || key == "down" {
                w.focus(&self.focus);
                cx.notify()
            }
            return;
        }
        if ctrl {
            let cmd = match key {
                "i" => Cmd::Import,
                "n" if shift => Cmd::New(false),
                "n" => Cmd::Add,
                "e" => Cmd::Edit,
                "f" => Cmd::Favorite,
                "h" => Cmd::Hidden,
                "p" => Cmd::Memberships,
                "1" => Cmd::List(false),
                "2" => Cmd::List(true),
                "z" if self.removed.is_some() => Cmd::UndoRemove,
                "z" if self.db.can_undo() => Cmd::Undo,
                _ => return,
            };
            self.dispatch(cmd, w, cx);
            return;
        }
        if key == "f1" {
            self.dispatch(Cmd::Help, w, cx);
            return;
        }
        if key == "enter" && self.focus.is_focused(w) && !event.is_held {
            if let Some(game) = self.selected() {
                self.dispatch(Cmd::Play(game.id.clone()), w, cx)
            }
        } else {
            self.move_selection(key, s.modifiers.alt, w, cx);
        }
    }

    pub fn focus_control(&self, previous: bool, w: &mut Window, cx: &mut Cx) {
        if previous {
            w.focus_prev()
        } else {
            let entering = self.using_pad() && self.panel_focus.is_focused(w);
            w.focus_next();
            if entering
                && matches!(
                    cx.global::<Controls>().focused_command(w),
                    Some(Cmd::Dismiss)
                )
            {
                // B already closes the dialog. Start on its first action.
                w.focus_next();
            }
        }
        if self.panel.visible() && !self.panel_focus.contains_focused(w, cx) {
            w.focus(&self.panel_focus)
        }
        if self.drawer && !self.drawer_focus.contains_focused(w, cx) {
            w.focus(&self.drawer_focus);
        }
        if self.panel.visible() {
            cx.global::<Controls>().pending.replace(w.focused(cx));
        }
        self.announce_focus(w, cx);
        cx.notify();
    }

    pub fn option_command(&self) -> Option<Cmd> {
        let id = self.choices.get(self.cursor)?.clone();
        Some(if matches!(self.panel, Panel::Rail) {
            Cmd::Scope(Scope::Playlist(id))
        } else {
            Cmd::Toggle(id)
        })
    }

    pub fn move_option(
        &mut self,
        key: &str,
        columns: usize,
        len: usize,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if let Some(step) = delta(key, columns) {
            self.cursor = self
                .cursor
                .saturating_add_signed(step)
                .min(len.saturating_sub(1));
            self.picker_scroll
                .scroll_to_item(self.cursor / columns, ScrollStrategy::Center);
            w.focus(if self.panel.visible() {
                &self.panel_focus
            } else {
                &self.focus
            });
            self.announce_option(w);
            cx.notify();
        }
    }

    pub fn move_selection(&mut self, key: &str, reorder: bool, w: &mut Window, cx: &mut Cx) {
        if self.ids.is_empty() {
            return;
        }
        let i = self.position();
        let columns = if self.view.list || self.playlist().is_some() {
            1
        } else {
            self.grid.columns
        };
        if let Some(d) = delta(key, columns) {
            self.friends_open = None;
            let to = i.saturating_add_signed(d).min(self.ids.len() - 1);
            if reorder && let Some(p) = self.playlist() {
                if i != to
                    && let Err(e) = self.move_game(&self.ids[i].clone(), p.revision, to, cx)
                {
                    self.error = e.to_string();
                    let _ = self.reload();
                }
            } else {
                self.view.selected = Some(self.ids[to].clone());
                self.anchor = true;
            }
            w.focus(&self.focus);
            self.announce_selection(w);
            cx.notify()
        }
    }
}
fn delta(key: &str, columns: usize) -> Option<isize> {
    Some(match key {
        "left" => -1,
        "right" => 1,
        "up" => -(columns as isize),
        "down" => columns as isize,
        _ => return None,
    })
}
impl Render for Launcher {
    fn render(&mut self, w: &mut Window, cx: &mut Cx) -> impl IntoElement {
        cx.global::<Controls>().frame();
        self.gallery.frame();
        let bounds = w.viewport_size();
        let width = f32::from(bounds.width);
        let height = f32::from(bounds.height);
        if width != self.width {
            self.sidebar_layout.cancel();
        }
        self.width = width;
        if self.drawer && width >= 1080. {
            self.drawer = false;
            w.focus(&self.focus);
        }
        self.rail = !self.navigation().expanded();
        let resizable =
            !self.rail && !self.drawer && !self.panel.visible() && self.friends_open.is_none();
        if !resizable {
            self.sidebar_layout.cancel();
            if self.sidebar_layout.focus.is_focused(w) {
                w.focus(&self.focus);
            }
        }
        let grid = Grid::fit(self.content_width());
        if self.anchor || self.grid != grid || self.height != height {
            self.anchor = false;
            let cols = if self.view.list || self.playlist().is_some() {
                1
            } else {
                grid.columns
            };
            self.scroll
                .scroll_to_item(self.position() / cols, ScrollStrategy::Center);
        }
        self.grid = grid;
        self.height = height;
        let mut area = col().h_full().min_w_0().flex_1().overflow_hidden();
        if let Some(imp) = &self.import {
            area = area.child(self.import_view(imp, cx))
        } else {
            area = area
                .child(self.toolbar(w, cx))
                .child(self.library(cx))
                .child(self.action_bar(cx))
        }
        let mut root = row()
            .relative()
            .size_full()
            .bg(rgb(0))
            .font_family("Noto Sans")
            .text_size(px(13.))
            .line_height(px(18.))
            .text_color(rgb(MAIN))
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|app, _, _, cx| {
                if app.input_mode != controller::InputMode::Keyboard {
                    app.input_mode = controller::InputMode::Keyboard;
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(Self::key))
            .when(self.using_pad(), |d| d.child(self.watch_pointer(cx)))
            .when(!self.mobile(), |d| {
                if self.drawer {
                    d.child(div().w(px(64.)).flex_none())
                } else {
                    d.child(self.sidebar(cx))
                }
            })
            .child(area)
            .when(resizable, |root| {
                root.child(
                    self.sidebar_divider(cx)
                        .tooltip(|_, cx| cx.new(|_| Tip(sidebar::HINT.into())).into()),
                )
                .on_mouse_move(cx.listener(Self::move_sidebar))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::release_sidebar))
                .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release_sidebar))
                .when(self.sidebar_layout.resizing(), |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .cursor(CursorStyle::ResizeLeftRight),
                    )
                })
            });
        if self.drawer {
            root =
                root.child(
                    row()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(rgba(0x000000a0))
                        .id("compact-navigation")
                        .track_focus(&self.drawer_focus)
                        .child(self.sidebar(cx))
                        .child(div().id("close-drawer").flex_1().h_full().on_click(
                            cx.listener(|app, _, w, cx| app.dispatch(Cmd::Dismiss, w, cx)),
                        )),
                );
        } else if matches!(self.panel, Panel::Sort) {
            root = root.child(self.sort_dismiss_target(cx))
        } else if self.panel.visible() {
            root = root.child(self.dialog(w, cx))
        } else if !self.error.is_empty() {
            root = root.child(
                row()
                    .absolute()
                    .bottom(fluid_ui::FOOTER_HEIGHT + px(8.))
                    .left(px(if self.mobile() { 10. } else { 80. }))
                    .right(px(if self.mobile() { 10. } else { 22. }))
                    .flex_wrap()
                    .bg(rgb(ACTIVE))
                    .border_1()
                    .border_color(rgb(ACCENT))
                    .rounded(px(6.))
                    .p(px(10.))
                    .gap(px(12.))
                    .child(div().flex_1().child(self.error.clone()))
                    .when_some(self.failure.clone(), |d, id| {
                        d.child(button("Retry", Cmd::Play(id), false, cx))
                    })
                    .child(button("Edit", Cmd::Edit, false, cx))
                    .child(button("Rescan", Cmd::Import, false, cx))
                    .child(tool("Dismiss", "x", 16., Cmd::Dismiss, cx)),
            );
        }
        root
    }
}

// Keep an explicit handle and spoken label for each mounted control. A label
// alone cannot distinguish two copies of a game, or "Steam" from a playlist
// with the same name. Discard handles for rows leaving the viewport.
#[derive(Default)]
pub struct Controls {
    pub pending: std::cell::RefCell<Option<FocusHandle>>,
    pub editor_scroll: ScrollHandle,
    pub dialog_scroll: ScrollHandle,
    pub detail_scroll: ScrollHandle,
    frame: std::cell::Cell<u64>,
    items: std::cell::RefCell<std::collections::HashMap<String, Control>>,
}

struct Control {
    focus: FocusHandle,
    name: String,
    command: Cmd,
    frame: u64,
}
impl Global for Controls {}
impl Controls {
    fn frame(&self) {
        let frame = self.frame.get() + 1;
        self.frame.set(frame);
        self.items
            .borrow_mut()
            .retain(|_, item| item.frame + 1 >= frame);
    }
    // Reveal a control just once on Tab. Following focus on every frame would
    // fight wheel scrolling while the user reads the rest of the dialog.
    pub fn reveal(&self, control: Button, focus: &FocusHandle, editor: bool) -> Button {
        if self.pending.borrow().as_ref() != Some(focus) {
            return control;
        }
        self.pending.take();
        let outer = self.dialog_scroll.clone();
        let inner = self.editor_scroll.clone();
        control.relative().child(
            canvas(
                move |bounds, w, cx| {
                    let handle = if editor && inner.max_offset().height > px(0.) {
                        &inner
                    } else {
                        &outer
                    };
                    let viewport = handle.bounds();
                    let delta = (viewport.top() + px(6.) - bounds.top()).max(px(0.))
                        + (viewport.bottom() - px(6.) - bounds.bottom()).min(px(0.));
                    if delta != px(0.) && handle.max_offset().height > px(0.) {
                        handle.set_offset(handle.offset() + point(px(0.), delta));
                        cx.notify(w.current_view());
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
    }
    fn register(&self, key: &str, name: &str, command: &Cmd, cx: &App) -> FocusHandle {
        let mut controls = self.items.borrow_mut();
        let item = controls.entry(key.to_owned()).or_insert_with(|| Control {
            focus: cx.focus_handle().tab_stop(true),
            name: name.to_owned(),
            command: command.clone(),
            frame: 0,
        });
        item.frame = self.frame.get();
        item.focus.clone()
    }
    pub fn focused_command(&self, w: &Window) -> Option<Cmd> {
        self.items
            .borrow()
            .values()
            .find(|item| item.frame == self.frame.get() && item.focus.is_focused(w))
            .map(|item| item.command.clone())
    }
    fn focused(&self, w: &Window) -> Option<String> {
        self.items
            .borrow()
            .values()
            .find(|item| item.focus.is_focused(w))
            .map(|item| item.name.clone())
    }
}
impl Launcher {
    pub fn speak(&self, text: String, w: &Window) {
        if w.is_window_active() {
            self.access.announce(text)
        }
    }
    pub fn announce_selection(&self, w: &Window) {
        if let Some(game) = self.selected() {
            self.speak(
                format!(
                    "{} selected, {}, {} of {}. {}",
                    game.title(),
                    game.source().label(),
                    self.position() + 1,
                    self.ids.len(),
                    self.selection_detail(game)
                ),
                w,
            )
        } else {
            self.speak("No games selected".into(), w)
        }
    }
    fn announce_focus(&self, w: &Window, cx: &App) {
        if self.sidebar_layout.focus.is_focused(w) {
            self.speak(sidebar::HINT.into(), w);
        } else if let Some(name) = cx.global::<Controls>().focused(w) {
            self.speak(format!("{name}, button"), w)
        } else if let Some(i) = self
            .inputs
            .iter()
            .position(|input| input.focus_handle(cx).is_focused(w))
        {
            self.speak(
                format!(
                    "{}, text field",
                    [
                        "Search",
                        "Title",
                        "Developer",
                        "Command",
                        "Working directory",
                        "Playlist name"
                    ][i]
                ),
                w,
            )
        } else if !self.panel.visible() {
            self.announce_selection(w)
        }
    }
    pub fn announce_option(&self, w: &Window) {
        let i = self.cursor;
        if let Some(id) = self.choices.get(i)
            && self.panel.visible()
        {
            let title = if matches!(self.panel, Panel::Picker(_)) {
                self.snap.game(id).map(Game::title)
            } else {
                self.snap.playlist(id).map(|p| p.name.as_str())
            };
            if let Some(name) = title {
                self.speak(
                    format!(
                        "{name}, {} of {}, {}",
                        i + 1,
                        self.choices.len(),
                        if self.checked.contains(id) {
                            "checked"
                        } else {
                            "unchecked"
                        }
                    ),
                    w,
                )
            }
        } else if let Some(imp) = &self.import
            && let Some((c, on)) = imp.choices.get(i)
        {
            self.speak(
                format!(
                    "{}, {}, {} of {}, {}",
                    c.data.title,
                    c.source.label(),
                    i + 1,
                    imp.choices.len(),
                    if *on { "checked" } else { "unchecked" }
                ),
                w,
            );
        }
    }
}
