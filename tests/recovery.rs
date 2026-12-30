use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use anyhow::Result;
use cartridges::{
    artwork::{copy_cover, load_thumbnail, thumbnail},
    library::Library,
    migration::{activate_into, preview, preview_cancellable, preview_for_library},
    model::{Metadata, Prefs, Source, Target},
};
use image::DynamicImage;
use serde_json::{Value, json};
use tempfile::TempDir;

static NOT_CANCELLED: AtomicBool = AtomicBool::new(false);

struct Fixture {
    _temp: TempDir,
    original: PathBuf,
    data: PathBuf,
    db: Library,
}

impl Fixture {
    fn new() -> Result<Self> {
        let tmp = tempfile::tempdir()?;
        let data = tmp.path().join("data");
        let db = Library::open(&data.join("games.sqlite3"))?;
        let original = tmp.path().join("original");
        for child in ["games", "covers"] {
            fs::create_dir_all(original.join(child))?;
            for item in fs::read_dir(Path::new("tests/fixtures/legacy/v2.12.1").join(child))? {
                let item = item?;
                fs::copy(item.path(), original.join(child).join(item.file_name()))?;
            }
        }
        Ok(Self {
            _temp: tmp,
            data,
            original,
            db,
        })
    }

    fn bytes(&self) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
        let mut result = BTreeMap::new();
        for child in ["games", "covers"] {
            for item in fs::read_dir(self.original.join(child))? {
                let path = item?.path();
                result.insert(path.clone(), fs::read(path)?);
            }
        }
        Ok(result)
    }

    fn rewrite(&self, file: &str, fields: Value) -> Result<()> {
        let path = self.original.join("games").join(file);
        let mut record: Value = serde_json::from_slice(&fs::read(&path)?)?;
        for (key, value) in fields.as_object().unwrap() {
            record[key] = value.clone();
        }
        fs::write(path, serde_json::to_vec(&record)?)?;
        Ok(())
    }
}

#[test]
fn mig_01_release_preview_interrupt_retry_twice_verify_and_restore() -> Result<()> {
    let mut fixture = Fixture::new()?;
    let before = fixture.bytes()?;
    let existing = fixture.db.add(
        Metadata {
            title: "Existing".into(),
            target: Target::Manual {
                exe: "/bin/true".into(),
                args: vec![],
                cwd: None,
            },
            ..Default::default()
        },
        Prefs::default(),
    )?;
    let path = &fixture.original;
    let p = preview(path)?;
    assert_eq!(p.version, "1.5");
    assert_eq!(
        (p.ready, p.review, p.unsupported, p.conflicts, p.malformed),
        (5, 1, 1, 0, 0)
    );
    assert_eq!(p.issues.len(), 3, "{:?}", p.issues);
    let stop = AtomicBool::new(true);
    assert!(preview_cancellable(path, &stop).is_err());
    assert!(activate_into(&p, &mut fixture.db, &fixture.data, &stop).is_err());
    assert_eq!(fixture.db.snapshot()?.games.len(), 1);
    assert!(!fixture.data.join("backups").exists());

    let report = activate_into(&p, &mut fixture.db, &fixture.data, &NOT_CANCELLED)?;
    assert_eq!((report.imported, report.skipped), (6, 0));
    fixture.db.verify()?;
    let snap = fixture.db.snapshot()?;
    assert_eq!(snap.games.len(), 7);
    assert_eq!(
        snap.games
            .iter()
            .filter(|g| g.title() == "Field Study")
            .count(),
        2
    );
    let migrated = |id: &str| snap.games.iter().find(|g| g.entry.key == id).unwrap();
    let steam = migrated("42");
    assert_eq!(steam.source(), Source::Steam);
    assert_eq!(steam.target(), &Target::Steam("42".into()));
    assert!(steam.entry.available);
    assert_eq!(steam.developer(), "Coastline");
    assert_eq!(steam.added, 1750000000);
    assert_eq!(steam.last_played, Some(1750003170));
    assert_eq!(steam.seconds, None);
    let art = steam.cover().unwrap();
    assert!(art.starts_with(fixture.data.join("covers")));
    assert_eq!(image::image_dimensions(art)?, (16, 24));
    let manual = migrated("imported_1");
    assert!(manual.prefs.hidden && !manual.entry.available);
    assert_eq!(manual.source(), Source::Manual);
    assert_eq!(
        manual.target(),
        &Target::Review("'/games/Studio Game/game' --windowed".into())
    );
    assert!(
        matches!(migrated("legendary:App_42").target(), Target::Heroic {store, id} if store=="legendary" && id=="App_42")
    );
    assert_eq!(migrated("32").target(), &Target::Lutris("32".into()));
    assert_eq!(migrated("abc-def").target(), &Target::Itch("51".into()));
    assert!(!migrated("abc-def").entry.available);
    assert!(p.issues.iter().any(|issue| issue.contains("itch.io")));
    assert!(!migrated("bottles_3").entry.available);

    let backup = report.backup.unwrap();
    let restored = fixture.data.join("restored.sqlite3");
    fs::copy(&backup, &restored)?;
    let restore = Library::open(&restored)?;
    restore.verify()?;
    let prior = restore.snapshot()?;
    assert_eq!(prior.games.len(), 1);
    assert_eq!(prior.games[0].id, existing);

    let mut db = Library::open(&fixture.data.join("games.sqlite3"))?;
    for _ in 0..2 {
        let report = activate_into(&preview(path)?, &mut db, &fixture.data, &NOT_CANCELLED)?;
        assert_eq!((report.imported, report.skipped), (0, 6));
        assert!(report.backup.is_none());
        assert_eq!(db.snapshot()?.games, snap.games);
    }
    assert_eq!(fixture.bytes()?, before);
    assert_eq!(fs::read_dir(fixture.data.join("covers"))?.count(), 1);
    assert_eq!(fs::read_dir(fixture.data.join("backups"))?.count(), 1);
    Ok(())
}

#[test]
fn stale_or_unsafe_source_and_partial_publish_leave_no_active_changes() -> Result<()> {
    let mut f = Fixture::new()?;
    let reviewed = preview(&f.original)?;
    f.rewrite("steam_42.json", json!({"name":"Edited after review"}))?;
    assert!(activate_into(&reviewed, &mut f.db, &f.data, &NOT_CANCELLED).is_err());
    let reviewed = preview(&f.original)?;
    fs::write(f.original.join("covers/steam_42.tiff"), "corrupt")?;
    assert!(activate_into(&reviewed, &mut f.db, &f.data, &NOT_CANCELLED).is_err());
    fs::copy(
        "tests/fixtures/legacy/v2.12.1/covers/steam_42.tiff",
        f.original.join("covers/steam_42.tiff"),
    )?;
    // Fail after cover publication, before the live transaction.
    fs::write(f.data.join("backups"), "leave me alone")?;
    assert!(activate_into(&reviewed, &mut f.db, &f.data, &NOT_CANCELLED).is_err());
    assert!(f.db.snapshot()?.games.is_empty());
    assert_eq!(fs::read_dir(f.data.join("covers"))?.count(), 0);
    assert_eq!(
        fs::read_to_string(f.data.join("backups"))?,
        "leave me alone"
    );
    assert!(
        !fs::read_dir(&f.data)?
            .flatten()
            .any(|p| p.file_name().to_string_lossy().starts_with(".migration-"))
    );
    fs::remove_file(f.data.join("backups"))?;
    assert_eq!(
        activate_into(&reviewed, &mut f.db, &f.data, &NOT_CANCELLED)?.imported,
        6
    );
    Ok(())
}

#[test]
fn reject_unknown_versions_malformed_records_and_ambiguous_identities() -> Result<()> {
    let mut f = Fixture::new()?;
    f.rewrite("steam_42.json", json!({"version":2}))?;
    assert!(preview(&f.original).is_err());
    f.rewrite(
        "steam_42.json",
        json!({"version":1.5, "game_id":"../escape"}),
    )?;
    let games = f.original.join("games");
    fs::write(games.join("bad.json"), "{")?;
    symlink(games.join("itch_51.json"), games.join("link.json"))?;
    fs::copy(
        games.join("lutris_wine_32.json"),
        games.join("lutris_linux_32.json"),
    )?;
    f.rewrite(
        "lutris_linux_32.json",
        json!({"game_id":"lutris_linux_32", "source":"lutris_linux"}),
    )?;
    f.rewrite("heroic_epic_App_42.json", json!({"removed":true}))?;
    let p = preview(&f.original)?;
    assert_eq!(
        (p.ready, p.conflicts, p.unsupported, p.malformed),
        (2, 3, 2, 2)
    );
    let report = activate_into(&p, &mut f.db, &f.data, &NOT_CANCELLED)?;
    assert_eq!(report.imported, 3);
    assert!(
        f.db.snapshot()?
            .games
            .iter()
            .all(|g| !matches!(g.source(), Source::Heroic | Source::Steam | Source::Lutris))
    );
    Ok(())
}

#[test]
fn custom_commands_require_review_and_escaping_artwork_is_ignored() -> Result<()> {
    let mut f = Fixture::new()?;
    let marker = f.data.join("untouched");
    f.rewrite("steam_42.json", json!({"executable":format!("xdg-open steam://rungameid/42 && touch {}",marker.display()),"favorite":true}))?;
    f.rewrite(
        "imported_1.json",
        json!({"executable":["/games/one two","--offline"], "dedicated_gpu":true}),
    )?;
    f.rewrite("lutris_wine_32.json", json!({"hidden":1}))?;
    let cover = f.original.join("covers/steam_42.tiff");
    let outside = f.data.join("external.tiff");
    fs::rename(&cover, &outside)?;
    symlink(&outside, &cover)?;
    let p = preview(&f.original)?;
    assert_eq!(p.review, 2);
    assert!(p.issues.iter().any(|s| s.contains("artwork")));
    activate_into(&p, &mut f.db, &f.data, &NOT_CANCELLED)?;
    let games = f.db.snapshot()?.games;
    let steam = games.iter().find(|g| g.source() == Source::Steam).unwrap();
    assert!(steam.prefs.favorite && !steam.entry.available && steam.cover().is_none());
    assert!(matches!(steam.target(), Target::Review(_)));
    assert!(
        games
            .iter()
            .any(|g| g.source() == Source::Lutris && g.prefs.hidden)
    );
    assert!(games.iter().any(|g| g.prefs.gpu
        && matches!(g.target(),Target::Review(command) if command.contains("one two"))));
    assert!(!marker.exists());
    assert!(outside.is_file());
    Ok(())
}

#[test]
fn bounded_static_thumbnails_repair_corrupt_cache_without_changing_user_art() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let cache = tmp.path().join("cache");
    let original = tmp.path().join("input.png");
    DynamicImage::new_rgb8(600, 900).save(&original)?;
    let copied = copy_cover(&original, tmp.path())?;
    assert_eq!(load_thumbnail(&copied, &cache)?.dimensions(), (300, 450));
    let path = thumbnail(&copied, &cache)?;
    assert_eq!(image::image_dimensions(&path)?, (300, 450));
    fs::write(&path, "corrupt")?;
    assert_eq!(thumbnail(&copied, &cache)?, path);
    assert_eq!(image::image_dimensions(&path)?, (300, 450));
    assert_eq!(image::image_dimensions(&copied)?, (600, 900));
    DynamicImage::new_rgb8(32, 48).save(&original)?;
    assert_ne!(thumbnail(&original, &cache)?, path);
    let gif = tmp.path().join("frame.gif");
    DynamicImage::new_rgb8(10, 10).save(&gif)?;
    assert_eq!(image::image_dimensions(thumbnail(&gif, &cache)?)?, (10, 10));
    DynamicImage::new_rgb8(4097, 1).save(&original)?;
    assert!(thumbnail(&original, &cache).is_err());
    fs::File::create(&original)?.set_len(24 * 1024 * 1024 + 1)?;
    assert!(copy_cover(&original, tmp.path()).is_err());
    assert!(thumbnail(tmp.path(), &cache).is_err());
    assert_eq!(image::image_dimensions(&copied)?, (600, 900));
    Ok(())
}

#[test]
fn changed_runner_identity_conflict_never_blocks_unrelated_copies() -> Result<()> {
    let mut f = Fixture::new()?;
    let copy = preview_for_library(&f.original, &f.db, &NOT_CANCELLED)?;
    activate_into(&copy, &mut f.db, &f.data, &NOT_CANCELLED)?;
    let games = f.original.join("games");
    let wine = games.join("lutris_wine_32.json");
    let changed = fs::read_to_string(&wine)?.replace("wine", "linux");
    fs::remove_file(wine)?;
    fs::write(games.join("lutris_linux_32.json"), &changed)?;
    fs::write(
        games.join("lutris_linux_33.json"),
        changed.replace("32", "33"),
    )?;
    let copy = preview_for_library(&f.original, &f.db, &NOT_CANCELLED)?;
    assert_eq!((copy.ready, copy.known, copy.conflicts), (1, 5, 1));
    // A preview generated without a destination must also revalidate.
    let copy = preview(&f.original)?;
    let report = activate_into(&copy, &mut f.db, &f.data, &NOT_CANCELLED)?;
    assert_eq!(
        (report.imported, report.conflicts, report.skipped),
        (1, 1, 6)
    );
    let snap = f.db.snapshot()?;
    assert_eq!(snap.games.len(), 7);
    assert!(
        snap.games
            .iter()
            .any(|g| g.target() == &Target::Lutris("33".into()))
    );
    Ok(())
}

#[test]
fn reconnecting_a_source_preserves_a_review_gate_and_legacy_overrides() -> Result<()> {
    use cartridges::model::{Scan, View};
    let mut f = Fixture::new()?;
    f.rewrite(
        "steam_42.json",
        json!({"executable":"/old/command --flags"}),
    )?;
    let preview = preview(&f.original)?;
    activate_into(&preview, &mut f.db, &f.data, &NOT_CANCELLED)?;
    let snap = f.db.snapshot()?;
    let steam = snap
        .games
        .iter()
        .find(|g| g.source() == Source::Steam)
        .unwrap();
    let mut entry = steam.entry.clone();
    entry.data.target = Target::Steam("42".into());
    entry.data.title = "Updated Store Title".into();
    entry.data.developer = "New Name".into();
    entry.available = true;
    let mut profile = snap
        .profiles
        .iter()
        .find(|p| p.id == entry.profile)
        .unwrap()
        .clone();
    profile.enabled = true;
    f.db.commit(
        &[Scan {
            profile,
            entries: vec![entry],
            ..Default::default()
        }],
        &[],
        &View::default(),
    )?;
    let refreshed = f.db.snapshot()?;
    let g = refreshed.game(&steam.id).unwrap();
    assert_eq!(g.title(), "Field Study");
    assert_eq!(g.developer(), "Coastline");
    assert!(matches!(g.target(),Target::Review(command) if command == "/old/command --flags"));
    assert_eq!(g.entry.data.target, Target::Steam("42".into()));
    Ok(())
}

#[test]
fn late_cancel_during_activation_rolls_back_database_and_artwork() -> Result<()> {
    use cartridges::sqlite::Db;
    use std::{
        sync::atomic::Ordering,
        thread,
        time::{Duration, Instant},
    };
    let mut f = Fixture::new()?;
    let p = preview(&f.original)?;
    // A second writer lets staging read the library but stalls BEGIN IMMEDIATE
    // at activation. Cancel while the copy is waiting to acquire the lock.
    let lock = Db::open(&f.data.join("games.sqlite3"))?;
    lock.query("BEGIN IMMEDIATE", &[])?;
    let cancel = AtomicBool::new(false);
    let backups = f.data.join("backups");
    thread::scope(|scope| -> Result<()> {
        let worker = scope.spawn(|| activate_into(&p, &mut f.db, &f.data, &cancel));
        let start = Instant::now();
        while !backups.is_dir() && start.elapsed() < Duration::from_secs(2) && !worker.is_finished()
        {
            thread::sleep(Duration::from_millis(1));
        }
        thread::sleep(Duration::from_millis(25));
        cancel.store(true, Ordering::Release);
        lock.query("ROLLBACK", &[])?;
        let error = worker.join().unwrap().unwrap_err();
        assert!(error.to_string().contains("cancelled"), "{error}");
        Ok(())
    })?;
    assert!(f.db.snapshot()?.games.is_empty());
    assert_eq!(fs::read_dir(backups)?.count(), 0);
    assert_eq!(fs::read_dir(f.data.join("covers"))?.count(), 0);
    Ok(())
}
