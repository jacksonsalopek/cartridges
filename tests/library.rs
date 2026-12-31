use anyhow::Result;
use cartridges::{library::Library, model::*, sqlite::Db};
use std::path::Path;

fn library() -> Library {
    Library::open(Path::new(":memory:")).unwrap()
}

fn manual(title: &str) -> Metadata {
    Metadata {
        title: title.into(),
        target: Target::Manual {
            exe: "/bin/true".into(),
            args: vec![],
            cwd: None,
        },
        ..Default::default()
    }
}

fn scan(source: Source, count: usize) -> Scan {
    let profile = Profile {
        id: source.label().into(),
        source,
        enabled: true,
        root: "/first".into(),
        scanned: None,
    };
    let entries = (1..=count)
        .map(|i| Candidate {
            profile: profile.id.clone(),
            key: i.to_string(),
            source,
            available: true,
            data: Metadata {
                title: format!("Game {i}"),
                target: match source {
                    Source::Steam => Target::Steam(i.to_string()),
                    Source::Lutris => Target::Lutris(i.to_string()),
                    _ => unreachable!(),
                },
                ..Default::default()
            },
        })
        .collect();
    Scan {
        profile,
        entries,
        ..Default::default()
    }
}

fn choose(scan: &Scan) -> Vec<(Id, String)> {
    scan.entries
        .iter()
        .map(|e| (e.profile.clone(), e.key.clone()))
        .collect()
}

#[test]
fn imp_01_review_rescan_then_confirmed_undo() -> Result<()> {
    let lib = library();
    let prior = View {
        scope: Scope::Favorites,
        list: true,
        query: "games".into(),
        collapsed: true,
        ..Default::default()
    };
    let s = scan(Source::Steam, 12);
    let existing = lib
        .commit(std::slice::from_ref(&s), &choose(&s), &prior)?
        .added;
    for _ in 0..2 {
        lib.add(
            manual("Private"),
            Prefs {
                hidden: true,
                ..Default::default()
            },
        )?;
    }
    assert_eq!(lib.snapshot()?.count(&Scope::All), 12);
    let s = scan(Source::Steam, 18);
    let imported = lib
        .commit(std::slice::from_ref(&s), &choose(&s)[12..], &prior)?
        .added;
    assert_eq!(imported.len(), 6);
    assert_eq!(lib.snapshot()?.count(&Scope::All), 18);
    let retry = lib.commit(std::slice::from_ref(&s), &choose(&s)[12..], &prior)?;
    assert_eq!(retry.skipped, 6);
    assert!(retry.added.is_empty());
    assert_eq!(lib.snapshot()?.count(&Scope::All), 18);
    assert!(lib.undo_impact()?.is_empty());

    let p = lib.create_playlist(
        "Up Next",
        &[
            existing[0].clone(),
            imported[1].clone(),
            existing[1].clone(),
        ],
    )?;
    assert!(
        lib.undo(&[]).is_err(),
        "must not drop a game changed since preview"
    );
    assert_eq!(lib.undo_impact()?, [imported[1].clone()]);
    assert_eq!(lib.undo(&[])?, prior);
    let snapshot = lib.snapshot()?;
    assert_eq!(snapshot.count(&Scope::All), 12);
    assert_eq!(snapshot.count(&Scope::Hidden), 2);
    assert_eq!(snapshot.playlist(&p).unwrap().games, existing[..2]);
    assert!(!lib.can_undo());
    lib.verify()
}

#[test]
fn imp_02_incomplete_sources_do_not_erase_history_or_block_healthy_imports() -> Result<()> {
    let lib = library();
    let view = View::default();
    let mut bad = scan(Source::Lutris, 1);
    let original = lib
        .commit(std::slice::from_ref(&bad), &choose(&bad), &view)?
        .added
        .remove(0);
    lib.edit(
        &original,
        Prefs {
            title: Some("Chosen".into()),
            favorite: true,
            ..Default::default()
        },
    )?;
    bad.entries.clear();
    bad.error = Some("denied".into());
    let good = scan(Source::Steam, 1);
    let steam = lib
        .commit(&[bad.clone(), good.clone()], &choose(&good), &view)?
        .added
        .remove(0);
    assert_ne!(steam, original);
    assert!(lib.snapshot()?.game(&original).unwrap().entry.available);
    bad.error = None;
    bad.invalid.push("manifest".into());
    lib.commit(std::slice::from_ref(&bad), &[], &view)?;
    assert!(lib.snapshot()?.game(&original).unwrap().entry.available);
    bad.invalid.clear();
    lib.commit(&[bad], &[], &view)?;
    assert!(!lib.snapshot()?.game(&original).unwrap().entry.available);
    let mut restored = scan(Source::Lutris, 1);
    restored.profile.root = "/moved".into();
    restored.entries[0].data.title = "Updated".into();
    let batch = lib.commit(&[restored], &[], &view)?;
    assert!(batch.added.is_empty());
    let snap = lib.snapshot()?;
    assert_eq!(snap.games.len(), 2);
    let g = snap.game(&original).unwrap();
    assert!(g.entry.available && g.prefs.favorite);
    assert_eq!(g.title(), "Chosen");
    assert_eq!(g.entry.data.title, "Updated");
    lib.edit(&original, Prefs::default())?;
    assert_eq!(lib.snapshot()?.game(&original).unwrap().title(), "Updated");
    assert_eq!(lib.snapshot()?.profiles[0].root, Path::new("/moved"));
    Ok(())
}

#[test]
fn undo_respects_edited_and_played_games_but_expires_on_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let db = Library::open(&path)?;
    let s = scan(Source::Steam, 3);
    let ids = db
        .commit(std::slice::from_ref(&s), &choose(&s), &View::default())?
        .added;
    db.edit(
        &ids[0],
        Prefs {
            hidden: true,
            ..Default::default()
        },
    )?;
    db.event(&Event {
        game: ids[1].clone(),
        attempt: uid(),
        at: 0,
        outcome: Outcome::Requested,
    })?;
    let changed = db.undo_impact()?;
    assert_eq!(changed.len(), 2);
    db.undo(&changed)?;
    let snap = db.snapshot()?;
    assert_eq!(snap.count(&Scope::All), 1);
    assert_eq!(snap.count(&Scope::Hidden), 1);
    db.commit(std::slice::from_ref(&s), &choose(&s), &View::default())?;
    assert!(db.can_undo());
    drop(db);
    assert!(!Library::open(&path)?.can_undo());
    Ok(())
}

#[test]
fn invalid_import_is_atomic_and_untrusted_commands_are_never_activated() -> Result<()> {
    let lib = library();
    let mut s = scan(Source::Steam, 2);
    s.entries[1].data.target = manual("").target;
    assert!(
        lib.commit(std::slice::from_ref(&s), &choose(&s), &View::default())
            .is_err()
    );
    let snap = lib.snapshot()?;
    assert!(snap.games.is_empty() && snap.profiles.is_empty());
    assert_eq!(snap.revision, 0);
    assert!(lib.add(manual(" "), Prefs::default()).is_err());
    assert!(
        lib.add(
            Metadata {
                title: "Test".into(),
                ..Default::default()
            },
            Prefs::default()
        )
        .is_err()
    );
    assert_eq!(lib.revision()?, 0);
    Ok(())
}

#[test]
fn duplicate_concurrent_commits_get_a_single_identity() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let first = Library::open(&path)?;
    let second = Library::open(&path)?;
    let start = std::sync::Arc::new(std::sync::Barrier::new(2));
    let threads = [first, second].map(|db| {
        let start = start.clone();
        std::thread::spawn(move || {
            let scan = scan(Source::Steam, 3);
            start.wait();
            db.commit(
                std::slice::from_ref(&scan),
                &choose(&scan),
                &View::default(),
            )
            .unwrap()
        })
    });
    let batches = threads.map(|t| t.join().unwrap());
    assert_eq!(batches.iter().map(|b| b.added.len()).sum::<usize>(), 3);
    assert_eq!(batches.iter().map(|b| b.skipped).sum::<usize>(), 3);
    assert_eq!(Library::open(&path)?.snapshot()?.games.len(), 3);
    Ok(())
}

#[test]
fn pl_01_multi_playlist_edits_and_reordering_persist() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("library.sqlite");
    let lib = Library::open(&file)?;
    let hades = lib.add(
        manual("Hades"),
        Prefs {
            favorite: true,
            ..Default::default()
        },
    )?;
    let s = scan(Source::Steam, 10);
    let ids = lib
        .commit(std::slice::from_ref(&s), &choose(&s), &View::default())?
        .added;
    let up = lib.create_playlist(" Up Next ", &ids[..6])?;
    let quick = lib.create_playlist("Quick Sessions", &ids[6..])?;
    lib.set_memberships(&hades, std::slice::from_ref(&up))?;
    let snap = lib.snapshot()?;
    assert_eq!(snap.count(&Scope::Playlist(up.clone())), 7);
    assert_eq!(snap.count(&Scope::Playlist(quick.clone())), 4);
    assert!(
        lib.set_memberships(&hades, &[quick.clone(), "stale".into()])
            .is_err()
    );
    assert_eq!(snap.revision, lib.revision()?);
    lib.set_memberships(&hades, &[up.clone(), quick.clone()])?;
    let p = lib.snapshot()?.playlist(&quick).unwrap().clone();
    assert_eq!(p.games.len(), 5);
    lib.reorder(&quick, p.revision, &hades, 0)?;
    assert!(lib.reorder(&quick, p.revision, &hades, 1).is_err());
    lib.set_memberships(&hades, std::slice::from_ref(&quick))?;
    drop(lib);
    let lib = Library::open(&file)?;
    let snap = lib.snapshot()?;
    assert_eq!(snap.count(&Scope::Playlist(up)), 6);
    assert_eq!(snap.count(&Scope::Playlist(quick.clone())), 5);
    assert!(snap.game(&hades).unwrap().prefs.favorite);
    assert_eq!(snap.playlist(&quick).unwrap().games[0], hades);
    lib.verify()
}

#[test]
fn pl_02_hidden_positions_survive_arbitrary_moves_and_delete_preserves_games() -> Result<()> {
    let lib = library();
    let scan = scan(Source::Steam, 5);
    let ids = lib
        .commit(
            std::slice::from_ref(&scan),
            &choose(&scan),
            &View::default(),
        )?
        .added;
    let p = lib.create_playlist(" Straße ", &ids)?;
    assert!(lib.create_playlist("STRASSE", &[]).is_err());
    assert!(lib.create_playlist("   ", &[]).is_err());
    assert!(
        lib.create_playlist("Bad", &[ids[0].clone(), ids[0].clone()])
            .is_err()
    );
    let scope = Scope::Playlist(p.clone());
    let view = View {
        scope: scope.clone(),
        sort: Sort::Title,
        ..Default::default()
    };
    for i in [1, 3] {
        lib.edit(
            &ids[i],
            Prefs {
                hidden: true,
                favorite: true,
                ..Default::default()
            },
        )?;
    }
    let snap = lib.snapshot()?;
    assert_eq!(snap.count(&scope), 3);
    assert_eq!(snap.count(&Scope::Favorites), 0);
    assert_eq!(snap.count(&Scope::Source(Source::Steam)), 3);
    let rev = snap.playlist(&p).unwrap().revision;
    assert!(lib.reorder(&p, rev, &ids[3], 0).is_err());
    lib.reorder(&p, rev, &ids[4], 0)?;
    let ordered = |indices: &[usize]| indices.iter().map(|&i| ids[i].clone()).collect::<Vec<_>>();
    assert_eq!(lib.snapshot()?.visible(&view), ordered(&[4, 0, 2]));
    for i in [1, 3] {
        lib.edit(
            &ids[i],
            Prefs {
                favorite: true,
                ..Default::default()
            },
        )?;
    }
    let snap = lib.snapshot()?;
    assert_eq!(snap.visible(&view), ordered(&[4, 1, 0, 3, 2]));
    assert_eq!(snap.count(&Scope::Favorites), 2);
    lib.set_playlist(
        &p,
        snap.playlist(&p).unwrap().revision,
        "New name",
        &snap.visible(&view),
    )?;
    assert_eq!(lib.snapshot()?.playlist(&p).unwrap().name, "New name");
    lib.delete_playlist(&p)?;
    let snap = lib.snapshot()?;
    assert_eq!(snap.count(&Scope::All), 5);
    assert_eq!(snap.count(&Scope::Favorites), 2);
    assert!(snap.playlists.is_empty());
    lib.verify()
}

#[test]
fn run_01_confirmed_process_is_counted_once_and_handoffs_are_not_time() -> Result<()> {
    let lib = library();
    let game = lib.add(manual("Hades"), Prefs::default())?;
    let other = lib.add(manual("Hades"), Prefs::default())?;
    assert_ne!(game, other);
    let event = |id: &str, at, outcome| Event {
        game: game.clone(),
        attempt: id.into(),
        at,
        outcome,
    };
    for (id, outcome) in [
        ("missing", Outcome::Failed("target not found".into())),
        ("steam", Outcome::Opened),
        ("old", Outcome::Timeout),
    ] {
        assert!(lib.event(&event(id, 1, Outcome::Requested))?);
        assert!(lib.event(&event(id, 2, outcome))?);
        assert!(!lib.event(&event(id, 3, Outcome::Started))?);
    }
    let snap = lib.snapshot()?;
    assert_eq!(snap.game(&game).unwrap().last_played, None);
    assert_eq!(snap.game(&game).unwrap().seconds, Some(0));
    assert!(lib.event(&event("new", 10, Outcome::Requested))?);
    assert!(!lib.event(&event("new", 11, Outcome::Finished(40)))?);
    assert!(!lib.event(&event("old", 11, Outcome::Started))?);
    assert!(lib.event(&event("new", 12, Outcome::Started))?);
    assert_eq!(lib.snapshot()?.game(&game).unwrap().last_played, Some(12));
    assert!(!lib.event(&Event {
        game: other.clone(),
        ..event("new", 13, Outcome::Finished(500))
    })?);
    // Wall-clock jumps cannot change the measured monotonic duration.
    assert!(lib.event(&event("new", 3, Outcome::Finished(20)))?);
    let revision = lib.revision()?;
    assert!(!lib.event(&event("new", 56, Outcome::Finished(44)))?);
    assert!(!lib.event(&event("new", 57, Outcome::Requested))?);
    let snap = lib.snapshot()?;
    assert_eq!(snap.revision, revision);
    assert_eq!(snap.game(&game).unwrap().seconds, Some(20));
    assert_eq!(snap.game(&other).unwrap().last_played, None);
    Ok(())
}

#[test]
fn authoritative_totals_never_include_overlapping_seconds_twice() -> Result<()> {
    let lib = library();
    let mut s = scan(Source::Steam, 1);
    let game = lib
        .commit(std::slice::from_ref(&s), &choose(&s), &View::default())?
        .added
        .remove(0);
    assert_eq!(lib.snapshot()?.game(&game).unwrap().seconds, None);
    for outcome in [Outcome::Requested, Outcome::Started, Outcome::Finished(90)] {
        lib.event(&Event {
            game: game.clone(),
            attempt: "a".into(),
            at: 5,
            outcome,
        })?;
    }
    assert_eq!(lib.snapshot()?.game(&game).unwrap().seconds, Some(90));
    s.entries[0].data.seconds = Some(135);
    lib.commit(std::slice::from_ref(&s), &[], &View::default())?;
    s.entries[0].data.seconds = None;
    lib.commit(&[s], &[], &View::default())?;
    let snap = lib.snapshot()?;
    assert_eq!(snap.game(&game).unwrap().seconds, Some(135));
    assert_eq!(snap.game(&game).unwrap().last_played, Some(5));
    Ok(())
}

#[test]
fn ui_03_normalized_search_sort_and_scope_counts() -> Result<()> {
    let lib = library();
    let mut scan = scan(Source::Steam, 4);
    scan.entries[0].data.title = "Écho".into();
    scan.entries[1].data = Metadata {
        title: "Third".into(),
        developer: "Straße".into(),
        last_played: Some(10),
        ..scan.entries[1].data.clone()
    };
    scan.entries[2].data.title = "Alpha".into();
    scan.entries[2].data.last_played = Some(10);
    scan.entries[3].data.title = "Alpha".into();
    scan.entries[3].data.last_played = Some(10);
    let ids = lib
        .commit(
            std::slice::from_ref(&scan),
            &choose(&scan),
            &View::default(),
        )?
        .added;
    let snap = lib.snapshot()?;
    let mut sorted = ids[2..].to_vec();
    sorted.sort();
    sorted.extend([ids[1].clone(), ids[0].clone()]);
    assert_eq!(snap.visible(&View::default()), sorted);
    let mut view = View {
        query: "e\u{301}ch".into(),
        ..Default::default()
    };
    assert_eq!(snap.visible(&view), [ids[0].clone()]);
    view.list = true;
    view.query = "STRASSE".into();
    assert_eq!(snap.visible(&view), [ids[1].clone()]);
    lib.edit(
        &ids[1],
        Prefs {
            hidden: true,
            ..Default::default()
        },
    )?;
    let snap = lib.snapshot()?;
    assert!(snap.visible(&view).is_empty());
    assert_eq!(snap.count(&Scope::All), 3);
    view.scope = Scope::Hidden;
    assert_eq!(snap.visible(&view), [ids[1].clone()]);
    Ok(())
}

#[test]
fn migration_refuses_stale_activation_and_retries_by_identity() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let lib = Library::open(&dir.path().join("db"))?;
    lib.add(manual("Existing"), Prefs::default())?;
    let base = lib.revision()?;
    let backup = dir.path().join("backup");
    lib.backup(&backup)?;
    assert!(lib.backup(&backup).is_err());
    let mut games = scan(Source::Steam, 2).entries;
    for game in &mut games {
        game.data.title = "Existing".into();
    }
    let games: Vec<_> = games
        .into_iter()
        .map(|entry| {
            (
                entry.key.clone(),
                Game {
                    id: uid(),
                    entry,
                    ..Default::default()
                },
            )
        })
        .collect();
    assert_eq!(lib.import_legacy("dataset", games.clone(), base)?.len(), 2);
    assert!(lib.import_legacy("dataset", games.clone(), base).is_err());
    assert!(
        lib.import_legacy("dataset", games.clone(), lib.revision()?)?
            .is_empty()
    );
    assert_eq!(lib.mapped("dataset", "1")?, Some(games[0].1.id.clone()));
    assert_eq!(lib.snapshot()?.count(&Scope::All), 3);
    lib.verify()?;
    let old = Library::open(&backup)?;
    old.verify()?;
    assert_eq!(old.snapshot()?.count(&Scope::All), 1);
    Ok(())
}

#[test]
fn refuses_unrecognized_databases_without_writing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("old.db");
    Db::open(&path)?.query("CREATE TABLE something_else(data text)", &[])?;
    let before = std::fs::read(&path)?;
    assert!(Library::open(&path).is_err());
    assert_eq!(before, std::fs::read(&path)?);
    Ok(())
}

#[test]
fn lost_process_observation_leaves_duration_unknown_and_allows_retry() -> Result<()> {
    let lib = library();
    let game = lib.add(manual("A"), Prefs::default())?;
    let event = |attempt: &str, outcome| Event {
        game: game.clone(),
        attempt: attempt.into(),
        at: 1,
        outcome,
    };
    assert!(lib.event(&event("a", Outcome::Requested))?);
    assert!(!lib.event(&event("b", Outcome::Requested))?);
    assert!(lib.event(&event("a", Outcome::Started))?);
    assert!(lib.event(&event("a", Outcome::Timeout))?);
    assert!(lib.event(&event("b", Outcome::Requested))?);
    assert!(!lib.event(&event("a", Outcome::Finished(55)))?);
    assert_eq!(lib.snapshot()?.game(&game).unwrap().seconds, Some(0));
    Ok(())
}

#[test]
fn changed_target_must_validate_but_a_missing_executable_allows_favoriting() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let exe = dir.path().join("game");
    let lib = library();
    let mut data = manual("Game");
    data.target = Target::Manual {
        exe: exe.clone(),
        args: vec![],
        cwd: None,
    };
    assert!(lib.add(data.clone(), Prefs::default()).is_err());
    std::os::unix::fs::symlink("/bin/true", &exe)?;
    let id = lib.add(data, Prefs::default())?;
    std::fs::remove_file(exe)?;
    lib.edit(
        &id,
        Prefs {
            favorite: true,
            ..Default::default()
        },
    )?;
    assert!(lib.snapshot()?.game(&id).unwrap().prefs.favorite);
    Ok(())
}

#[test]
fn read_only_wal_scans_pending_frames_and_does_not_create_sidecars() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("data");
    {
        let writer = Db::open(&path)?;
        writer.query("PRAGMA journal_mode=WAL", &[])?;
        writer.query("CREATE TABLE games(id TEXT)", &[])?;
        writer.query("INSERT INTO games VALUES ('a')", &[])?;
        let db = Db::read_only(&path)?;
        assert_eq!(
            db.query("SELECT id FROM games", &[])?[0][0].as_deref(),
            Some("a")
        );
        assert!(db.query("DELETE FROM games", &[]).is_err());
    }
    assert_eq!(dir.path().read_dir()?.count(), 1);
    let db = Db::read_only(&path)?;
    assert_eq!(
        db.query("SELECT id FROM games", &[])?[0][0].as_deref(),
        Some("a")
    );
    drop(db);
    assert_eq!(dir.path().read_dir()?.count(), 1);
    Ok(())
}

#[test]
fn sqlite_long_query_cancels_and_deregisters_the_callback() -> Result<()> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let db = Db::open(Path::new(":memory:"))?;
    let cancel = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            cancel.store(true, Ordering::Relaxed);
        });
        assert!(db.query_cancellable("WITH RECURSIVE numbers(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM numbers WHERE n<10000000) SELECT sum(n) FROM numbers",&[],&cancel).is_err());
    });
    assert_eq!(db.query("SELECT 1", &[])?[0][0].as_deref(), Some("1"));
    Ok(())
}

#[test]
fn stale_scan_cannot_mark_concurrent_import_missing_or_replace_newer_metadata() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("library.db");
    let db = Library::open(&file)?;
    let other = Library::open(&file)?;
    let old = scan(Source::Steam, 1);
    let mut new = scan(Source::Steam, 2);
    new.entries[0].data.title = "Updated title".into();
    let ids = db
        .commit(std::slice::from_ref(&new), &choose(&new), &View::default())?
        .added;
    let retry = other.commit(std::slice::from_ref(&old), &choose(&old), &View::default())?;
    assert_eq!(retry.skipped, 1);
    let snapshot = other.snapshot()?;
    assert_eq!(snapshot.game(&ids[0]).unwrap().title(), "Updated title");
    assert!(snapshot.game(&ids[1]).unwrap().entry.available);
    let mut added = scan(Source::Steam, 3);
    added.entries[0].data.title = "Another update".into();
    other.commit(
        std::slice::from_ref(&added),
        &choose(&added)[2..],
        &View::default(),
    )?;
    assert!(!db.can_undo());
    assert!(db.undo(&[]).is_err());
    Ok(())
}

#[test]
fn stale_membership_draft_is_rejected_without_losing_newer_memberships() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let first = Library::open(&path)?;
    let second = Library::open(&path)?;
    let game = first.add(manual("Game"), Prefs::default())?;
    let p = first.create_playlist("First", &[])?;
    let q = second.create_playlist("Second", std::slice::from_ref(&game))?;
    assert!(
        first
            .set_memberships(&game, std::slice::from_ref(&p))
            .is_err()
    );
    assert_eq!(
        first.snapshot()?.playlist(&q).unwrap().games,
        std::slice::from_ref(&game)
    );
    first.set_memberships(&game, &[p, q])?;
    Ok(())
}

#[test]
fn only_one_desktop_can_dispatch_and_lost_processes_never_get_a_duration() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let a = Library::open_desktop(&path)?;
    assert!(Library::open_desktop(&path).is_err());
    let b = Library::open(&path)?;
    let game = a.add(manual("Game"), Prefs::default())?;
    let event = |id: &str, outcome| Event {
        attempt: id.into(),
        game: game.clone(),
        at: 12,
        outcome,
    };
    assert!(a.event(&event("a", Outcome::Requested))?);
    assert!(a.event(&event("a", Outcome::Started))?);
    assert!(!b.event(&event("b", Outcome::Requested))?);
    assert!(a.event(&event("a", Outcome::Finished(42)))?);
    assert!(a.event(&event("c", Outcome::Requested))?);
    assert!(a.event(&event("c", Outcome::Started))?);
    drop(a);
    let fresh = Library::open_desktop(&path)?;
    assert_eq!(fresh.snapshot()?.game(&game).unwrap().seconds, Some(42));
    assert!(fresh.event(&event("d", Outcome::Requested))?);
    assert!(!fresh.event(&event("c", Outcome::Finished(99)))?);
    Ok(())
}

#[test]
fn cancellation_rolls_back_migration_and_review_survives_source_refresh() -> Result<()> {
    use std::sync::atomic::AtomicBool;
    let db = library();
    let mut original = scan(Source::Steam, 1).entries.remove(0);
    original.data.target = Target::Review("custom command".into());
    let game = Game {
        id: uid(),
        prefs: Prefs {
            target: Some(original.data.target.clone()),
            ..Default::default()
        },
        entry: original,
        ..Default::default()
    };
    let records = vec![("original".into(), game.clone())];
    assert!(
        db.import_legacy_cancellable("old", records.clone(), 0, &AtomicBool::new(true))
            .is_err()
    );
    assert_eq!(db.revision()?, 0);
    assert!(db.legacy_mappings("old")?.is_empty());
    db.import_legacy("old", records, 0)?;
    assert_eq!(db.legacy_mappings("old")?["original"], game.id);
    db.commit(&[scan(Source::Steam, 1)], &[], &View::default())?;
    let snap = db.snapshot()?;
    assert_eq!(snap.game(&game.id).unwrap().target(), game.target());
    assert_eq!(
        snap.game(&game.id).unwrap().entry.data.target,
        Target::Steam("1".into())
    );
    Ok(())
}

#[test]
fn desktop_snapshot_forgets_batch_replaced_by_background_migration() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("library.db");
    let gui = Library::open_desktop(&file)?;
    let s = scan(Source::Steam, 1);
    gui.commit(std::slice::from_ref(&s), &choose(&s), &View::default())?;
    assert!(gui.can_undo());
    let worker = Library::open(&file)?;
    let game = Game {
        id: uid(),
        entry: scan(Source::Steam, 2).entries.pop().unwrap(),
        ..Default::default()
    };
    worker.import_legacy("legacy", vec![("2".into(), game)], worker.revision()?)?;
    assert_eq!(gui.snapshot()?.games.len(), 2);
    assert!(!gui.can_undo());
    Ok(())
}

#[test]
fn launch_info_reads_current_profile_and_overrides_for_one_stable_id() -> Result<()> {
    let db = library();
    let s = scan(Source::Steam, 3);
    let ids = db
        .commit(std::slice::from_ref(&s), &choose(&s), &View::default())?
        .added;
    let mut profile = s.profile;
    profile.root = "/new".into();
    db.set_profile(&profile)?;
    let fresh = manual("override").target;
    db.edit(
        &ids[1],
        Prefs {
            target: Some(fresh.clone()),
            ..Default::default()
        },
    )?;
    let (game, source) = db.launch_info(&ids[1])?;
    assert_eq!(source.root, profile.root);
    assert_eq!(game.target(), &fresh);
    assert_eq!(game, db.snapshot()?.game(&ids[1]).unwrap().clone());
    assert_eq!(
        db.launch_info(&ids[0])?.0.target(),
        &Target::Steam("1".into())
    );
    assert!(db.launch_info("missing").is_err());
    Ok(())
}

#[test]
fn source_settings_upgrade_v1_and_save_atomically() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let old = Db::open(&path)?;
    for sql in include_str!("../src/library/schema.sql")
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        old.query(sql, &[])?;
    }
    old.query("INSERT INTO playlists VALUES('p','Saved','saved',3)", &[])?;
    old.query("UPDATE state SET revision=7", &[])?;
    drop(old);

    let before = std::fs::read(&path)?;
    let preview = Library::inspect(&path)?;
    assert!(preview.auto_add()? && preview.excluded()?.is_empty());
    drop(preview);
    assert_eq!(std::fs::read(&path)?, before);

    let lock = std::fs::File::open(&path)?;
    lock.try_lock()?;
    assert!(Library::open_desktop(&path).is_err());
    assert_eq!(std::fs::read(&path)?, before);
    drop(lock);

    let lib = Library::open_desktop(&path)?;
    let backups = dir.path().join("backups");
    let backup = std::fs::read_dir(&backups)?.next().unwrap()?.path();
    assert_eq!(
        Db::read_only(&backup)?.query("PRAGMA user_version", &[])?[0][0].as_deref(),
        Some("1")
    );
    assert_eq!(
        Library::inspect(&backup)?
            .snapshot()?
            .playlist("p")
            .unwrap()
            .name,
        "Saved"
    );
    assert_eq!(lib.snapshot()?.playlist("p").unwrap().name, "Saved");
    assert_eq!(lib.revision()?, 7);
    assert!(lib.auto_add()?);
    let p = scan(Source::Steam, 0).profile;
    assert!(lib.save_sources(&[p.clone(), p.clone()], false).is_err());
    assert!(lib.snapshot()?.profiles.is_empty() && lib.auto_add()?);
    lib.save_sources(std::slice::from_ref(&p), false)?;
    lib.save_sources(std::slice::from_ref(&p), false)?;
    assert_eq!(lib.revision()?, 8);
    drop(lib);

    let reopened = Library::open(&path)?;
    assert!(!reopened.auto_add()?);
    assert_eq!(reopened.snapshot()?.profiles, [p]);
    assert_eq!(std::fs::read_dir(backups)?.count(), 1);
    reopened.verify()
}

#[test]
fn imp_03_automatic_discovery_is_idempotent_and_uses_current_settings() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let lib = Library::open(&path)?;
    let id = lib
        .refresh(&[scan(Source::Steam, 1)], true)?
        .added
        .remove(0);
    assert!(!lib.can_undo());
    let mut next = scan(Source::Steam, 2);
    next.entries[0].data.title = "Updated".into();
    // Even a worker that started before the settings change cannot add it.
    lib.save_sources(std::slice::from_ref(&next.profile), false)?;
    assert!(
        lib.refresh(std::slice::from_ref(&next), true)?
            .added
            .is_empty()
    );
    assert_eq!(lib.snapshot()?.game(&id).unwrap().title(), "Updated");
    assert!(lib.excluded()?.is_empty());

    let mut changed = next.profile.clone();
    changed.enabled = false;
    lib.save_sources(std::slice::from_ref(&changed), true)?;
    let revision = lib.revision()?;
    assert!(
        lib.refresh(std::slice::from_ref(&next), true)?
            .added
            .is_empty()
    );
    assert_eq!(lib.revision()?, revision);
    changed.enabled = true;
    changed.root = "/moved".into();
    lib.save_sources(std::slice::from_ref(&changed), true)?;
    assert!(
        lib.refresh(std::slice::from_ref(&next), true)?
            .added
            .is_empty()
    );
    next.profile = changed;
    let new = lib.refresh(std::slice::from_ref(&next), true)?.added;
    assert_eq!(new.len(), 1);
    let revision = lib.revision()?;
    drop(lib);

    let reopened = Library::open(&path)?;
    assert!(reopened.auto_add()?);
    assert!(reopened.refresh(&[next], true)?.added.is_empty());
    let snapshot = reopened.snapshot()?;
    assert_eq!(snapshot.revision, revision);
    assert_eq!(snapshot.game(&new[0]).unwrap().title(), "Game 2");
    assert!(snapshot.game(&id).unwrap().entry.available);
    assert_eq!(snapshot.games.len(), 2);
    Ok(())
}

#[test]
fn automatic_additions_are_limited_to_stores_and_never_revive_stale_scans() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let lib = Library::open(&path)?;
    let old_worker = Library::open(&path)?;
    let mut rom = scan(Source::Steam, 1);
    rom.profile.id = "roms".into();
    rom.profile.source = Source::RetroArch;
    let entry = &mut rom.entries[0];
    entry.profile = rom.profile.id.clone();
    entry.source = Source::RetroArch;
    entry.data.target = Target::RetroArch {
        core: "/cores/sample.so".into(),
        rom: "/roms/sample".into(),
        flatpak: false,
    };
    let batch = lib.refresh(&[rom, scan(Source::Steam, 1)], true)?;
    assert_eq!(batch.added.len(), 1);
    assert_eq!(lib.snapshot()?.games[0].source(), Source::Steam);
    let revision = lib.revision()?;
    assert!(
        old_worker
            .refresh(&[scan(Source::Steam, 3)], true)?
            .added
            .is_empty()
    );
    assert_eq!(lib.revision()?, revision);
    Ok(())
}

#[test]
fn review_exclusions_and_undo_survive_background_updates_and_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let lib = Library::open(&path)?;
    let prior = View::default();
    lib.commit_review(&[scan(Source::Steam, 1)], &[], &prior, false)?;
    assert!(!lib.auto_add()? && !lib.can_undo());

    // #1 was already skipped, #2 and #3 are new selections, #4 is newly
    // declined in this batch and #5 is unavailable, so never offered.
    let mut s = scan(Source::Steam, 5);
    s.entries[4].available = false;
    let keys = choose(&s);
    let batch = lib.commit_review(std::slice::from_ref(&s), &keys[1..3], &prior, true)?;
    assert!(lib.auto_add()?);
    assert_eq!(batch.added.len(), 2);
    assert_eq!(lib.excluded()?, [keys[0].clone(), keys[3].clone()].into());
    s.entries[4].available = true;
    let new = lib.refresh(std::slice::from_ref(&s), true)?.added;
    assert_eq!(new.len(), 1);
    assert!(lib.can_undo() && lib.undo_impact()?.is_empty());
    lib.undo(&batch.added[1..])?;
    assert!(lib.snapshot()?.game(&batch.added[1]).is_some());
    assert!(lib.snapshot()?.game(&new[0]).is_some());
    drop(lib);

    let reopened = Library::open(&path)?;
    assert_eq!(
        reopened.excluded()?,
        [keys[0].clone(), keys[1].clone()].into()
    );
    // #4's prior choice was restored. Neither #1 nor #2 returns until
    // specifically checked. A matching external ID on Lutris is independent.
    let discovered = reopened
        .refresh(&[s.clone(), scan(Source::Lutris, 1)], true)?
        .added;
    assert_eq!(discovered.len(), 2);
    let snapshot = reopened.snapshot()?;
    assert_eq!(snapshot.game(&discovered[0]).unwrap().entry.key, "4");
    assert_eq!(
        snapshot.game(&discovered[1]).unwrap().source(),
        Source::Lutris
    );
    assert_eq!(reopened.commit(&[s], &keys[..2], &prior)?.added.len(), 2);
    assert!(reopened.excluded()?.is_empty());
    reopened.verify()
}

#[test]
fn automatic_refresh_preserves_failed_and_partial_locations() -> Result<()> {
    let lib = library();
    let mut s = scan(Source::Lutris, 2);
    let ids = lib.refresh(std::slice::from_ref(&s), true)?.added;
    let list = lib.create_playlist("After Hours", &ids)?;
    let revision = lib.revision()?;
    s.entries.pop();
    s.entries[0].data.title = "Refreshed".into();
    s.error = Some("Disconnected".into());
    lib.refresh(std::slice::from_ref(&s), true)?;
    assert_eq!(lib.revision()?, revision);
    s.error = None;
    s.invalid.push("Unreadable entry".into());
    lib.refresh(std::slice::from_ref(&s), true)?;
    let snap = lib.snapshot()?;
    assert_eq!(snap.game(&ids[0]).unwrap().title(), "Refreshed");
    assert!(snap.game(&ids[1]).unwrap().entry.available);
    s.invalid.clear();
    lib.refresh(&[s], true)?;
    assert!(!lib.snapshot()?.game(&ids[1]).unwrap().entry.available);
    assert!(
        lib.refresh(&[scan(Source::Lutris, 2)], true)?
            .added
            .is_empty()
    );
    let restored = lib.snapshot()?;
    assert!(restored.game(&ids[1]).unwrap().entry.available);
    assert_eq!(restored.playlist(&list).unwrap().games, ids);
    Ok(())
}

#[test]
fn missing_steam_cache_retains_the_provider_value_under_a_local_clear() -> Result<()> {
    let db = library();
    let mut s = scan(Source::Steam, 1);
    s.entries[0].data.developer = "Studio".into();
    let id = db.refresh(std::slice::from_ref(&s), true)?.added.remove(0);
    db.edit(
        &id,
        Prefs {
            developer: Some(String::new()),
            ..Default::default()
        },
    )?;
    s.entries[0].data.developer.clear();
    s.entries[0].data.title = "New title".into();
    db.refresh(std::slice::from_ref(&s), false)?;
    let snap = db.snapshot()?;
    let game = snap.game(&id).unwrap();
    assert_eq!(game.title(), "New title");
    assert_eq!(game.developer(), "");
    assert_eq!(game.entry.data.developer, "Studio");
    s.entries[0].data.developer = "Updated Studio".into();
    db.refresh(&[s], false)?;
    assert_eq!(db.snapshot()?.game(&id).unwrap().developer(), "");
    db.edit(&id, Prefs::default())?;
    assert_eq!(
        db.snapshot()?.game(&id).unwrap().developer(),
        "Updated Studio"
    );
    Ok(())
}

#[test]
fn lost_permission_suspends_automatic_reads_until_reenabled() -> Result<()> {
    let lib = Library::open(Path::new(":memory:"))?;
    let first = scan(Source::Lutris, 1);
    let id = lib
        .refresh(std::slice::from_ref(&first), true)?
        .added
        .remove(0);
    let denied = Scan {
        profile: first.profile.clone(),
        error: Some("Access denied".into()),
        access_denied: true,
        ..Default::default()
    };
    lib.refresh(&[denied], true)?;
    let snap = lib.snapshot()?;
    assert!(!snap.profiles[0].enabled);
    assert!(snap.game(&id).is_some());
    let more = scan(Source::Lutris, 2);
    assert!(
        lib.refresh(std::slice::from_ref(&more), true)?
            .added
            .is_empty()
    );
    lib.save_sources(&[first.profile], true)?;
    assert_eq!(lib.refresh(&[more], true)?.added.len(), 1);
    Ok(())
}
