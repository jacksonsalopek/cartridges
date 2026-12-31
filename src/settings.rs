//! Settings operate on the same view and source profiles as the library.
//! There is no second draft to reconcile when the window closes.
use super::*;
use ui::*;

fn group(title: &'static str, summary: Option<String>, rows: Vec<AnyElement>) -> Div {
    let mut panel = col()
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(LINE))
        .bg(rgb(0x191919))
        .overflow_hidden();
    for (i, item) in rows.into_iter().enumerate() {
        if i > 0 {
            panel = panel.child(div().h(px(1.)).flex_none().mx(px(14.)).bg(rgb(0x343434)));
        }
        panel = panel.child(item);
    }
    col()
        .gap(px(8.))
        .flex_none()
        .child(
            row()
                .gap(px(8.))
                .child(label(title).text_color(rgb(MUTED)))
                .child(grow())
                .when_some(summary, |row, text| row.child(meta(text))),
        )
        .child(panel)
}

fn choice(
    title: &'static str,
    detail: &'static str,
    options: [(&'static str, &'static str, Cmd); 2],
    second: bool,
    compact: bool,
    cx: &Cx,
) -> AnyElement {
    let mut segments = row()
        .flex_none()
        .rounded(px(6.))
        .p(px(3.))
        .gap(px(2.))
        .bg(rgb(NAV));
    for (index, (text, asset, cmd)) in options.into_iter().enumerate() {
        let active = (index == 1) == second;
        segments = segments.child(
            hit(format!("{title} · {text}"), cmd, cx)
                .w(px(if compact { 78. } else { 108. }))
                .h(px(30.))
                .justify_center()
                .gap(px(7.))
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(if active { ACCENT } else { MUTED }))
                .when(active, |d| d.bg(rgb(ACTIVE)))
                .when(!active, |d| {
                    d.hover(|s| s.bg(rgb(0x282828)).text_color(rgb(MAIN)))
                })
                .when(!compact, |d| d.child(icon(asset, 14.)))
                .child(text),
        );
    }
    row()
        .px(px(if compact { 10. } else { 14. }))
        .py(px(if compact { 8. } else { 12. }))
        .gap(px(8.))
        .child(
            col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(label(title))
                .when(!compact, |d| d.child(meta(detail)))
                .when(compact && title == "Sidebar", |d| {
                    d.child(meta("Wide windows"))
                }),
        )
        .child(segments)
        .into_any_element()
}

fn action(
    icon_name: &str,
    title: &'static str,
    detail: Option<String>,
    cmd: Cmd,
    cx: &Cx,
) -> Button {
    hit(title, cmd, cx)
        .w_full()
        .min_h(px(48.))
        .px(px(14.))
        .py(px(11.))
        .gap(px(12.))
        .hover(|s| s.bg(rgb(0x252525)))
        .when_else(
            icon_name == "controller",
            |d| d.child(fluid_ui::glyph("icons/controller.svg", 16., MUTED)),
            |d| d.child(icon(icon_name, 16.)),
        )
        .child(
            col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(label(title))
                .when_some(detail, |d, text| d.child(meta(text).whitespace_normal())),
        )
}

fn disclosure() -> Div {
    div()
        .flex_none()
        .text_size(px(21.))
        .text_color(rgb(MUTED))
        .child("›")
}

fn amount(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

impl Launcher {
    // Steam can keep a virtual gamepad open even when its Desktop layout
    // sends keyboard and mouse events. Only actual navigation changes mode.
    pub fn controller_status(&self) -> (&'static str, Option<&'static str>) {
        use gamepad::Connection::*;
        match self.controller.connection {
            Unavailable => ("SDL3 unavailable", None),
            Searching => ("No gamepad detected", None),
            SteamInput if self.using_pad() => ("Steam Input active", None),
            SteamInput => (
                "Steam Input detected",
                Some("to switch your Steam Controller to Gamepad mode."),
            ),
            Valve => ("Valve gamepad connected", None),
            Other => ("Gamepad connected", None),
        }
    }

    pub fn settings(&self, cx: &Cx) -> Div {
        let short = self.height < 576.;
        let compact = self.width < 540. || short;
        let appearance = group(
            "Appearance",
            None,
            vec![
                choice(
                    "Library view",
                    "Playlists always use a list.",
                    [
                        (
                            "Grid",
                            if self.view.list { "grid-off" } else { "grid" },
                            Cmd::DefaultList(false),
                        ),
                        (
                            "List",
                            if self.view.list { "list-on" } else { "list" },
                            Cmd::DefaultList(true),
                        ),
                    ],
                    self.view.list,
                    compact,
                    cx,
                ),
                choice(
                    "Sidebar",
                    "Collapses in narrow windows.",
                    [
                        ("Expanded", "open", Cmd::DefaultRail(false)),
                        ("Compact", "close", Cmd::DefaultRail(true)),
                    ],
                    self.view.collapsed,
                    compact,
                    cx,
                ),
            ],
        );

        let enabled = Source::SCANNABLE
            .into_iter()
            .filter(|source| {
                self.snap
                    .profiles
                    .iter()
                    .any(|p| p.source == *source && p.enabled)
            })
            .count();
        let (title, detail, command) = if self.import.is_some() {
            (
                "Import Games",
                "Return to the current scan.".to_owned(),
                Cmd::Dismiss,
            )
        } else {
            (
                "Manage Sources",
                if enabled == 0 {
                    "Choose folders and import games.".to_owned()
                } else if compact {
                    format!("{} enabled", amount(enabled, "source"))
                } else {
                    format!(
                        "{} enabled · Set up automatic discovery",
                        amount(enabled, "source")
                    )
                },
                Cmd::ManageSources,
            )
        };
        let mut actions = vec![
            action("download", title, (!short).then_some(detail), command, cx)
                .child(disclosure())
                .into_any_element(),
        ];
        let hidden = self.snap.count(&Scope::Hidden);
        if hidden > 0 {
            actions.push(
                action(
                    "hidden",
                    "Hidden games",
                    (!short).then(|| "View or restore hidden games.".into()),
                    Cmd::Scope(Scope::Hidden),
                    cx,
                )
                .child(meta(hidden.to_string()))
                .child(disclosure())
                .into_any_element(),
            );
        }
        actions.push(
            action(
                "folder",
                "Copy an older library",
                (!short).then(|| {
                    if compact {
                        "Choose the folder containing games/."
                    } else {
                        "Preview a Cartridges folder containing games/ and covers/."
                    }
                    .into()
                }),
                Cmd::Migrate,
                cx,
            )
            .child(disclosure())
            .into_any_element(),
        );
        let summary = format!(
            "{} · {}",
            amount(self.snap.count(&Scope::All), "game"),
            amount(self.snap.playlists.len(), "playlist")
        );
        let (connection, tip) = self.controller_status();
        let status = col()
            .px(px(14.))
            .py(px(12.))
            .gap(px(5.))
            .child(
                row()
                    .gap(px(12.))
                    .child(fluid_ui::glyph("icons/controller.svg", 16., MUTED))
                    .child(label("Controller").flex_1())
                    .child(meta(connection)),
            )
            .when(self.controller.touchpads, |d| {
                d.child(
                    row()
                        .pl(px(28.))
                        .child(meta("Swipe a touchpad to navigate.")),
                )
            })
            .when_some(tip, |d, tip| {
                d.child(
                    row()
                        .items_start()
                        .pl(px(28.))
                        .gap(px(5.))
                        .child(meta("Hold").flex_none())
                        .child(pad_key("Menu"))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.))
                                .line_height(px(18.))
                                .text_color(rgb(MUTED))
                                .child(tip),
                        ),
                )
            });
        let (asset, name, hint) = if self.using_pad() {
            ("controller", "Controller shortcuts", "View")
        } else {
            ("keyboard", "Keyboard shortcuts", "F1")
        };
        let shortcuts = action(asset, name, None, Cmd::Help, cx)
            .child(pad_key(hint))
            .child(disclosure());

        col()
            .flex_none()
            .gap(px(if short { 8. } else { 18. }))
            .child(appearance)
            .child(group("Library", Some(summary), actions))
            .child(group(
                "Input",
                None,
                vec![status.into_any_element(), shortcuts.into_any_element()],
            ))
    }
}
