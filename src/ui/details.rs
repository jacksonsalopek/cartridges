//! Game Details shares its content and scroll position between the Gallery
//! and the reading dialog used in playlists and narrow windows.
use super::*;

const PADDING: f32 = 20.;
const FOCUSED_PADDING: f32 = 12.;
const SMALL: f32 = 540.;

fn cover_width(width: f32) -> f32 {
    if width < SMALL { 80. } else { 112. }
}

fn cover_height(width: f32) -> f32 {
    cover_width(width) * 1.5
}

pub(crate) fn fitted_height(width: f32, focused: bool) -> f32 {
    let inset = if focused {
        DETAILS_HEADER + 2. * FOCUSED_PADDING
    } else {
        2. * PADDING
    };
    cover_height(width) + inset
}

fn launch_setting(glyph: &'static str, name: &'static str, value: String) -> Div {
    row()
        .flex_none()
        .gap(px(12.))
        .child(fluid_ui::glyph(glyph, 17., MUTED))
        .child(
            col().flex_1().gap(px(2.)).child(meta(name)).child(
                label(if value.is_empty() {
                    "Default".into()
                } else {
                    value
                })
                .font_weight(FontWeight::NORMAL),
            ),
        )
}

fn launch_settings(game: &Game, cx: &Cx) -> Div {
    let target = game.target();
    col()
        .flex_none()
        .rounded(px(10.))
        .bg(rgba(0xffffff09))
        .border_1()
        .border_color(rgba(0xffffff1c))
        .px(px(16.))
        .pt(px(10.))
        .pb(px(14.))
        .gap(px(12.))
        .child(
            row()
                .child(label("Launch settings").text_size(px(14.)))
                .child(grow())
                .child(
                    hit("Edit launch settings", Cmd::Edit, cx)
                        .h(px(28.))
                        .px(px(8.))
                        .gap(px(6.))
                        .bg(rgba(0xffffff0e))
                        .hover(|s| s.bg(rgb(LINE)))
                        .child(fluid_ui::glyph("icons/edit.svg", 14., MAIN))
                        .child(label("Edit").text_size(px(12.))),
                ),
        )
        .child(div().h(px(1.)).bg(rgba(0xffffff1a)))
        .child(launch_setting(
            "icons/terminal.svg",
            "Command",
            workflow::command(target),
        ))
        .child(launch_setting(
            "icons/directory.svg",
            "Working directory",
            workflow::cwd(target),
        ))
        .when(matches!(target, Target::Manual { .. }), |d| {
            d.child(
                row()
                    .child(meta("Use dedicated GPU"))
                    .child(grow())
                    .child(label(if game.prefs.gpu { "On" } else { "Off" })),
            )
        })
}

fn heading(game: &Game, small: bool) -> Div {
    let data = &game.entry.data;
    let metadata = [
        game.developer().to_owned(),
        data.platform
            .as_deref()
            .map(system_name)
            .unwrap_or_default()
            .to_owned(),
        data.year.map(|n| n.to_string()).unwrap_or_default(),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("   ·   ");
    col()
        .gap(px(5.))
        .child(
            row()
                .gap(px(6.))
                .child(icons::source(game.source(), 15., true))
                .child(
                    label(game.source().label())
                        .text_size(px(12.))
                        .text_color(rgb(ACCENT)),
                ),
        )
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .text_size(px(if small { 21. } else { 27. }))
                .line_height(px(if small { 27. } else { 34. }))
                .child(game.title().to_owned()),
        )
        .when(!metadata.is_empty(), |d| {
            d.child(div().text_color(rgb(0xc4c4c4)).child(metadata))
        })
}

fn description(game: &Game) -> Option<Div> {
    let text = &game.entry.data.description;
    (!text.is_empty()).then(|| {
        div()
            .flex_none()
            .line_height(px(21.))
            .text_color(rgb(0xd5d5d5))
            .child(text.clone())
    })
}

impl Launcher {
    fn expanded_details(&self, game: &Game, width: f32, cx: &Cx) -> Div {
        let small = width < SMALL;
        let wide = width >= 760.;
        let gap = if small { 14. } else { 22. };
        let summary = col()
            .flex_1()
            .min_h(px(cover_height(width)))
            .justify_center()
            .gap(px(14.))
            .child(heading(game, small))
            .when(!small, |d| d.children(description(game)));
        // A focused pane has its own header. Otherwise keep the grip clear
        // of scrolling text, including when a setting receives Tab focus.
        let (top, bottom) = if matches!(self.panel, Panel::Details) {
            // The focused panel includes its 1 px top border in the height.
            (FOCUSED_PADDING - 1., FOCUSED_PADDING)
        } else {
            (PADDING - GRIP_INSET, PADDING)
        };
        let mut content = col()
            .flex_grow()
            .flex_shrink_0()
            .justify_center()
            .px(px(if small { 16. } else { 22. }))
            .pt(px(top))
            .pb(px(bottom))
            .gap(px(PADDING));
        let info = row()
            .items_start()
            .gap(px(gap))
            .child(
                self.gallery
                    .cover(game, cover_width(width), cover_height(width))
                    .shadow_lg(),
            )
            .child(summary);
        let settings = launch_settings(game, cx);
        if wide {
            content.child(info.child(settings.w(px((width * 0.35).clamp(282., 480.)))))
        } else {
            content = content.child(info);
            if small {
                content = content.children(description(game));
            }
            content.child(settings)
        }
    }

    pub fn details(&self, game: &Game, width: f32, cx: &Cx) -> Div {
        let controls = cx.global::<Controls>();
        let mut current = controls.detail_game.borrow_mut();
        if current.as_ref() != Some(&game.id) {
            controls.detail_scroll.set_offset(Default::default());
            *current = Some(game.id.clone());
        }
        let docked = self.can_dock_details();
        let content = col()
            .id("details")
            .track_focus(&self.detail_content_focus)
            .when(docked && !matches!(self.panel, Panel::Details), |d| {
                d.mt(px(GRIP_INSET))
            })
            .track_scroll(&controls.detail_scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .w_full();
        let content = if docked {
            content.child(self.expanded_details(game, width, cx))
        } else {
            let banner_game = self
                .fixture
                .as_deref()
                .and_then(|root| fixture::banner(root, game))
                .map(|path| {
                    let mut banner = game.clone();
                    banner.entry.data.cover = Some(path);
                    banner
                });
            content
                .child(
                    self.gallery
                        .cover(banner_game.as_ref().unwrap_or(game), width, 160.)
                        .rounded_none(),
                )
                .child(
                    col()
                        .flex_shrink_0()
                        .p(px(if width < 400. { 16. } else { 22. }))
                        .gap(px(16.))
                        .child(heading(game, width < 400.))
                        .children(description(game))
                        .child(launch_settings(game, cx)),
                )
        };
        col()
            .relative()
            .flex_1()
            .min_h_0()
            .when(matches!(self.panel, Panel::Details), |d| {
                d.bg(rgb(NAV))
                    .when(docked, |d| d.children(self.gallery.backdrop(game, 1.)))
            })
            .child(content)
            .child(fluid_ui::vertical_scrollbar(
                "details-scrollbar",
                controls.detail_scroll.clone(),
                rgb(LINE),
                rgb(ACCENT),
            ))
    }
}
