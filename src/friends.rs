//! The design preview supplies the only snapshot. There is no live provider.
use super::*;
use cartridges::presence::{Activity, Friend};
use ui::*;

fn avatar(friend: &Friend, diameter: f32) -> Div {
    let base = row()
        .size(px(diameter))
        .flex_none()
        .rounded_full()
        .bg(rgb(LINE))
        .justify_center();
    if let Some(bytes) = &friend.avatar {
        let image = Image::from_bytes(ImageFormat::Png, bytes.clone());
        base.child(img(Arc::new(image)).size_full().rounded_full())
    } else {
        base.child(label(friend.name.chars().take(1).collect::<String>()))
    }
}

impl Launcher {
    pub fn activity(&self) -> Option<Activity<'_>> {
        let game = self.selected()?;
        if self.fixture.is_none() || game.prefs.hidden || game.source() != Source::Steam {
            return None;
        }
        let Target::Steam(id) = game.target() else {
            return None;
        };
        self.friends.activity("Steam", id, now())
    }

    fn friend_row(&self, friend: &Friend, other: bool) -> Div {
        let mut item = row()
            .h(px(40.))
            .px(px(14.))
            .gap(px(10.))
            .child(avatar(friend, 26.))
            .child(label(friend.name.clone()));
        if other {
            let title = self
                .snap
                .games
                .iter()
                .find(|game| {
                    !game.prefs.hidden
                        && game.source() == Source::Steam
                        && matches!(game.target(), Target::Steam(id) if id == &friend.game)
                })
                .map_or("Other game", Game::title);
            item = item.child(grow()).child(meta(title.to_owned()));
        }
        item
    }

    pub fn friends_control(&self, game: &Game, activity: Activity<'_>, cx: &Cx) -> Div {
        let open = self.friends_open.as_ref() == Some(&game.id);
        let count = activity.matches.len();
        let text = format!(
            "{count} {} in-game",
            if count == 1 { "friend" } else { "friends" }
        );
        let mut stack = row();
        for (i, friend) in activity.matches.iter().take(2).enumerate().rev() {
            stack = stack.child(
                avatar(friend, 24.)
                    .when(i == 1, |d| d.ml(px(16.)))
                    .when(i == 0 && count > 1, |d| d.absolute().left_0()),
            );
        }
        let mut control = row().relative().flex_none().child(
            hit(format!("{text} · Steam friends"), Cmd::Friends, cx)
                .w(px(186.))
                .h(px(34.))
                .gap(px(8.))
                .justify_center()
                .when(open, |d| d.bg(rgb(0x222222)))
                .hover(|d| d.bg(rgb(0x222222)))
                .child(stack.relative())
                .child(meta(text).text_color(rgb(MAIN)))
                .child(icon("down", 14.)),
        );
        if open {
            let popup = col()
                .id("friends-popover")
                .occlude()
                .absolute()
                .left(px(-54.))
                .bottom(px(54.))
                .w(px(294.))
                .bg(rgb(0x151515))
                .border_1()
                .border_color(rgb(0x464646))
                .rounded(px(8.))
                .shadow_lg()
                .pb(px(4.))
                .child(
                    row()
                        .h(px(44.))
                        .px(px(12.))
                        .gap(px(8.))
                        .border_b_1()
                        .border_color(rgb(LINE))
                        .child(icon("steam", 16.))
                        .child(label("Steam friends"))
                        .child(grow())
                        .child(tool("Dismiss friends", "x", 16., Cmd::Friends, cx)),
                )
                .child(
                    meta(format!("Playing {}", game.title()))
                        .px(px(14.))
                        .mt(px(8.))
                        .h(px(18.)),
                )
                .children(activity.matches.iter().map(|f| self.friend_row(f, false)))
                .when(!activity.others.is_empty(), |d| {
                    d.child(meta("Other games").px(px(14.)).mt(px(8.)).h(px(18.)))
                        .children(activity.others.iter().map(|f| self.friend_row(f, true)))
                });
            control = control.child(popup);
        }
        control
    }
}
