//! Source and system marks share GPUI's SVG alpha masks. The same shape is
//! used at every size and in both states, including the collapsed sidebar.
use crate::ui::{ACCENT, MUTED, system_name};
use cartridges::model::{Candidate, Game, Scope, Source};
use gpui::{Styled, Svg, px, rgb, svg};

fn mark(path: &'static str, size: f32, active: bool) -> Svg {
    svg()
        .path(path)
        .size(px(size))
        .flex_none()
        .text_color(rgb(if active { ACCENT } else { MUTED }))
}

pub fn scope(scope: &Scope, size: f32, active: bool) -> Svg {
    let path = match scope {
        Scope::Source(s) => return source(*s, size, active),
        Scope::Platform(name) => return platform(name, size, active),
        Scope::All => "icons/library.svg",
        Scope::Favorites => "icons/heart.svg",
        Scope::Hidden => "icons/hidden.svg",
        Scope::Playlist(_) => "icons/playlists.svg",
    };
    mark(path, size, active)
}

pub fn source(source: Source, size: f32, active: bool) -> Svg {
    let path = match source {
        Source::Steam => "icons/steam.svg",
        Source::Heroic => "icons/heroic.svg",
        Source::Lutris => "icons/lutris.svg",
        Source::Itch => "icons/itch.svg",
        Source::RetroArch => "icons/retroarch.svg",
        Source::Desktop => "icons/desktop.svg",
        Source::Flatpak => "icons/flatpak.svg",
        Source::Manual => "icons/edit.svg",
        Source::Legacy => "icons/legacy.svg",
    };
    mark(path, size, active)
}

fn platform_path(name: &str) -> &'static str {
    match system_name(name) {
        "Game Boy" | "GB" => "icons/game-boy.svg",
        "Game Boy Color" | "GBC" => "icons/game-boy-color.svg",
        "Game Boy Advance" | "GBA" => "icons/game-boy-advance.svg",
        "Super Nintendo" | "SNES" => "icons/snes.svg",
        "GameCube" | "Gamecube" => "icons/gamecube.svg",
        "Wii" => "icons/wii.svg",
        "Wii U" => "icons/wii-u.svg",
        "Switch" => "icons/switch.svg",
        "PlayStation 2" | "PS2" => "icons/ps2.svg",
        "PlayStation 3" | "PS3" => "icons/ps3.svg",
        _ => "icons/controller.svg",
    }
}

pub fn platform(name: &str, size: f32, active: bool) -> Svg {
    mark(platform_path(name), size, active)
}

pub fn entry(item: &Candidate, size: f32, active: bool) -> Svg {
    match (item.source, item.data.platform.as_deref()) {
        (Source::RetroArch, Some(name)) => platform(name, size, active),
        _ => source(item.source, size, active),
    }
}

pub fn game(game: &Game, size: f32, active: bool) -> Svg {
    entry(&game.entry, size, active)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn playlist_systems_have_distinct_embedded_marks() {
        let mut marks = HashSet::new();
        for name in [
            "Nintendo - Game Boy",
            "Nintendo - Game Boy Color",
            "Nintendo - Game Boy Advance",
            "Nintendo - Super Nintendo Entertainment System",
            "Nintendo - GameCube",
            "Nintendo - Wii",
            "Nintendo - Wii U",
            "Nintendo - Switch",
            "Sony - PlayStation 2",
            "Sony - PlayStation 3",
        ] {
            let mark = platform_path(name);
            assert_ne!(mark, platform_path("Custom"));
            assert!(crate::Assets::get(mark).is_some(), "Missing {mark}");
            assert!(marks.insert(mark), "Duplicate mark for {name}");
        }
    }
}
