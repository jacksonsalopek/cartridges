//! Reproducible on-disk fixtures. No personal libraries, source clients or
//! network access are used.
use anyhow::Result;
use cartridges::{
    model::{Profile, Scan, Source, Target, uid},
    sources::{roots, scan},
    sqlite::Db,
};
use std::{fs, path::Path, sync::atomic::AtomicBool};

fn write(root: &Path, name: &str, text: &str) -> Result<()> {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap())?;
    Ok(fs::write(path, text)?)
}

fn profile(source: Source, root: &Path) -> Profile {
    Profile {
        id: uid(),
        source,
        root: root.into(),
        enabled: true,
        scanned: None,
    }
}
fn read(p: &Profile) -> Scan {
    scan(p, &AtomicBool::new(false))
}
fn fixture(root: &Path, source: Source) -> Result<()> {
    match source {
        Source::Steam => write(
            root,
            "steamapps/appmanifest_123.acf",
            r#"
            // Whitespace, nesting, escaped titles and capitalization matter.
            "AppState" { "appid" "123" "name" "A \"name\"" "StateFlags" "6"
                    "LastPlayed" "1700000000" "UserConfig" { "name" "ignored" } }
        "#,
        )?,
        Source::Heroic => write(
            root,
            "legendaryConfig/legendary/installed.json",
            r#"{
            "Example":{"title":"Example","executable":"ignored.exe"},
            "Extra":{"title":"Expansion","is_dlc":true}
        }"#,
        )?,
        Source::Lutris => {
            let db = Db::open(&root.join("pga.db"))?;
            db.query("CREATE TABLE games(id INTEGER PRIMARY KEY,name,slug,installed,playtime,lastplayed,year)",&[])?;
            db.query("INSERT INTO games VALUES(123,'Example','example',1,1.5,1700000000,2019),(124,'Other','unknown',0,0,0,2020)",&[])?;
        }
        Source::Itch => {
            fs::create_dir_all(root.join("db"))?;
            let db = Db::open(&root.join("db/butler.db"))?;
            db.query(
                "CREATE TABLE caves(id,game_id,upload_id,seconds_run,morphing)",
                &[],
            )?;
            db.query("CREATE TABLE games(id,title)", &[])?;
            db.query("INSERT INTO caves VALUES('cave-one',123,10,15,0)", &[])?;
            db.query("INSERT INTO games VALUES(123,'Example'),(124,'Other')", &[])?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

#[test]
fn identity_is_stable_across_scans_and_a_move() -> Result<()> {
    for (source, key, target) in [
        (Source::Steam, "123", Target::Steam("123".into())),
        (
            Source::Heroic,
            "legendary:Example",
            Target::Heroic {
                store: "legendary".into(),
                id: "Example".into(),
            },
        ),
        (Source::Lutris, "123", Target::Lutris("123".into())),
        (Source::Itch, "cave-one", Target::Itch("123:10".into())),
    ] {
        let dir = tempfile::tempdir()?;
        let mut p = profile(source, &dir.path().join("original"));
        fs::create_dir(&p.root)?;
        fixture(&p.root, source)?;
        let first = read(&p);
        assert!(
            first.error.is_none() && first.invalid.is_empty(),
            "{first:?}"
        );
        assert_eq!(first.entries.len(), 1);
        let entry = &first.entries[0];
        assert_eq!(entry.profile, p.id);
        assert_eq!(entry.key, key);
        assert_eq!(entry.source, source);
        assert!(entry.available);
        assert_eq!(entry.data.target, target);
        assert_eq!(read(&p).entries, first.entries);
        let moved = dir.path().join("moved");
        fs::rename(&p.root, &moved)?;
        let missing = read(&p);
        assert!(missing.error.is_some() && missing.entries.is_empty());
        assert!(!p.root.exists());
        p.root = moved;
        assert_eq!(read(&p).entries, first.entries);
        assert!(scan(&p, &AtomicBool::new(true)).error.is_some());
        p.enabled = false;
        assert!(read(&p).entries.is_empty());
    }
    Ok(())
}

#[test]
fn steam_follows_libraries_and_isolates_malformed_manifests() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let p = profile(Source::Steam, root);
    fixture(root, Source::Steam)?;
    let second = root.join("extra library");
    write(
        root,
        "steamapps/libraryfolders.vdf",
        &format!(
            r#""LibraryFolders" {{ "0" {{ "path" "{}" }} "1" {{ "path" "{}" }} }}"#,
            root.display(),
            second.display()
        ),
    )?;
    write(
        &second,
        "steamapps/appmanifest_23.acf",
        r#""AppState" { "appid" "23" "name" "Unavailable" "StateFlags" "1" }"#,
    )?;
    write(
        root,
        "steamapps/appmanifest_24.acf",
        r#""AppState" { "appid" "25" "name" "Wrong ID" "StateFlags" "4" }"#,
    )?;
    write(
        root,
        "steamapps/appmanifest_25.acf",
        r#""AppState" { "appid" "25" "#,
    )?;
    write(
        root,
        "appcache/librarycache/123/library_600x900.jpg",
        "cover",
    )?;
    let result = read(&p);
    assert_eq!(result.invalid.len(), 2, "{result:?}");
    assert_eq!(result.entries.len(), 2);
    assert_eq!(result.entries[0].data.title, r#"A "name""#);
    assert_eq!(result.entries[0].data.last_played, Some(1700000000));
    assert!(result.entries[0].data.cover.as_ref().unwrap().is_file());
    assert!(!result.entries[1].available);
    fixture(&second, Source::Steam)?;
    assert!(read(&p).entries.iter().all(|e| e.key != "123"));
    Ok(())
}

#[test]
fn steam_local_developer_cache_is_optional_and_id_scoped() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fixture(root, Source::Steam)?;
    let p = profile(Source::Steam, root);
    let cache = root.join("appcache/appinfo.vdf");
    fs::create_dir_all(root.join("appcache/appinfo"))?;
    let developer = || {
        let scan = read(&p);
        assert!(scan.error.is_none() && scan.invalid.is_empty());
        assert_eq!(scan.entries.len(), 1);
        assert_eq!(scan.entries[0].data.target, Target::Steam("123".into()));
        scan.entries[0].data.developer.clone()
    };
    let words = |values: &[u32]| {
        values
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>()
    };
    let record = |id, data: &[u8]| {
        let mut record = words(&[id, data.len() as u32 + 60]);
        record.extend([0; 60]);
        record.extend(data);
        record
    };
    assert_eq!(developer(), "");
    let mut v40 = words(&[0x07564428, 1]);
    v40.extend(record(
        124,
        b"\0appinfo\0\0common\0\x01type\0Tool\0\x08\x08\x08",
    ));
    v40.extend(record(
        123,
        b"\0appinfo\0\0extended\0\x01developer\0Studio\0\x08\x08\x08",
    ));
    v40.extend([0; 4]);
    fs::write(&cache, v40)?;
    assert_eq!(developer(), "Studio");

    // Version 41 stores keys by index into a shared table at the end.
    let table = b"appinfo\0extended\0developer\0";
    let blob = b"\0\0\0\0\0\0\x01\0\0\0\x01\x02\0\0\0Studio Two\0\x08\x08\x08";
    let mut v41 = words(&[0x07564429, 1]);
    let app = record(123, blob);
    v41.extend((20 + app.len() as u64).to_le_bytes());
    v41.extend(app);
    v41.extend(words(&[0, 3]));
    v41.extend(table);
    fs::write(&cache, &v41)?;
    assert_eq!(developer(), "Studio Two");
    for n in [0, 12, v41.len() - 1] {
        fs::write(&cache, &v41[..n])?;
        assert_eq!(developer(), "");
    }
    // A verified tool is excluded, even when its title looks like a game.
    let mut tool = words(&[0x07564428, 1]);
    tool.extend(record(
        123,
        b"\0appinfo\0\0common\0\x01type\0Tool\0\x08\x08\x08",
    ));
    tool.extend([0; 4]);
    fs::write(&cache, tool)?;
    assert!(read(&p).entries.is_empty());

    fs::remove_file(cache)?;
    let size = blob.len() as u32 + 20;
    let mut v42 = words(&[
        0x0756442a,
        1,
        12,
        256,
        1,
        20,
        3,
        table.len() as u32,
        size,
        0,
        0,
    ]);
    v42.extend(words(&[123, 0, size, 4, 0]));
    v42.extend(table);
    v42.extend([0; 20]);
    v42.extend(blob);
    fs::write(root.join("appcache/appinfo/appinfo_0c.vdf"), v42)?;
    assert_eq!(developer(), "Studio Two");
    Ok(())
}

#[test]
fn heroic_store_namespace_and_installed_index_are_authoritative() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let p = profile(Source::Heroic, root);
    fixture(root, Source::Heroic)?;
    write(
        root,
        "gog_store/installed.json",
        r#"{"installed":[{"appName":"Example"},{"appName":"bad/path","title":"Invalid"}]}"#,
    )?;
    write(
        root,
        "store_cache/gog_library.json",
        r#"{"games":[
        {"app_name":"Example","title":"Example","developer":"Studio","is_installed":false},
        {"app_name":"Owned","title":"Owned but not installed","is_installed":true}
    ]}"#,
    )?;
    write(
        root,
        "nile_config/nile/installed.json",
        r#"[{"title":"Example","id":"Example"}]"#,
    )?;
    write(
        root,
        "sideload_apps/library.json",
        r#"{"games":[{"app_name":"Example","title":"Example","is_installed":true}]}"#,
    )?;
    let result = read(&p);
    assert_eq!(result.invalid.len(), 1);
    assert_eq!(
        result
            .entries
            .iter()
            .map(|e| e.key.as_str())
            .collect::<Vec<_>>(),
        [
            "gog:Example",
            "legendary:Example",
            "nile:Example",
            "sideload:Example"
        ]
    );
    assert_eq!(result.entries[0].data.developer, "Studio");
    assert!(result.entries.iter().all(|e| e.data.title == "Example"));
    write(root, "gog_store/installed.json", "{}")?;
    let partial = read(&p);
    assert_eq!(partial.entries.len(), 3);
    assert_eq!(partial.invalid.len(), 1);
    Ok(())
}

#[test]
fn lutris_uses_record_id_and_hours_without_database_changes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let p = profile(Source::Lutris, root);
    fixture(root, Source::Lutris)?;
    write(root, "coverart/example.jpg", "test")?;
    let path = root.join("pga.db");
    let before = fs::read(&path)?;
    let results = read(&p);
    let data = &results.entries[0].data;
    assert_eq!(data.year, Some(2019));
    assert_eq!(data.last_played, Some(1700000000));
    assert_eq!(data.seconds, Some(5400));
    assert_eq!(data.cover, Some(root.join("coverart/example.jpg")));
    assert_eq!(before, fs::read(&path)?);
    fs::remove_file(&path)?;
    assert!(read(&p).error.is_some());
    assert!(!path.exists());
    Ok(())
}

#[test]
fn itch_preserves_installations_and_rejects_ambiguous_handoffs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fixture(root, Source::Itch)?;
    let p = profile(Source::Itch, root);
    let db = Db::open(&root.join("db/butler.db"))?;
    db.query(
        "INSERT INTO caves VALUES('two',123,20,5,0),('three',124,30,1,1)",
        &[],
    )?;
    let first = read(&p);
    assert_eq!(first.entries.len(), 3);
    assert_eq!(first.entries[0].data.seconds, Some(15));
    assert!(!first.entries[2].available);
    db.query("UPDATE caves SET upload_id=10 WHERE id='two'", &[])?;
    let ambiguous = read(&p);
    assert_eq!(ambiguous.entries.len(), 1);
    assert_eq!(ambiguous.invalid.len(), 2);
    Ok(())
}

#[test]
fn explicit_roots_are_never_replaced_with_defaults() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for source in Source::SCANNABLE {
        assert!(!roots(source).is_empty());
        let empty = profile(source, dir.path());
        let result = read(&empty);
        assert!(result.error.is_some());
        assert_eq!(result.profile.root, empty.root);
    }
    assert_eq!(fs::read_dir(dir.path())?.count(), 0);
    Ok(())
}

#[test]
fn oversized_heroic_metadata_cannot_poison_an_import() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let p = profile(Source::Heroic, dir.path());
    let install = "legendaryConfig/legendary/installed.json";
    let index = serde_json::json!({"ID":{"title":"Example","description":"x".repeat(18*1024*1024),"developer":"x".repeat(4097)}});
    write(&p.root, install, &index.to_string())?;
    let result = read(&p);
    assert_eq!(result.entries.len(), 1);
    assert!(result.entries[0].data.description.is_empty());
    assert!(result.entries[0].data.developer.is_empty());
    write(
        &p.root,
        install,
        r#"{"ID":{"title":"First"},"ID":{"title":"Second"}}"#,
    )?;
    let result = read(&p);
    assert!(result.entries.is_empty());
    assert_eq!(result.invalid.len(), 1);
    Ok(())
}

#[test]
fn a_tool_like_title_is_not_a_tool_id() -> Result<()> {
    let dir = tempfile::tempdir()?;
    write(
        dir.path(),
        "steamapps/appmanifest_31.acf",
        r#""AppState" { "appid" "31" "name" "Proton Drive" "StateFlags" "4" }"#,
    )?;
    let result = read(&profile(Source::Steam, dir.path()));
    assert_eq!(result.entries[0].data.title, "Proton Drive");
    Ok(())
}
