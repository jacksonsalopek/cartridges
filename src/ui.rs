pub(super) mod details;

use super::*;
use controller::{InputMode, SidebarItem};
use sidebar::{DetailsFrame, Divider};
pub const MAIN: u32 = 0xeeeeee;
pub const MUTED: u32 = 0xa7a7a7;
pub const LINE: u32 = 0x3e3e3e;
pub const ACCENT: u32 = 0xe48182;
pub const RED: u32 = 0xd6131c;
pub const ACTIVE: u32 = 0x351718;
pub const NAV: u32 = 0x0b0b0b;
pub const TOOLBAR_HEIGHT: f32 = 94.;
pub const MOBILE_TOOLBAR_HEIGHT: f32 = 107.;
pub const DETAILS_HEADER: f32 = 48.;
pub const GRIP_INSET: f32 = 14.;
const SYSTEM_ROW_HEIGHT: f32 = 34.;
pub type Button = Stateful<Div>;
pub type Cx<'a> = Context<'a, Launcher>;
pub use fluid_ui::{column as col, row};

// Key the animation to the selected game, not the lifetime of a virtual
// grid row. Scrolling a cover back into view should leave its ring still.
#[derive(Default)]
pub(super) struct SelectionRing {
    game: Option<Id>,
    started: Option<std::time::Instant>,
}

impl SelectionRing {
    fn frame(&mut self, game: Option<&Id>, w: &Window, cx: &Cx) -> f32 {
        if self.game.as_ref() != game {
            self.started = self
                .game
                .as_ref()
                .zip(game)
                .map(|_| cx.background_executor().now());
            self.game = game.cloned();
        }
        if let Some(start) = self.started {
            let elapsed = cx.background_executor().now() - start;
            let t = elapsed.div_duration_f32(Duration::from_millis(160));
            if t < 1. {
                w.request_animation_frame();
                return (1. - t).powi(2);
            }
            self.started = None;
        }
        0.
    }
}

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
    let face = key.chars().count() == 1;
    row()
        .flex_none()
        .h(px(19.))
        .when(face, |d| d.w(px(19.)).rounded_full())
        .when(!face, |d| d.px(px(5.)).rounded(px(5.)))
        .justify_center()
        .when(face, |d| d.border_1().border_color(rgb(0x858585)))
        .when(!face, |d| {
            d.bg(rgb(0x232323)).border_1().border_color(rgb(0x595959))
        })
        .text_color(rgb(MAIN))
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
        .h(px(TOOLBAR_HEIGHT))
        .px(px(22.))
        .border_b_1()
        .border_color(rgb(LINE))
        .gap(px(12.))
}
fn toggle_inset() -> Pixels {
    (px(sidebar::RAIL_WIDTH) - fluid_ui::SIDEBAR_TOGGLE) / 2.
}
fn mobile_header() -> Div {
    row().flex_none().h(px(60.)).px(toggle_inset()).gap(px(8.))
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
    keyed_hit(key, name, cmd, cx)
}
fn keyed_hit(key: String, name: String, cmd: Cmd, cx: &Cx) -> Button {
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
            let editor = matches!(
                cmd,
                Cmd::Pick(_) | Cmd::Gpu | Cmd::Review | Cmd::ResetField(_) | Cmd::ResetCover
            );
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
pub(super) fn caption(scope: &Scope, snap: &Snapshot) -> String {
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
    pub fn pad_key(&self, key: &'static str) -> Div {
        let Some(index) = gamepad::ABXY.iter().position(|&face| face == key) else {
            return pad_key(key);
        };
        pad_key(match self.controller.faces[index] {
            "Cross" => "×",
            "Circle" => "○",
            "Square" => "□",
            "Triangle" => "△",
            label => label,
        })
    }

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
    fn sidebar_control(&self, item: &SidebarItem) -> (String, String, Cmd) {
        let (name, cmd) = self.sidebar_action(item);
        (format!("sidebar:{cmd:?}:{name}"), name, cmd)
    }
    pub(super) fn reveal_sidebar_control(&self, item: SidebarItem, w: &mut Window, cx: &Cx) {
        let controls = cx.global::<Controls>();
        if self.input_mode == InputMode::Keyboard {
            // The expanded row may not have rendered yet. Register its handle
            // now so keyboard focus follows it into the next frame.
            let (key, name, cmd) = self.sidebar_control(&item);
            let focus = controls.register(&key, &name, &cmd, cx);
            w.focus(&focus);
            self.speak(format!("{name}, button"), w);
        }
        controls.nav_reveal.replace(Some(item));
    }
    fn sidebar_button(&self, item: SidebarItem, cx: &Cx) -> Button {
        let (key, name, cmd) = self.sidebar_control(&item);
        let controls = cx.global::<Controls>();
        let focused = matches!(&self.input_mode, InputMode::Sidebar(_, target) if *target == item);
        let button = keyed_hit(key, name, cmd, cx)
            .when(focused, |d| d.border_2().border_color(rgb(ACCENT)))
            .when(!self.rail && item.in_browse_section(), |d| {
                let item = item.clone();
                d.on_key_down(cx.listener(move |app, event: &KeyDownEvent, w, cx| {
                    let key = event.keystroke.key.as_str();
                    if matches!(key, "up" | "down") {
                        cx.stop_propagation();
                        app.move_sidebar_focus(&item, key == "down", w, cx);
                    }
                }))
            });
        let reveal = controls
            .nav_reveal
            .borrow_mut()
            .take_if(|target| *target == item)
            .is_some();
        let fixed = item == SidebarItem::Toggle
            || (!self.rail && matches!(item, SidebarItem::Settings | SidebarItem::Help));
        // Reveal on navigation only. Re-centering on every repaint would
        // undo free scrolling with the right stick.
        if fixed || !reveal {
            return button;
        }
        // Leave space for the first few systems below their parent in short windows.
        let below = if item == SidebarItem::Scope(Scope::Source(Source::RetroArch))
            && self.systems_visible()
        {
            SYSTEM_ROW_HEIGHT * self.snap.platforms().len().min(4) as f32
        } else {
            0.
        };
        reveal_in(button, controls.nav_scroll.clone(), None, below)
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
        self.sidebar_button(SidebarItem::Scope(scope), cx)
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
    fn sidebar_toggle(&self, cx: &Cx) -> Button {
        self.sidebar_button(SidebarItem::Toggle, cx)
            .size(fluid_ui::SIDEBAR_TOGGLE)
            .justify_center()
            .rounded(fluid_ui::CONTROL_RADIUS)
            .bg(rgb(0x161616))
            .when(
                !matches!(self.input_mode, InputMode::Sidebar(_, SidebarItem::Toggle)),
                |d| d.border_1().border_color(rgb(LINE)),
            )
            .hover(|s| s.bg(rgb(0x282828)))
            .child(icon(
                if self.rail { "open" } else { "close" },
                fluid_ui::GLYPH.into(),
            ))
    }
    pub(super) fn mobile_toolbar(&self, cx: &Cx) -> Div {
        // Reserve the space under the drawer without mounting a second toggle.
        mobile_header().child(
            div()
                .flex_none()
                .size(fluid_ui::SIDEBAR_TOGGLE)
                .when(!self.drawer, |d| d.child(self.sidebar_toggle(cx))),
        )
    }
    fn sidebar(&self, cx: &Cx) -> Div {
        let rail = self.rail;
        let mut nav = col()
            .flex_1()
            .min_h_0()
            .id("navigation")
            .track_scroll(&cx.global::<Controls>().nav_scroll)
            .overflow_y_scroll()
            .px(px(if rail { 12. } else { 8. }))
            .when(rail, |d| d.items_center().gap(px(4.)));
        let section = |name: &str, action: Option<SidebarItem>| {
            row()
                .flex_none()
                .mt(px(19.))
                .h(px(38.))
                .pl(px(12.))
                .pr(px(5.))
                .child(meta(name.to_owned()).font_weight(FontWeight::SEMIBOLD))
                .child(grow())
                .when_some(action, |d, item| {
                    d.child(
                        self.sidebar_button(item, cx)
                            .size(px(32.))
                            .justify_center()
                            .hover(|s| s.bg(rgb(0x282828)))
                            .child(icon("navplus", 18.)),
                    )
                })
        };
        let empty_action =
            |title: &'static str, detail: &'static str, asset: &str, button: Button| {
                button
                    .w_full()
                    .h(px(60.))
                    .px_3()
                    .gap_3()
                    .rounded(fluid_ui::CONTROL_RADIUS)
                    .bg(rgb(0x151515))
                    .when(!matches!(self.input_mode, InputMode::Sidebar(..)), |d| {
                        d.border_1().border_color(rgb(0x2a2a2a))
                    })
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
                    self.sidebar_button(SidebarItem::Playlists, cx)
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
            nav = nav.child(section(
                "Playlists",
                (count > 0).then_some(SidebarItem::NewPlaylist),
            ));
            if count == 0 {
                nav = nav.child(empty_action(
                    "New Playlist",
                    "Group games across sources",
                    "navplus",
                    self.sidebar_button(SidebarItem::NewPlaylist, cx),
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
                        .track_scroll(cx.global::<Controls>().nav_playlists.clone())
                        .size_full(),
                    ),
                )
            }
        }
        let mut sources = self.visible_sources().peekable();
        if !rail {
            let empty = sources.peek().is_none();
            let has_games = !self.snap.games.is_empty();
            nav = nav.child(section(
                "Sources",
                has_games.then_some(SidebarItem::Sources),
            ));
            if empty {
                nav = nav.child(if has_games {
                    empty_action(
                        "View Hidden Games",
                        "Restore games to see sources",
                        "hidden",
                        hit("View Hidden Games", Cmd::Scope(Scope::Hidden), cx),
                    )
                } else {
                    empty_action(
                        "Manage Sources",
                        "Find installed games",
                        "download",
                        self.sidebar_button(SidebarItem::Sources, cx),
                    )
                });
            }
        }
        for s in sources {
            nav = nav.child(self.nav(Scope::Source(s), cx));
            if s == Source::RetroArch && self.systems_visible() {
                for name in self.snap.platforms().keys() {
                    nav = nav.child(
                        self.nav(Scope::Platform(name.clone()), cx)
                            .h(px(SYSTEM_ROW_HEIGHT))
                            .pl(px(28.)),
                    );
                }
            }
        }
        let utilities = || {
            [
                tool(
                    "Manage Sources",
                    "refresh",
                    fluid_ui::GLYPH.into(),
                    Cmd::ManageSources,
                    cx,
                ),
                if self.using_pad() {
                    self.sidebar_button(SidebarItem::Help, cx)
                        .justify_center()
                        .hover(|s| s.bg(rgb(0x282828)))
                        .child(fluid_ui::glyph("icons/controller.svg", 17., MAIN))
                } else {
                    tool(
                        "Keyboard shortcuts",
                        "keyboard",
                        fluid_ui::GLYPH.into(),
                        Cmd::Help,
                        cx,
                    )
                },
                self.sidebar_button(SidebarItem::Settings, cx)
                    .justify_center()
                    .hover(|s| s.bg(rgb(0x282828)))
                    .child(icon("settings", fluid_ui::GLYPH.into())),
            ]
            .map(|item| {
                item.size(fluid_ui::CONTROL)
                    .rounded(fluid_ui::CONTROL_RADIUS)
            })
        };
        if rail {
            nav = nav
                .child(
                    self.sidebar_button(SidebarItem::Sources, cx)
                        .size(px(40.))
                        .justify_center()
                        .hover(|s| s.bg(rgb(0x282828)))
                        .child(icon("plus", 18.)),
                )
                .child(grow())
                .children(utilities().map(|b| b.size(px(38.))))
                .child(div().h(px(10.)).flex_none())
        }
        let header = if self.mobile() {
            mobile_header().child(self.sidebar_toggle(cx))
        } else {
            row()
                .h(px(69.))
                .flex_none()
                .gap(px(12.))
                .px(px(20.))
                .when(rail, |d| d.mb(px(11.)))
        };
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
                header
                    .child(fluid_ui::glyph("icons/sidebar-24.svg", 24., 0xff686d))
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
                    .pl(toggle_inset())
                    .when(!self.mobile(), |d| d.child(self.sidebar_toggle(cx)))
                    .when(self.drawer && self.using_pad(), |d| {
                        d.child(
                            row()
                                .gap(px(6.))
                                .child(self.pad_key("X"))
                                .child(meta("Collapse")),
                        )
                    })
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
        } else if self.view.scope == Scope::All
            && width >= 930.
            && count > 1
            && let n @ 2.. = self.visible_sources().count()
        {
            format!("{count} games across {n} sources")
        } else if count == 1 {
            "1 game".to_owned()
        } else {
            format!("{count} games")
        };
        let mobile = self.mobile();
        let mut bar = if mobile {
            self.mobile_toolbar(cx)
        } else {
            top().when(width < 620., |d| d.gap(px(8.)))
        }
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
                .h(px(MOBILE_TOOLBAR_HEIGHT))
                .pb(px(12.))
                .border_b_1()
                .border_color(rgb(LINE))
                .child(header)
                .child(controls.px(px(16.)))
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
        let reconnect = self.needs_reconnect(g);
        let text = if busy {
            "Starting…"
        } else if running {
            "Running"
        } else if reconnect {
            if self.mobile() { "Locate" } else { "Reconnect" }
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
        .w(px(if reconnect && !self.mobile() {
            120.
        } else if overlay {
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
            // A is reserved for focused controls while reading details.
            if self.using_pad() && !matches!(self.panel, Panel::GalleryDetails) {
                d.child(self.pad_key("A").border_color(rgb(MAIN)))
            } else {
                d.child(icon(if reconnect { "folder" } else { "play" }, 14.))
            }
        })
        .child(label(text))
        .when(
            !self.using_pad() && !overlay && !self.mobile() && !busy && !running && !reconnect,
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
    fn tile(&self, g: &Game, ring: f32, cx: &Cx) -> Button {
        let selected = self.view.selected.as_ref() == Some(&g.id)
            && !matches!(self.input_mode, InputMode::Sidebar(..));
        let group = SharedString::from(g.id.clone());
        let pending = self.busy(&g.id) || self.coordinator.running(&g.id);
        let cover = div()
            .relative()
            .group(group.clone())
            .w(px(150.))
            .h(px(225.))
            .flex_none()
            .when(selected, |d| {
                let outset = 4. + 4. * ring;
                d.child(
                    div()
                        .absolute()
                        .top(px(-outset))
                        .left(px(-outset))
                        .w(px(150. + 2. * outset))
                        .h(px(225. + 2. * outset))
                        .rounded(px(6. + outset))
                        .border_2()
                        .opacity(1. - 0.4 * ring)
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
    // Choose the history layout by available width, independently of input mode.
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
        if self.content_width() >= 1100. && self.status.is_empty() {
            let last = elapsed(game);
            let time = duration(game);
            let metric = |name, value| {
                row()
                    .gap(px(8.))
                    .flex_none()
                    .child(line().h(px(16.)).mr(px(8.)))
                    .child(meta(name))
                    .child(label(value).text_size(px(12.)))
            };
            return row()
                .flex_1()
                .min_w_0()
                .gap(px(16.))
                .child(label(game.title().to_owned()).text_size(px(15.)).min_w_0())
                .when(!last.is_empty(), |d| {
                    d.child(metric(
                        if game.last_played.is_some() {
                            "Last played"
                        } else {
                            ""
                        },
                        last,
                    ))
                })
                .when(!time.is_empty(), |d| d.child(metric("Playtime", time)));
        }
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
        let small = width < 560.;
        let hint = |key, name: &'static str, asset, cmd| {
            hit(name, cmd, cx)
                .h(px(34.))
                .gap(px(if small { 4. } else { 7. }))
                .px(px(if small { 2. } else { 4. }))
                .hover(|s| s.bg(rgb(0x272727)))
                .child(self.pad_key(key))
                .when(!small, |d| d.child(label(name)))
                .when(small, |d| d.child(icon(asset, 15.)))
        };
        let mut bar = bar.gap(px(if small { 4. } else { 12. }));
        if matches!(self.input_mode, InputMode::Sidebar(..)) {
            return bar
                .child(self.pad_key("X"))
                .child(label(if self.rail { "Expand" } else { "Collapse" }))
                .child(self.pad_key("B"))
                .child(label("Return"))
                .child(self.pad_key("A"))
                .child(label("Select"));
        }
        if matches!(self.panel, Panel::GalleryDetails)
            && let Some(g) = self.selected()
        {
            let (name, heart) = if g.prefs.favorite {
                ("Unfavorite", "barheart")
            } else {
                ("Favorite", "emptyheart")
            };
            return bar
                .child(hint("B", "Back", "down", Cmd::Dismiss))
                .child(hint("X", name, heart, Cmd::Favorite))
                .child(hint("Y", "More", "more", Cmd::More))
                .when(!small, |d| d.child(line()))
                .child(self.play_button(g, false, cx));
        }
        bar = bar.child(if self.view.query.is_empty() {
            hint("B", "Sidebar", "open", Cmd::FocusSidebar)
        } else {
            hint("B", "Clear", "x", Cmd::Clear)
        });
        if let Some(g) = self.selected() {
            bar = bar
                .child(hint("X", "Details", "list", Cmd::Details))
                .child(if g.prefs.hidden {
                    hint("Y", "More", "more", Cmd::More)
                } else {
                    hint("Y", "Playlists", "addlist", Cmd::Memberships)
                })
                .when(!small, |d| d.child(line()))
                .child(self.play_button(g, false, cx));
        } else {
            bar = bar
                .child(hint("View", "Controls", "keyboard", Cmd::Help))
                .child(hint("Menu", "Settings", "settings", Cmd::Settings));
        }
        bar
    }
    fn action_bar(&self, cx: &Cx) -> Div {
        // The shared footer owns the top border and artwork.
        let mut bar = row()
            .h(fluid_ui::FOOTER_HEIGHT - px(1.))
            .flex_none()
            .px(px(22.))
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
        let short = if p.is_some() {
            self.content_width() < 720.
        } else {
            self.content_width() < 480.
        };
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
                    &format!(
                        "{} {} ({i})",
                        if self.needs_reconnect(g) {
                            "Locate"
                        } else {
                            "Play"
                        },
                        g.title()
                    ),
                    if self.needs_reconnect(g) {
                        "folder"
                    } else {
                        "rowplay"
                    },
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
    fn library(&self, ring: f32, cx: &Cx) -> Div {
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
                        .when(self.using_pad(), |d| d.gap(px(8.)).child(self.pad_key("A"))),
                )
            } else if playlist {
                empty.child(empty_title("No visible games")).child(
                    button("Edit Games", Cmd::EditGames, false, cx)
                        .when(self.using_pad(), |d| d.gap(px(8.)).child(self.pad_key("A"))),
                )
            } else {
                empty = empty.child(icon("brand", 48.)).child(empty_title(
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
                                        d.gap(px(8.)).child(self.pad_key("A"))
                                    }),
                            ),
                    )
            };
        }
        let list = playlist || self.view.list;
        let cols = self.library_columns();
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
                                            .map(|g| app.tile(g, ring, cx)),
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
        let list_inset = px(if self.mobile() { 10. } else { 22. });
        let mut area = col().flex_1().min_h_0().overflow_hidden();
        if playlist {
            area = area.child(
                row()
                    .flex_none()
                    .h(px(48.))
                    .mx(list_inset)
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
        area.child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                // Pad the rows only. Grid and List share the full right edge.
                .child(
                    div()
                        .size_full()
                        .py(px(inset))
                        .when(list, |d| d.px(list_inset))
                        .child(rows),
                )
                .child(fluid_ui::vertical_scrollbar(
                    "library-scrollbar",
                    scroll,
                    rgb(LINE),
                    rgb(ACCENT),
                )),
        )
    }

    fn gallery_footer(&self, frame: DetailsFrame, cx: &Cx) -> Div {
        let mut bar = col()
            .relative()
            .flex_none()
            .bg(rgb(NAV))
            .border_t_1()
            .border_color(rgb(LINE));
        if self.playlist().is_none()
            && let Some(game) = self.selected()
        {
            bar = bar.children(self.gallery.backdrop(game, frame.fraction));
            if frame.height > 0. {
                // Only the separate reading view draws above a modal backdrop.
                let mut slot = col().h(px(frame.visible_height())).overflow_hidden();
                if !matches!(self.panel, Panel::Details) {
                    slot = slot.child(
                        col()
                            .flex_none()
                            .h(px(frame.height))
                            .opacity(frame.fraction)
                            .when(matches!(self.panel, Panel::GalleryDetails), |d| {
                                d.track_focus(&self.panel_focus)
                            })
                            .child(self.details(game, self.content_width(), cx)),
                    );
                }
                bar = bar.child(slot);
            }
        }
        bar.child(self.action_bar(cx))
            .when(matches!(self.panel, Panel::GalleryDetails), |bar| {
                bar.on_mouse_down_out(cx.listener(|_, _, w, cx| {
                    // Let the clicked control take focus first. The handle
                    // also extends a few pixels above the bar for dragging.
                    cx.defer_in(w, |app, w, cx| {
                        if matches!(app.panel, Panel::GalleryDetails)
                            && app.sidebar_layout.dragging().is_none()
                        {
                            if !app.panel_focus.contains_focused(w, cx) {
                                app.invoker = w.focused(cx);
                            }
                            app.dispatch(Cmd::Dismiss, w, cx);
                        }
                    });
                }))
            })
    }

    pub fn scroll_panel(&self, up: bool, cx: &mut Cx) {
        let scroll = cx.global::<Controls>().panel_scroll(&self.panel);
        let y = scroll.offset().y + px(if up { 56. } else { -56. });
        scroll.set_offset(point(px(0.), y.clamp(-scroll.max_offset().height, px(0.))));
        cx.notify();
    }

    /// Use the same fractional offsets as the scrollbar. A panel owns its
    /// scroll even at the end, so input never spills into the Gallery below.
    pub(super) fn scroll_controller(&self, delta: f32, w: &Window, cx: &Cx) {
        let controls = cx.global::<Controls>();
        let scroll = |handle: &ScrollHandle| {
            let offset = handle.offset();
            let y = (offset.y - px(delta)).clamp(-handle.max_offset().height, px(0.));
            handle.set_offset(point(offset.x, y));
            y != offset.y
        };
        let list = |handle: &UniformListScrollHandle| scroll(&handle.0.borrow().base_handle);
        match &self.panel {
            Panel::Sort | Panel::ControllerSearch { .. } => {}
            Panel::Details | Panel::GalleryDetails => {
                scroll(&controls.detail_scroll);
            }
            Panel::None if self.drawer || matches!(self.input_mode, InputMode::Sidebar(..)) => {
                let playlist = matches!(
                    self.input_mode,
                    InputMode::Sidebar(_, SidebarItem::Scope(Scope::Playlist(_)))
                );
                if !playlist || !list(&controls.nav_playlists) {
                    scroll(&controls.nav_scroll);
                }
            }
            Panel::None => {
                if let Some(import) = &self.import {
                    if import.choices.is_empty() {
                        scroll(&controls.source_scroll);
                    } else {
                        list(&self.picker_scroll);
                    }
                } else if self.detail_content_focus.contains_focused(w, cx) {
                    scroll(&controls.detail_scroll);
                } else {
                    list(&self.scroll);
                }
            }
            panel => {
                let moved = match panel {
                    Panel::Picker(_) | Panel::Memberships(_) => list(&self.picker_scroll),
                    Panel::Editor => scroll(&controls.editor_scroll),
                    Panel::Legacy(_) => scroll(&controls.issues_scroll),
                    _ => false,
                };
                if !moved {
                    scroll(&controls.dialog_scroll);
                }
            }
        }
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
            if self.sidebar_layout.focused(w).is_some()
                && (!self.panel.visible() || self.sidebar_layout.dragging().is_some())
            {
                self.sidebar_layout.cancel();
                w.focus(if self.panel.visible() {
                    &self.panel_focus
                } else {
                    &self.focus
                });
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
            if self.panel.is_details() && matches!(key, "up" | "down") {
                self.scroll_panel(key == "up", cx);
                return;
            }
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
            if matches!(self.panel, Panel::Picker(_) | Panel::Memberships(_)) {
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
                "d" if self.selected().is_some() => Cmd::Details,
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
        if self.panel.visible()
            && !self.panel_focus.contains_focused(w, cx)
            && self.sidebar_layout.focused(w) != Some(Divider::Details)
        {
            w.focus(&self.panel_focus)
        }
        if self.drawer && !self.drawer_focus.contains_focused(w, cx) {
            w.focus(&self.drawer_focus);
        }
        let controls = cx.global::<Controls>();
        let scroll = if self.panel.visible() {
            Some(controls.panel_scroll(&self.panel))
        } else if self.detail_content_focus.contains_focused(w, cx) {
            Some(&controls.detail_scroll)
        } else {
            None
        };
        if let Some(scroll) = scroll {
            controls
                .pending
                .replace(w.focused(cx).map(|focus| (focus, scroll.clone())));
        }
        self.announce_focus(w, cx);
        cx.notify();
    }

    pub fn option_command(&self) -> Option<Cmd> {
        self.choices.get(self.cursor).cloned().map(Cmd::Toggle)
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

    pub fn library_columns(&self) -> usize {
        if self.view.list || self.playlist().is_some() {
            1
        } else {
            self.grid.columns
        }
    }

    pub fn move_selection(&mut self, key: &str, reorder: bool, w: &mut Window, cx: &mut Cx) {
        if self.ids.is_empty() {
            return;
        }
        let i = self.position();
        if let Some(d) = delta(key, self.library_columns()) {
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
            w.focus(if matches!(self.panel, Panel::GalleryDetails) {
                &self.panel_focus
            } else {
                &self.focus
            });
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
        if width != self.width || height != self.height {
            self.sidebar_layout.cancel();
        }
        self.width = width;
        self.height = height;
        if self.mobile() && matches!(self.input_mode, InputMode::Sidebar(..)) {
            self.drawer = true;
            w.focus(&self.drawer_focus);
        }
        if self.drawer && width >= 1080. {
            self.drawer = false;
            w.focus(&self.focus);
        }
        self.rail = !self.navigation().expanded();
        if self
            .sidebar_layout
            .dragging()
            .is_some_and(|divider| !self.resizable(divider))
        {
            self.sidebar_layout.cancel();
        }
        if self
            .sidebar_layout
            .focused(w)
            .is_some_and(|divider| !self.resizable(divider))
        {
            w.focus(if self.panel.visible() {
                &self.panel_focus
            } else {
                &self.focus
            });
        }
        let previous = self.grid;
        self.grid = Grid::fit(self.content_width());
        let details = self.details_frame(w, cx);
        let gallery_height = height - details.visible_height();
        if self.anchor || self.grid != previous || self.gallery_height != gallery_height {
            self.anchor = false;
            self.scroll.scroll_to_item(
                self.position() / self.library_columns(),
                ScrollStrategy::Center,
            );
        }
        self.gallery_height = gallery_height;
        let grid_game = self
            .view
            .selected
            .as_ref()
            .filter(|_| !self.view.list && self.playlist().is_none() && self.import.is_none());
        let ring = self.selection_ring.frame(grid_game, w, cx);
        let mut area = col().h_full().min_w_0().flex_1().overflow_hidden();
        if let Some(imp) = &self.import {
            area = area.child(self.import_view(imp, cx))
        } else {
            area = area
                .child(self.toolbar(w, cx))
                .child(self.library(ring, cx))
                .child(self.gallery_footer(details, cx))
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
            .capture_key_down(cx.listener(|app, event: &KeyDownEvent, w, cx| {
                if app.input_mode != controller::InputMode::Keyboard {
                    if matches!(app.input_mode, InputMode::Sidebar(..)) {
                        app.drawer = false;
                        w.focus(&app.focus);
                        if matches!(event.keystroke.key.as_str(), "enter" | "space" | "escape") {
                            cx.stop_propagation();
                        }
                    }
                    app.input_mode = controller::InputMode::Keyboard;
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::move_sidebar))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_sidebar))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release_sidebar))
            .when(self.using_pad(), |d| d.child(self.watch_pointer(cx)))
            .when(!self.mobile(), |d| {
                if self.drawer {
                    d.child(div().w(px(sidebar::RAIL_WIDTH)).flex_none())
                } else {
                    d.child(self.sidebar(cx))
                }
            })
            .child(area);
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
        } else if self.panel.visible() && !matches!(self.panel, Panel::GalleryDetails) {
            // Previewing a collapse hides the focused pane until release or Escape.
            if !(matches!(self.panel, Panel::Details)
                && self.can_dock_details()
                && self.details_height().is_none())
            {
                root = root.child(self.dialog(w, cx))
            }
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
                    .child(button("Manage Sources", Cmd::ManageSources, false, cx))
                    .child(tool("Dismiss", "x", 16., Cmd::Dismiss, cx)),
            );
        }
        for divider in [Divider::Details, Divider::Sidebar] {
            if self.resizable(divider) {
                let hint = self.divider_hint(divider);
                root = root.child(
                    self.divider(divider, details, cx)
                        .tooltip(move |_, cx| cx.new(|_| Tip(hint.into())).into()),
                );
            }
        }
        if let Some(divider) = self.sidebar_layout.dragging() {
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_move(cx.listener(Self::move_sidebar))
                    .cursor(divider.cursor()),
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
    pub pending: std::cell::RefCell<Option<(FocusHandle, ScrollHandle)>>,
    pub editor_scroll: ScrollHandle,
    pub dialog_scroll: ScrollHandle,
    pub detail_scroll: ScrollHandle,
    detail_game: std::cell::RefCell<Option<Id>>,
    pub nav_scroll: ScrollHandle,
    pub nav_playlists: UniformListScrollHandle,
    nav_reveal: std::cell::RefCell<Option<SidebarItem>>,
    pub source_scroll: ScrollHandle,
    pub issues_scroll: ScrollHandle,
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
    fn panel_scroll(&self, panel: &Panel) -> &ScrollHandle {
        if panel.is_details() {
            &self.detail_scroll
        } else {
            &self.dialog_scroll
        }
    }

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
        let Some((_, scroll)) = self
            .pending
            .borrow_mut()
            .take_if(|(target, _)| target == focus)
        else {
            return control;
        };
        reveal_in(
            control,
            scroll,
            editor.then(|| self.editor_scroll.clone()),
            0.,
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
fn reveal_in(
    control: Button,
    outer: ScrollHandle,
    inner: Option<ScrollHandle>,
    below: f32,
) -> Button {
    control.relative().child(
        canvas(
            move |bounds, w, cx| {
                let handle = inner
                    .as_ref()
                    .filter(|h| h.max_offset().height > px(0.))
                    .unwrap_or(&outer);
                let viewport = handle.bounds();
                let delta = (viewport.top() + px(6.) - bounds.top()).max(px(0.))
                    + (viewport.bottom() - px(6. + below) - bounds.bottom()).min(px(0.));
                if delta != px(0.) && handle.max_offset().height > px(0.) {
                    let next =
                        (handle.offset().y + delta).clamp(-handle.max_offset().height, px(0.));
                    if next != handle.offset().y {
                        handle.set_offset(point(handle.offset().x, next));
                        cx.notify(w.current_view());
                    }
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0(),
    )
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
        if let Some(divider) = self.sidebar_layout.focused(w) {
            self.speak(self.divider_hint(divider).into(), w);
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
