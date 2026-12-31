//! Opt-in local design fixture. The script sets isolated XDG roots. Never
//! register these records with a user's library or invoke an external handler.
use super::*;
use std::path::Path;

pub fn banner(root: &Path, game: &Game) -> Option<PathBuf> {
    (game.entry.key == "100" && game.prefs.cover.is_none()).then(|| root.join("cover-banner.png"))
}

// The design models distinct addition times, while a local seed transaction
// takes less than a second. Project that history only onto the demo snapshot.
pub fn dates(snapshot: &mut Snapshot) {
    for game in &mut snapshot.games {
        let age = match game.entry.key.parse::<i64>() {
            Ok(key @ 100..=111) => key - 100 + 6,
            Ok(key @ 112..=117) => key - 112,
            _ => continue,
        };
        game.added -= age * 60;
    }
}

pub fn scans(root: &std::path::Path, profiles: &[Profile]) -> Vec<Scan> {
    let titles = [
        "Hades",
        "Hollow Knight",
        "Firewatch",
        "Disco Elysium",
        "Dead Cells",
        "Outer Wilds",
        "Celeste",
        "Control",
        "Tunic",
        "Hyper Light Drifter",
        "DREDGE",
        "GRIS",
        "Balatro",
        "Sable",
        "Stardew Valley",
        "INSIDE",
        "Katana ZERO",
        "Transistor",
        "Hidden A",
        "Hidden B",
    ];
    let ages = [
        720, 7200, 86400, 172800, 259200, 432000, 604800, 691200, 864000, 1209600, 1814400, 2592000,
    ];
    let minutes = [
        1722, 2598, 322, 988, 552, 1317, 890, 740, 453, 112, 670, 560,
    ];
    let mut scans: Vec<_> = profiles
        .iter()
        .map(|p| Scan {
            profile: p.clone(),
            ..Default::default()
        })
        .collect();
    for (i, title) in titles.iter().enumerate() {
        let index = [0, 0, 0, 1, 2, 1, 3, 1, 0, 2, 0, 0, 0, 1, 0, 1, 2, 0, 0, 1][i];
        let Some(scan) = scans
            .iter_mut()
            .find(|s| s.profile.source == Source::STORES[index])
        else {
            continue;
        };
        let id = (100 + i).to_string();
        let target = match scan.profile.source {
            Source::Steam => Target::Steam(if i == 0 { "1145360".into() } else { id.clone() }),
            Source::Heroic => Target::Heroic {
                store: "gog".into(),
                id: id.clone(),
            },
            Source::Lutris => Target::Lutris(id.clone()),
            _ => Target::Itch(id.clone()),
        };
        let mut data = Metadata {
            title: title.to_string(),
            target,
            cover: Some(root.join(format!("cover{i}.png"))),
            last_played: ages.get(i).map(|s| now() - s),
            seconds: Some(minutes.get(i).copied().unwrap_or(0) * 60),
            ..Default::default()
        };
        if i == 0 {
            data.developer = "Supergiant Games".into();
            data.year = Some(2020);
            data.description="Escape the Underworld as Zagreus, the son of Hades. Each attempt brings new weapons, blessings from Olympus and another chance to reach the surface.".into();
        }
        scan.entries.push(Candidate {
            profile: scan.profile.id.clone(),
            source: scan.profile.source,
            key: id,
            data,
            available: true,
        });
    }
    scans
}
pub fn seed(db: &Library, root: &std::path::Path) -> Result<()> {
    if !db.snapshot()?.games.is_empty() {
        return Ok(());
    }
    let profiles: Vec<_> = Source::STORES
        .into_iter()
        .map(|source| Profile {
            id: uid(),
            source,
            enabled: true,
            root: root.join(source.label()),
            scanned: None,
        })
        .collect();
    let mut scans = scans(root, &profiles);
    for scan in &mut scans {
        scan.entries.retain(|c| {
            !matches!(
                c.key.as_str(),
                "112" | "113" | "114" | "115" | "116" | "117"
            )
        });
    }
    let keys = scans
        .iter()
        .flat_map(|s| s.entries.iter().map(|c| (c.profile.clone(), c.key.clone())))
        .collect::<Vec<_>>();
    db.commit(&scans, &keys, &View::default())?;
    let snap = db.snapshot()?;
    let ids = |indices: &[usize]| {
        indices
            .iter()
            .map(|i| {
                snap.games
                    .iter()
                    .find(|g| g.entry.key == (100 + i).to_string())
                    .unwrap()
                    .id
                    .clone()
            })
            .collect::<Vec<_>>()
    };
    for id in ids(&[0, 1, 5, 10, 18, 19]) {
        db.edit(
            &id,
            Prefs {
                favorite: matches!(
                    snap.game(&id).unwrap().entry.key.as_str(),
                    "100" | "101" | "105" | "110"
                ),
                hidden: matches!(snap.game(&id).unwrap().entry.key.as_str(), "118" | "119"),
                ..Default::default()
            },
        )?;
    }
    db.create_playlist("Up Next", &ids(&[0, 1, 3, 6, 4, 5, 8]))?;
    db.create_playlist("Quick Sessions", &ids(&[4, 6, 9, 8]))?;
    db.create_playlist("After Hours", &ids(&[2, 10, 5, 7, 11]))?;
    Ok(())
}

/// A single synthetic snapshot for the opt-in, isolated design demo. It has
/// no credentials, provider traffic, on-disk activity log or auto-refresh.
pub fn friends(root: &Path, cx: &mut Context<Launcher>) -> cartridges::presence::Presence {
    use cartridges::presence::{Friend, Presence, Snapshot};
    let mut provider = Presence::default();
    let seq = provider.request("Steam".into(), "demo".into());
    let observed = now();
    let lifetime = Duration::from_secs(900);
    let sample = [
        ("juniper", "1145360"),
        ("rune", "1145360"),
        ("atlas", "101"),
        ("echo", "102"),
    ];
    let friends: Vec<_> = sample
        .into_iter()
        .enumerate()
        .map(|(i, (name, game))| Friend {
            name: name.into(),
            game: game.into(),
            avatar: std::fs::read(root.join(format!("avatar-{i}.png"))).ok(),
        })
        .collect();
    let avatars: Vec<_> = friends
        .iter()
        .filter_map(|friend| friend.avatar.clone())
        .map(|bytes| ImageSource::Image(Arc::new(Image::from_bytes(ImageFormat::Png, bytes))))
        .collect();
    provider.accept(
        seq,
        Some(Snapshot {
            provider: "Steam".into(),
            account: "demo".into(),
            observed,
            expires: observed + lifetime.as_secs() as i64,
            friends,
        }),
        observed,
    );
    let timer = cx.background_executor().timer(lifetime);
    cx.spawn(async move |this, cx| {
        timer.await;
        let _ = this.update(cx, |app, cx| {
            for avatar in &avatars {
                avatar.remove_asset(cx);
            }
            app.friends.disconnect();
            app.friends_open = None;
            cx.notify()
        });
    })
    .detach();
    provider
}
