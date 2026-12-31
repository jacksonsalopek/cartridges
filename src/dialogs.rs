//! Drafts live in the window. Only explicit confirmation changes the library.
use super::*;
use ui::*;

fn text_field(input: Entity<TextInput>, name: &str, w: &Window, cx: &Cx) -> Button {
    let field = row()
        .id(SharedString::from(name.to_owned()))
        .border_1()
        .border_color(rgb(LINE))
        .when(input.focus_handle(cx).is_focused(w), |d| {
            d.border_color(rgb(ACCENT))
        })
        .bg(rgb(0x0a0a0a))
        .rounded(px(5.))
        .h(px(36.))
        .px(px(10.))
        .w_full()
        .cursor_text()
        .child(input.clone());
    let field = cx
        .global::<Controls>()
        .reveal(field, &input.focus_handle(cx), true);
    field.on_click(cx.listener(move |_, _, w, cx| w.focus(&input.focus_handle(cx))))
}
fn footer() -> Div {
    row()
        .gap(px(10.))
        .pt(px(16.))
        .border_t_1()
        .border_color(rgb(0x353535))
        .flex_none()
}
fn menu(name: &str, cmd: Cmd, cx: &Cx) -> Button {
    hit(name, cmd, cx)
        .h(px(38.))
        .px(px(10.))
        .child(name.to_owned())
        .hover(|d| d.bg(rgb(0x262626)))
}
impl Launcher {
    pub fn picker_columns(&self) -> usize {
        if self.width >= 678. { 2 } else { 1 }
    }
    #[track_caller]
    fn save_button(&self, text: &'static str, cx: &Cx) -> Button {
        button(text, Cmd::Save, true, cx)
            .when(self.using_pad(), |d| d.gap(px(6.)).child(pad_key("Menu")))
    }
    fn picker(&self, new: bool, w: &Window, cx: &Cx) -> Div {
        let columns = self.picker_columns();
        let n = self.choices.len().div_ceil(columns);
        let mut body = col().gap(px(10.));
        if new {
            body = body.child(meta("Playlist name")).child(text_field(
                self.inputs[5].clone(),
                "name",
                w,
                cx,
            ));
        }
        let name = if new {
            "Choose games"
        } else {
            self.playlist().map_or("Games", |p| &p.name)
        };
        body = body.child(
            row()
                .child(label(name.to_owned()))
                .child(grow())
                .child(meta(format!("{} selected", self.checked.len()))),
        );
        if n > 0 {
            let h = (n as f32 * 64.).min(self.height - if new { 280. } else { 202. });
            let items = uniform_list(
                "picker",
                n,
                cx.processor(move |app, range: std::ops::Range<usize>, w, cx| {
                    range
                        .map(|idx| {
                            let mut pair = row().w_full().gap(px(12.)).h(px(64.)).pb(px(8.));
                            for i in columns * idx..columns * (idx + 1) {
                                if let Some(g) = app.choices.get(i).and_then(|id| app.snap.game(id))
                                {
                                    pair = pair.child(
                                        hit(
                                            format!("Toggle {} ({i})", g.title()),
                                            Cmd::Toggle(g.id.clone()),
                                            cx,
                                        )
                                        .tab_stop(false)
                                        .when(columns == 2, |d| d.w(px(300.)))
                                        .when(columns == 1, |d| d.w_full())
                                        .h(px(56.))
                                        .px(px(10.))
                                        .gap(px(12.))
                                        .bg(rgb(0x181818))
                                        .hover(|d| d.bg(rgb(0x232323)))
                                        .when(
                                            app.navigation_focus()
                                                && app.cursor == i
                                                && app.panel_focus.is_focused(w),
                                            |d| d.border_1().border_color(rgb(ACCENT)),
                                        )
                                        .child(app.gallery.cover(g, 28., 42.))
                                        .child(
                                            col()
                                                .min_w_0()
                                                .flex_1()
                                                .gap(px(4.))
                                                .child(label(g.title().to_owned()))
                                                .child(game_source(g, 12.)),
                                        )
                                        .child(check(app.checked.contains(&g.id))),
                                    );
                                }
                            }
                            pair
                        })
                        .collect()
                }),
            )
            .size_full()
            .track_scroll(self.picker_scroll.clone());
            body = body.child(div().flex_none().h(px(h)).child(items));
        } else {
            body = body.child(meta("Add games to the library to fill this playlist."))
        }
        body.child(
            footer()
                .child(grow())
                .when(new, |d| d.child(button("Cancel", Cmd::Dismiss, false, cx)))
                .child(
                    self.save_button(if new { "Create Playlist" } else { "Done" }, cx)
                        .min_w(px(94.)),
                ),
        )
    }
    fn playlists_dialog(&self, game: Option<&str>, cx: &Cx) -> Div {
        let mut body = col().gap(px(12.));
        if let Some(g) = game.and_then(|id| self.snap.game(id)) {
            body = body.child(
                row()
                    .gap(px(11.))
                    .child(self.gallery.cover(g, 28., 42.))
                    .child(
                        col()
                            .child(label(g.title().to_owned()))
                            .child(game_source(g, 13.)),
                    ),
            );
        }
        let n = self.snap.playlists.len();
        if n > 0 {
            let edit = game.is_some();
            let stride = if edit { 52. } else { 42. };
            let items = uniform_list(
                "playlists-picker",
                n,
                cx.processor(move |app, range: std::ops::Range<usize>, w, cx| {
                    range
                        .map(|i| {
                            let p = &app.snap.playlists[i];
                            let scope = Scope::Playlist(p.id.clone());
                            let action = if edit {
                                Cmd::Toggle(p.id.clone())
                            } else {
                                Cmd::Scope(scope.clone())
                            };
                            col().w_full().h(px(stride)).child(
                                hit(format!("Playlist {}", p.name), action, cx)
                                    .w_full()
                                    .px(px(if edit { 12. } else { 4. }))
                                    .h(px(if edit { 46. } else { 42. }))
                                    .gap(px(11.))
                                    .when(edit, |d| d.bg(rgb(0x181818)))
                                    .hover(|d| d.bg(rgb(0x242424)))
                                    .when(
                                        app.navigation_focus()
                                            && app.cursor == i
                                            && app.panel_focus.is_focused(w),
                                        |d| d.border_1().border_color(rgb(ACCENT)),
                                    )
                                    .child(app.mosaic(p))
                                    .child(div().flex_1().truncate().child(p.name.clone()))
                                    .when(edit, |d| d.child(check(app.checked.contains(&p.id))))
                                    .when(!edit, |d| {
                                        d.child(meta(app.snap.count(&scope).to_string()))
                                    }),
                            )
                        })
                        .collect()
                }),
            )
            .track_scroll(self.picker_scroll.clone())
            .size_full();
            body = body.child(
                div()
                    .h(px((n as f32 * stride).min(self.height - 250.)))
                    .child(items),
            );
        } else {
            body = body.child(
                meta("Create a playlist to group games from any source.").whitespace_normal(),
            );
        }
        body.child(
            footer()
                .child(
                    hit("New Playlist", Cmd::New(game.is_some()), cx)
                        .h(px(34.))
                        .gap(px(8.))
                        .text_color(rgb(ACCENT))
                        .child(icon("plus", 16.))
                        .child("New Playlist"),
                )
                .child(grow())
                .when(n > 0 && game.is_some(), |d| {
                    d.child(self.save_button("Done", cx).min_w(px(86.)))
                }),
        )
    }
    fn editor_dialog(&self, w: &Window, cx: &Cx) -> Div {
        let compact = self.width < 592.;
        let cover_width = if compact { 72. } else { 182. };
        let edit = self.editor.game.is_some();
        let mut g = self.editor.game.clone().unwrap_or_default();
        g.prefs.cover = self.editor.cover.clone();
        let img = self.editor.cover.is_some() || g.entry.data.cover.is_some();
        let poster = col()
            .id("drop cover")
            .w(px(cover_width))
            .h(px(cover_width * 1.5))
            .flex_none()
            .rounded(px(6.))
            .bg(rgb(0x181818))
            .items_center()
            .justify_center()
            .gap(px(12.))
            .when(img, |d| {
                d.child(self.gallery.cover(&g, cover_width, cover_width * 1.5))
            })
            .when(!img, |d| {
                d.border_1()
                    .border_color(rgb(LINE))
                    .child(icon("image", 28.))
                    .when(!compact, |d| {
                        d.child(meta(if self.editor.loading {
                            "Loading…"
                        } else {
                            "Drop cover here"
                        }))
                    })
            })
            .drag_over::<ExternalPaths>(|s, _, _, _| s.border_2().border_color(rgb(ACCENT)))
            .on_drop(cx.listener(|app, files: &ExternalPaths, w, cx| {
                if let Some(path) = files.paths().first() {
                    app.picked(Pick::Cover, path.clone(), w, cx);
                    cx.notify()
                }
            }));
        let cover_actions = col()
            .items_center()
            .gap(px(10.))
            .child(
                hit("Choose Cover", Cmd::Pick(Pick::Cover), cx)
                    .gap(px(8.))
                    .h(px(28.))
                    .child(icon(if img { "image" } else { "plus" }, 16.))
                    .child(if img { "Change Cover" } else { "Choose Cover" }),
            )
            .when(self.editor.cover.is_some(), |d| {
                d.child(link("Reset cover", Cmd::ResetCover, cx))
            });
        let art = if compact {
            row().gap(px(16.))
        } else {
            col().w(px(182.)).items_center().gap(px(10.))
        };
        let art = art.child(poster).child(cover_actions);
        let mut fields = col()
            .when(!compact, |d| d.flex_1())
            .when(compact, |d| d.w_full().flex_none())
            .min_w_0()
            .gap(px(10.));
        for key in EditField::ALL {
            let k = key.label();
            let mut field = text_field(self.inputs[key.input()].clone(), k, w, cx);
            if matches!(key, EditField::Command | EditField::Directory) {
                let pick = if key == EditField::Command {
                    Pick::Exe
                } else {
                    Pick::Cwd
                };
                field = field.child(
                    tool(&format!("Choose {k}"), "folder", 16., Cmd::Pick(pick), cx).size(px(24.)),
                )
            }
            let mut header = row()
                .w_full()
                .h(px(18.))
                .flex_none()
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(rgb(0xc9c9c9))
                .child(div().flex_none().child(k));
            if let Some(mut value) = self.restore_value(key, cx) {
                let source = match g.source() {
                    Source::Manual | Source::Legacy => "original",
                    source => source.label(),
                };
                let action = format!("Use {source} value");
                if value.is_empty() {
                    value = match key {
                        EditField::Directory => "Default",
                        _ => "None",
                    }
                    .into();
                }
                let hint = format!("{k} · {action} · {value}");
                header = header.child(grow()).child(
                    hit(hint, Cmd::ResetField(key), cx)
                        .flex_initial()
                        .min_w_0()
                        .ml(px(6.))
                        .gap(px(6.))
                        .text_size(px(12.))
                        .text_color(rgb(ACCENT))
                        .hover(|s| s.text_color(rgb(MAIN)))
                        .child(div().flex_none().child(action))
                        .child(meta(format!("·  {value}")).min_w_0()),
                );
            }
            fields = fields.child(
                col()
                    .w_full()
                    .flex_none()
                    .gap(px(6.))
                    .child(header)
                    .child(field),
            );
        }
        let cmd = self.text(3, cx);
        let provider = edit
            && cmd == workflow::command(&g.entry.data.target)
            && !matches!(
                g.entry.data.target,
                Target::Manual { .. } | Target::Review(_) | Target::Unsupported
            );
        if !provider {
            fields = fields.child(
                hit("Use dedicated GPU", Cmd::Gpu, cx)
                    .group("switch")
                    .h(px(25.))
                    .child("Use dedicated GPU")
                    .child(grow())
                    .child(toggle(self.editor.gpu)),
            );
            if let Ok(args) = launch::parse_args(&cmd)
                && args.len() > 1
            {
                fields =
                    fields.child(meta(format!("Arguments  {:?}", &args[1..])).whitespace_normal())
            }
        }
        if self.command_needs_review(cx) {
            fields = fields.child(
                hit("Confirm reviewed command", Cmd::Review, cx)
                    .gap(px(8.))
                    .child(check(self.editor.reviewed))
                    .child(
                        div()
                            .flex_1()
                            .child("I reviewed this command and want to enable it"),
                    ),
            )
        }
        let mut actions = row().gap(px(10.));
        if edit {
            actions = actions.child(
                hit("Toggle hidden", Cmd::ToggleHidden, cx)
                    .gap(px(8.))
                    .child(icon("hidden", 16.))
                    .child(if self.editor.hidden {
                        "Restore Game"
                    } else {
                        "Hide Game"
                    }),
            );
        } else {
            actions = actions.child(
                hit("Import Games", Cmd::Import, cx)
                    .gap(px(8.))
                    .child(icon("download", 16.))
                    .child("Import Games"),
            );
        }
        let content = if compact {
            col()
                .w_full()
                .flex_none()
                .gap(px(16.))
                .child(fields)
                .child(art.flex_none())
        } else {
            row().items_start().gap(px(24.)).child(art).child(fields)
        };
        let confirm = row()
            .gap(px(10.))
            .child(button("Cancel", Cmd::Dismiss, false, cx))
            .child(
                self.save_button(if edit { "Save Changes" } else { "Add Game" }, cx)
                    .when(
                        self.text(1, cx).trim().is_empty() || cmd.trim().is_empty(),
                        |d| d.opacity(0.5),
                    ),
            );
        let bottom = if compact {
            footer()
                .flex_col()
                .items_end()
                .child(actions.w_full().justify_between())
                .child(confirm)
        } else {
            footer().child(actions).child(grow()).child(confirm)
        };
        col()
            .gap(px(16.))
            .child(
                div()
                    .id("editor-content")
                    .track_scroll(&cx.global::<Controls>().editor_scroll)
                    .max_h(px(self.height - if compact { 254. } else { 214. }))
                    .overflow_y_scroll()
                    .child(content),
            )
            .child(bottom)
    }

    pub fn dialog(&self, w: &Window, cx: &Cx) -> Div {
        let mut width: f32 = 420.;
        let mut body = col().gap(px(10.));
        let details = matches!(self.panel, Panel::Details);
        let docked = details && self.details_width().is_some();
        let title = match &self.panel {
            Panel::ControllerSearch { .. } => return self.search_keyboard(cx),
            Panel::Editor => {
                width = 674.;
                body = self.editor_dialog(w, cx);
                if self.editor.game.is_some() {
                    "Edit Game"
                } else {
                    "Add Game"
                }
            }
            Panel::Picker(p) => {
                width = 654.;
                body = self.picker(p.is_none(), w, cx);
                if p.is_none() {
                    "New Playlist"
                } else {
                    "Edit Games"
                }
            }
            Panel::Rail => {
                width = 268.;
                body = self.playlists_dialog(None, cx);
                "Playlists"
            }
            Panel::Memberships(id) => {
                width = 360.;
                body = self.playlists_dialog(Some(id), cx);
                "Add to Playlist"
            }
            Panel::Rename(_) => {
                body = body
                    .child(text_field(self.inputs[5].clone(), "playlist-name", w, cx))
                    .child(self.save_button("Rename", cx));
                "Rename Playlist"
            }
            Panel::Delete(p) => {
                body = body
                    .child(format!(
                        "Delete “{}”? All games stay in your library.",
                        p.name
                    ))
                    .child(
                        footer()
                            .child(grow())
                            .child(button("Cancel", Cmd::Dismiss, false, cx))
                            .child(button("Delete Playlist", Cmd::ConfirmDelete, true, cx)),
                    );
                "Delete Playlist"
            }
            Panel::Systems => {
                let system_row = |name: &str, scope: Scope, count: usize| {
                    let active = self.view.scope == scope;
                    let icon = icons::scope(&scope, 17., active);
                    hit(name, Cmd::Scope(scope), cx)
                        .h(px(38.))
                        .px(px(10.))
                        .gap(px(10.))
                        .when(active, |d| d.bg(rgb(ACTIVE)))
                        .hover(move |s| s.bg(rgb(if active { 0x462022 } else { 0x262626 })))
                        .child(icon)
                        .child(label(name.to_owned()).flex_1().min_w_0())
                        .child(meta(count.to_string()))
                };
                let all = Scope::Source(Source::RetroArch);
                body = body
                    .gap(px(2.))
                    .child(system_row(
                        "All RetroArch games",
                        all.clone(),
                        self.snap.count(&all),
                    ))
                    .children(self.snap.platforms().iter().map(|(name, count)| {
                        system_row(system_name(name), Scope::Platform(name.clone()), *count)
                    }));
                "RetroArch systems"
            }
            Panel::More => {
                width = 318.;
                body = body.gap(px(2.));
                if let Some(g) = self.selected() {
                    body = body
                        .child(menu("Game Details", Cmd::Details, cx))
                        .when(!g.prefs.hidden, |d| {
                            d.child(menu("Add to Playlist", Cmd::Memberships, cx))
                        })
                        .child(menu("Edit Game", Cmd::Edit, cx))
                        .child(menu(
                            if g.prefs.hidden {
                                "Restore Game"
                            } else {
                                "Hide Game"
                            },
                            Cmd::Hidden,
                            cx,
                        ))
                        .child(menu("Rescan or locate source", Cmd::ManageSources, cx));
                }
                if self.playlist().is_some() {
                    body = body
                        .child(menu("Edit Games", Cmd::EditGames, cx))
                        .child(menu("Search Playlist", Cmd::Search, cx))
                        .child(menu("Rename Playlist", Cmd::Rename, cx))
                        .child(menu("Delete Playlist", Cmd::Delete, cx).text_color(rgb(ACCENT)));
                }
                if !self.snap.platforms().is_empty() {
                    body = body.child(menu("RetroArch systems", Cmd::Systems, cx))
                }
                if self.db.can_undo() {
                    body = body.child(menu("Undo Import", Cmd::Undo, cx))
                }
                "More actions"
            }
            Panel::Details => {
                width = self
                    .details_width()
                    .unwrap_or_else(|| 542_f32.min(self.width - 24.));
                if let Some(g) = self.selected() {
                    let inner = width - if docked { 1. } else { 2. };
                    body = body.flex_1().min_h_0().child(self.details(g, inner, cx));
                }
                "Game Details"
            }
            Panel::Help => {
                width = 490.;
                let shortcut = |prompt: Div, action: &'static str| {
                    row()
                        .child(
                            prompt
                                .w(px(if self.width < 470. { 119. } else { 160. }))
                                .flex_none(),
                        )
                        .child(meta(action))
                };
                if self.using_pad() {
                    if self.height < 560. {
                        body = body.gap(px(3.));
                    }
                    let contextual = |key, context: &'static str| {
                        row()
                            .gap(px(7.))
                            .child(self.pad_key(key))
                            .child(label(context))
                    };
                    let shoulders = row()
                        .gap(px(5.))
                        .child(pad_key("LB"))
                        .child(meta("/"))
                        .child(pad_key("RB"));
                    body = body.child(shortcut(label("D-pad / Stick"), "Move selection"));
                    if self.controller.touchpads {
                        body = body.child(shortcut(label("Touchpad"), "Swipe to navigate"));
                    }
                    if self.controller.connection == gamepad::Connection::SteamInput {
                        let control = if self.controller.touchpads {
                            "Pad clicks"
                        } else {
                            "Touchpads"
                        };
                        body = body.child(shortcut(label(control), "Steam Input layout"));
                    }
                    for (prompt, action) in [
                        (self.pad_key("A"), "Play or select"),
                        (self.pad_key("B"), "Sidebar, back or clear"),
                        (self.pad_key("X"), "Game details"),
                        (self.pad_key("Y"), "Edit playlists"),
                        (shoulders, "Previous or next section"),
                        (pad_key("LT"), "Search games"),
                        (pad_key("RT"), "Sort games"),
                        (pad_key("View"), "Controller shortcuts"),
                        (pad_key("Menu"), "Settings"),
                        (contextual("A", "in a picker"), "Toggle a choice"),
                        (contextual("Y", "in Playlists"), "New Playlist"),
                        (contextual("Menu", "in a form"), "Save or import"),
                        (contextual("Y", "in Import"), "Add a source folder"),
                        (label("Left at edge"), "Focus sidebar"),
                        (label("Right in sidebar"), "Return to game"),
                        (contextual("X", "in Details"), "Toggle favorite"),
                        (contextual("Y", "in Details"), "More actions"),
                    ] {
                        body = body.child(shortcut(row().child(prompt), action));
                    }
                    "Controller shortcuts"
                } else {
                    for (keys, action) in [
                        ("Ctrl K", "Search"),
                        ("Arrows / Enter", "Select / Play"),
                        ("Ctrl B", "Toggle sidebar"),
                        ("Ctrl 1 / 2", "Grid / List"),
                        ("Ctrl D", "Game Details"),
                        ("Ctrl N / I / E", "Add / Import / Edit"),
                        ("Ctrl F / H", "Favorite / Hide or restore"),
                        ("Ctrl Shift N", "New Playlist"),
                        ("Ctrl P", "Add to Playlist"),
                        ("Alt ↑ / ↓", "Move playlist entry"),
                        ("Arrows / Space", "Choose / Toggle in a picker"),
                        ("Ctrl Enter", "Save or import"),
                        ("Ctrl Z", "Undo removal or import"),
                        ("Esc", "Dismiss or clear search"),
                    ] {
                        body = body.child(shortcut(label(keys), action));
                    }
                    "Keyboard shortcuts"
                }
            }
            Panel::Settings => {
                width = 560.;
                body = self.settings(cx);
                "Settings"
            }
            Panel::ManageSources => {
                width = 674.;
                let Some(draft) = &self.manage else {
                    return div();
                };
                body = self.manage_sources(draft, cx);
                "Manage Sources"
            }
            Panel::Sources => {
                body = body
                    .children(Source::SCANNABLE.map(|s| menu(s.label(), Cmd::AddProfile(s), cx)));
                "Add source folder"
            }
            Panel::Undo(changed) => {
                width = 540.;
                body=body.child(format!("{} imported games were changed, played or added to a playlist. Undo removes the other games in this import.",changed.len()))
                    .child(meta(changed.iter().filter_map(|id|self.snap.game(id)).filter(|g|!g.prefs.hidden).map(Game::title).collect::<Vec<_>>().join(", ")).whitespace_normal())
                    .child(footer().flex_wrap().child(button("Cancel",Cmd::Dismiss,false,cx)).child(grow()).child(button("Remove all",Cmd::UndoConfirm(false),false,cx)).child(button("Keep changed",Cmd::UndoConfirm(true),true,cx)));
                "Undo Import"
            }
            Panel::Busy => {
                body = body.child("Checking the library…").child(button(
                    "Cancel",
                    Cmd::Dismiss,
                    false,
                    cx,
                ));
                "Copy Library"
            }
            Panel::Legacy(p) => {
                width = 550.;
                body = body
                    .child(label(format!("Cartridges format {}", p.version)))
                    .child(format!(
                        "{} ready   ·   {} already copied   ·   {} conflicts",
                        p.ready, p.known, p.conflicts
                    ))
                    .child(format!(
                        "{} unsupported   ·   {} malformed   ·   {} need launch review",
                        p.unsupported, p.malformed, p.review
                    ))
                    .child(
                        col()
                            .id("issues")
                            .max_h(px(192.))
                            .overflow_y_scroll()
                            .children(p.issues.iter().map(|s| meta(s.clone()).whitespace_normal())),
                    )
                    .child(
                        footer()
                            .child(grow())
                            .child(button("Cancel", Cmd::Dismiss, false, cx))
                            .child(button("Copy Library", Cmd::ConfirmMigration, true, cx)),
                    );
                "Preview Copy"
            }
            Panel::Sort | Panel::None => return div(),
        };
        let managing = matches!(self.panel, Panel::ManageSources);
        let wrap = col()
            .id("dialog")
            .occlude()
            .track_focus(&self.panel_focus)
            .w(px(width.min(self.width - 24.)))
            .bg(rgb(0x111111))
            .when(docked, |d| {
                d.h_full().border_l_1().border_color(rgb(ACCENT))
            })
            .when(!docked, |d| {
                d.max_h(px(self.height - 24.))
                    .when(details, |d| d.h(px(640.)))
                    .border_1()
                    .border_color(rgb(0x474747))
                    .rounded(px(10.))
                    .shadow_xl()
            })
            .overflow_hidden()
            .child(
                row()
                    .h(px(if docked {
                        DETAILS_HEADER
                    } else if managing {
                        64.
                    } else {
                        60.
                    }))
                    .px(px(20.))
                    .border_b_1()
                    .border_color(rgb(0x333333))
                    .flex_none()
                    .child(
                        label(title)
                            .text_size(px(18.))
                            .line_height(px(26.))
                            .font_weight(FontWeight::BOLD),
                    )
                    .child(grow())
                    .when(!self.using_pad(), |d| {
                        d.child(tool("Close", "x", 19., Cmd::Dismiss, cx))
                    })
                    .when(self.using_pad(), |d| {
                        d.gap(px(7.))
                            .when(details, |d| {
                                let favorite = self.selected().is_some_and(|g| g.prefs.favorite);
                                let name = if favorite { "Unfavorite" } else { "Favorite" };
                                let narrow = width < 396.;
                                d.child(
                                    hit(name, Cmd::Favorite, cx)
                                        .gap(px(5.))
                                        .child(self.pad_key("X"))
                                        .when(narrow, |d| {
                                            d.child(icon(
                                                if favorite { "barheart" } else { "emptyheart" },
                                                15.,
                                            ))
                                        })
                                        .when(!narrow, |d| d.child(meta(name))),
                                )
                                .child(
                                    hit("More actions", Cmd::More, cx)
                                        .gap(px(5.))
                                        .child(self.pad_key("Y"))
                                        .when(narrow, |d| d.child(icon("more", 15.)))
                                        .when(!narrow, |d| d.child(meta("More"))),
                                )
                            })
                            .when(
                                self.width >= 450.
                                    && matches!(
                                        self.panel,
                                        Panel::Settings | Panel::More | Panel::Systems
                                    ),
                                |d| d.child(self.pad_key("A")).child(meta("Select")),
                            )
                            .child(
                                hit("Close", Cmd::Dismiss, cx)
                                    .size(px(32.))
                                    .justify_center()
                                    .child(self.pad_key("B")),
                            )
                    }),
            )
            .when(!self.error.is_empty(), |d| {
                d.child(
                    div()
                        .px(px(20.))
                        .pt(px(10.))
                        .text_color(rgb(ACCENT))
                        .child(self.error.clone()),
                )
            })
            .child(if details {
                body.into_any_element()
            } else {
                div()
                    .id(SharedString::from(format!("dialog-body-{title}")))
                    .track_scroll(&cx.global::<Controls>().dialog_scroll)
                    .py(px(match self.panel {
                        Panel::Memberships(_) => 10.,
                        Panel::Rail => 6.,
                        Panel::ManageSources if self.height <= 540. => 6.,
                        _ => 16.,
                    }))
                    .px(px(20.))
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body)
                    .into_any_element()
            })
            .when(managing, |d| d.child(self.sources_footer(cx)));
        row()
            .absolute()
            .inset_0()
            .occlude()
            .when(!docked, |d| d.justify_center())
            .when(docked, |d| {
                d.justify_end()
                    .pt(px(TOOLBAR_HEIGHT))
                    .pb(fluid_ui::FOOTER_HEIGHT)
            })
            .bg(rgba(0x000000a0))
            .child(wrap)
    }
}
impl Launcher {
    fn scan_left(&self) -> f32 {
        let width = self.content_width();
        (width * 0.45).clamp(260., 432.)
    }
    pub fn import_columns(&self) -> usize {
        let width = self.content_width();
        if self.width < 600. {
            return 1;
        }
        (((width - self.scan_left() - 104.) + 16.) / 166.)
            .floor()
            .max(1.) as usize
    }
    fn source_rows(&self, imp: &Import, managing: bool, cx: &Cx) -> Div {
        let compact = self.width < 600.;
        let mut list = col()
            .border_1()
            .border_color(rgb(LINE))
            .rounded(px(8.))
            .bg(rgb(0x121212));
        for (i, p) in imp.profiles.iter().enumerate() {
            let scan = imp.scans.iter().find(|s| s.profile.id == p.id);
            let name = p.source.label();
            let issue = scan.filter(|s| p.enabled && (s.error.is_some() || !s.invalid.is_empty()));
            let subtitle = if let Some(s) = issue.filter(|_| managing) {
                let kept = self
                    .snap
                    .games
                    .iter()
                    .filter(|g| g.entry.profile == p.id && !g.prefs.hidden)
                    .count();
                let problem = if s.error.is_some() {
                    "Folder unavailable".to_string()
                } else {
                    format!("{} invalid or unreadable", s.invalid.len())
                };
                let detail = match kept {
                    0 => problem,
                    1 if compact => "1 game kept".into(),
                    _ if compact => format!("{kept} games kept"),
                    1 => format!("{problem}  ·  1 game kept in your library"),
                    _ => format!("{problem}  ·  {kept} games kept in your library"),
                };
                meta(detail).text_color(rgb(0xf1b071))
            } else if !p.enabled && self.discovery.denied.contains(&p.id) {
                meta("Access denied · Choose Folder to reconnect").text_color(rgb(0xf1b071))
            } else if p.root.as_os_str().is_empty() {
                meta(if imp.loading {
                    "Checking folder…"
                } else {
                    "Choose a folder"
                })
            } else {
                meta(p.root.to_string_lossy().into_owned())
            };
            let info = row()
                .px(px(13.))
                .h(px(if compact && managing {
                    46.
                } else if compact {
                    50.
                } else {
                    66.
                }))
                .flex_none()
                .gap(px(12.))
                .when(i > 0, |d| d.border_t_1().border_color(rgb(LINE)))
                .child(source_icon(p.source))
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(3.))
                        .child(label(name))
                        .child(subtitle),
                )
                .child(tool(
                    &format!("Choose {name} folder ({i})"),
                    "folder",
                    16.,
                    Cmd::Pick(Pick::Root(p.id.clone())),
                    cx,
                ))
                .child(
                    hit(
                        format!("Enable {name} ({i})"),
                        Cmd::Enable(p.id.clone()),
                        cx,
                    )
                    .group("switch")
                    .h(px(32.))
                    .child(toggle(p.enabled)),
                );
            list = list.child(info);
            if let Some(scan) = issue.filter(|_| !managing) {
                if let Some(reason) = &scan.error {
                    list = list.child(
                        col()
                            .px(px(14.))
                            .pb(px(6.))
                            .child(
                                meta(reason.clone())
                                    .text_color(rgb(ACCENT))
                                    .whitespace_normal(),
                            )
                            .child(
                                row()
                                    .gap(px(12.))
                                    .child(link(
                                        "Choose Folder",
                                        Cmd::Pick(Pick::Root(p.id.clone())),
                                        cx,
                                    ))
                                    .child(link("Retry", Cmd::Retry(p.id.clone()), cx)),
                            ),
                    );
                }
                if !scan.invalid.is_empty() {
                    list = list.child(
                        col()
                            .p(px(10.))
                            .child(
                                row()
                                    .gap(px(10.))
                                    .child(label(format!("{} invalid", scan.invalid.len())))
                                    .child(link("Retry", Cmd::Retry(p.id.clone()), cx)),
                            )
                            .children(
                                scan.invalid
                                    .iter()
                                    .map(|e| meta(e.clone()).whitespace_normal()),
                            ),
                    )
                }
            }
        }
        list
    }

    fn manage_sources(&self, draft: &Import, cx: &Cx) -> Div {
        let compact = self.width < 500.;
        let title = if compact {
            "Add games automatically"
        } else {
            "Add installed games automatically"
        };
        let explanation = if compact {
            "Applies to enabled sources."
        } else {
            "New games from enabled sources appear in your library as you install them."
        };
        let automatic = hit("Add installed games automatically", Cmd::AutoAdd, cx)
            .group("switch")
            .justify_between()
            .w_full()
            .gap(px(12.))
            .min_h(px(48.))
            .child(
                col()
                    .gap(px(4.))
                    .min_w_0()
                    .child(label(title).text_size(px(14.)))
                    .child(meta(explanation)),
            )
            .child(toggle(draft.auto_add));
        let folders = row()
            .child(label("Source folders").text_color(rgb(MUTED)))
            .child(grow())
            .when(draft.loading, |d| d.child(meta("Checking…")))
            .child(tool("Add source folder", "navplus", 18., Cmd::Sources, cx));
        let mut body = col()
            .w_full()
            .gap(px(if compact { 6. } else { 14. }))
            .child(automatic)
            .child(
                col()
                    .gap(px(2.))
                    .flex_none()
                    .child(folders)
                    .child(self.source_rows(draft, true, cx)),
            );
        for scan in &draft.scans {
            let p = &scan.profile;
            if !p.enabled {
                continue;
            }
            if let Some(reason) = scan.error.as_ref().or_else(|| scan.invalid.first()) {
                let detail = if reason.starts_with("Source folder unavailable") {
                    if compact {
                        format!("Reconnect {} or choose a new folder.", p.source.label())
                    } else {
                        format!(
                            "Reconnect the drive or choose a new folder for {}.",
                            p.source.label()
                        )
                    }
                } else {
                    format!("{} · {reason}", p.source.label())
                };
                body = body.child(
                    row()
                        .gap(px(10.))
                        .flex_none()
                        .child(
                            div()
                                .text_color(rgb(MUTED))
                                .text_size(px(12.))
                                .line_height(px(18.))
                                .flex_1()
                                .min_w_0()
                                .child(detail),
                        )
                        .child(
                            hit(
                                format!("Retry {} folder", p.source.label()),
                                Cmd::Retry(p.id.clone()),
                                cx,
                            )
                            .h(px(32.))
                            .gap(px(8.))
                            .px(px(14.))
                            .bg(rgb(0x232323))
                            .hover(|d| d.bg(rgb(LINE)))
                            .child(icon("refresh", 16.))
                            .child(label("Retry")),
                        ),
                );
            }
        }
        if let Some(message) = &draft.reconnected {
            body = body.child(
                row()
                    .gap(px(8.))
                    .min_h(px(32.))
                    .flex_none()
                    .child(icon("success", 15.))
                    .child(
                        div()
                            .text_color(rgb(MUTED))
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .flex_1()
                            .child(message.clone()),
                    ),
            );
        }
        body
    }

    fn sources_footer(&self, cx: &Cx) -> Div {
        let compact = self.width < 500.;
        footer()
            .bg(rgb(0x151515))
            .px(px(if compact { 12. } else { 21. }))
            .pb(px(16.))
            .when(compact, |d| d.gap(px(6.)).flex_wrap())
            .child(link("Review Games", Cmd::Import, cx))
            .child(grow())
            .child(button("Cancel", Cmd::Dismiss, false, cx).when(compact, |d| d.px(px(10.))))
            .child(
                button("Done", Cmd::Save, true, cx)
                    .w(px(if compact { 62. } else { 86. }))
                    .when(self.manage.as_ref().is_some_and(|d| d.loading), |d| {
                        d.opacity(0.5)
                    }),
            )
    }

    pub fn import_view(&self, imp: &Import, cx: &Cx) -> Div {
        let compact = self.width < 600.;
        let count = imp.count();
        let n = imp.choices.len();
        let cols = self.import_columns();
        let sources = imp
            .choices
            .iter()
            .map(|(c, _)| c.source)
            .collect::<std::collections::HashSet<_>>()
            .len();
        let mut left = col()
            .gap(px(2.))
            .when(!compact, |d| d.w(px(self.scan_left())).flex_none().h_full())
            .when(compact, |d| d.w_full().flex_1().min_h_0());
        left = left.child(
            row()
                .flex_none()
                .child(label("Sources").text_color(rgb(MUTED)))
                .child(grow())
                .when(compact, |d| {
                    d.child(link("Add manually", Cmd::Add, cx)).gap(px(12.))
                })
                .when(self.using_pad(), |d| d.child(self.pad_key("Y")))
                .child(tool("Add source folder", "navplus", 18., Cmd::Sources, cx)),
        );
        let list = self.source_rows(imp, false, cx);
        let mut scroller = col()
            .id("sources")
            .overflow_y_scroll()
            .min_h_0()
            .flex_1()
            .gap(px(16.))
            .child(list.flex_none());
        if !imp.unavailable.is_empty() {
            scroller = scroller
                .child(label(format!("Unavailable ({})", imp.unavailable.len())))
                .children(imp.unavailable.iter().map(|s| meta(s.clone())))
        }
        left = left.child(scroller).when(!compact, |d| {
            d.child(row().gap(px(8.)).child(meta("Missing a game?")).child(link(
                "Add it manually",
                Cmd::Add,
                cx,
            )))
        });
        let mut right = col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .when(!compact, |d| d.h_full())
            .gap(px(2.))
            .child(
                row()
                    .h(px(32.))
                    .flex_none()
                    .child(label("New games").text_color(rgb(MUTED)))
                    .child(grow())
                    .child(link(
                        if count == n && n > 0 {
                            "Deselect all"
                        } else {
                            "Select all"
                        },
                        Cmd::MarkAll,
                        cx,
                    )),
            );
        if n == 0 {
            right = right.child(meta(if imp.loading {
                "Scanning local sources…"
            } else {
                "No new games found"
            }))
        } else {
            let rows = uniform_list(
                if compact { "preview-mobile" } else { "preview" },
                n.div_ceil(cols),
                cx.processor(move |app, range: std::ops::Range<usize>, _, cx| {
                    let Some(imp) = &app.import else {
                        return vec![];
                    };
                    range
                        .map(|idx| {
                            row()
                                .w_full()
                                .items_start()
                                .gap(px(16.))
                                .h(px(if compact { 56. } else { 271. }))
                                .children(
                                    (idx * cols..((idx + 1) * cols).min(imp.choices.len())).map(
                                        |i| {
                                            let (c, on) = &imp.choices[i];
                                            let item = hit(
                                                format!("{} ({i})", c.data.title),
                                                Cmd::Mark(i),
                                                cx,
                                            )
                                            .tab_stop(false)
                                            .when(app.cursor == i && app.navigation_focus(), |d| {
                                                d.border_1().border_color(rgb(ACCENT))
                                            })
                                            .when(!*on, |d| d.opacity(0.55));
                                            if compact {
                                                return item
                                                    .w_full()
                                                    .h(px(52.))
                                                    .px(px(8.))
                                                    .gap(px(10.))
                                                    .bg(rgb(0x181818))
                                                    .hover(|s| s.bg(rgb(0x232323)))
                                                    .child(app.gallery.candidate(c, 28., 42.))
                                                    .child(
                                                        col()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .child(label(c.data.title.clone()))
                                                            .child(source(c.source, 12.)),
                                                    )
                                                    .child(check(*on));
                                            }
                                            item.flex_col()
                                                .w(px(150.))
                                                .h(px(251.))
                                                .gap(px(7.))
                                                .child(app.gallery.candidate(c, 150., 225.))
                                                .child(
                                                    row()
                                                        .w_full()
                                                        .gap(px(6.))
                                                        .child(check(*on))
                                                        .child(label(c.data.title.clone()).flex_1())
                                                        .child(icons::entry(c, 13., false)),
                                                )
                                        },
                                    ),
                                )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(self.picker_scroll.clone())
            .size_full();
            right = right.child(div().min_h_0().flex_1().child(rows));
        }
        col()
            .size_full()
            .child(
                top()
                    .when(compact, |d| {
                        d.h(px(70.)).px(px(12.)).gap(px(8.)).child(tool(
                            "Expand sidebar",
                            "open",
                            16.,
                            Cmd::Sidebar,
                            cx,
                        ))
                    })
                    .child(
                        col()
                            .gap(px(4.))
                            .min_w_0()
                            .child(
                                heading("Import Games")
                                    .when(compact, |d| d.text_size(px(20.)).line_height(px(24.))),
                            )
                            .child(meta(if imp.loading {
                                "Scanning…".into()
                            } else {
                                format!("{n} new games across {sources} sources")
                            })),
                    )
                    .child(grow())
                    .child(
                        hit("Scan Again", Cmd::Scan, cx)
                            .bg(rgb(0x222222))
                            .h(px(34.))
                            .gap(px(8.))
                            .px(px(14.))
                            .child(icon("refresh", 16.))
                            .when(self.using_pad() && n == 0 && !imp.loading, |d| {
                                d.child(self.pad_key("A"))
                            })
                            .when(!compact, |d| d.child(label("Scan Again"))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(compact, |d| d.flex_col().px(px(16.)).py(px(8.)).gap(px(8.)))
                    .when(!compact, |d| {
                        d.flex_row()
                            .items_start()
                            .px(px(22.))
                            .py(px(20.))
                            .gap(px(30.))
                    })
                    .child(left)
                    .when(!compact, |d| {
                        d.child(div().w(px(1.)).h_full().bg(rgb(0x282828)))
                    })
                    .child(right),
            )
            .child(
                bottom()
                    .when(compact, |d| d.px(px(12.)).h(px(58.)).gap(px(8.)))
                    .when(!compact, |d| d.child(icon("success", 15.)))
                    .when(!compact || !self.using_pad(), |d| {
                        d.child(meta(
                            if compact || (self.using_pad() && self.content_width() < 980.) {
                                format!("{} known", imp.known)
                            } else {
                                format!("{} games already in your library", imp.known)
                            },
                        ))
                    })
                    .child(grow())
                    .when(
                        self.using_pad() && n > 0 && !imp.loading && self.content_width() >= 850.,
                        |d| {
                            d.child(self.pad_key("A"))
                                .child(label("Toggle"))
                                .child(self.pad_key("X"))
                                .child(label("Toggle all"))
                        },
                    )
                    .child(
                        button("Cancel", Cmd::Dismiss, false, cx)
                            .when(self.using_pad(), |d| d.gap(px(6.)).child(self.pad_key("B"))),
                    )
                    .child(
                        button(
                            if count == 0 {
                                "Apply Scan".into()
                            } else if compact {
                                format!("Import ({count})")
                            } else {
                                format!("Import {count} Games")
                            },
                            Cmd::Commit,
                            true,
                            cx,
                        )
                        .when(self.using_pad(), |d| d.gap(px(6.)).child(pad_key("Menu")))
                        .when(imp.loading, |d| d.opacity(0.5)),
                    ),
            )
    }
}
fn source_icon(s: Source) -> Div {
    row().size(px(18.)).child(icons::source(s, 16., false))
}
