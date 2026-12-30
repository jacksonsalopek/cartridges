//! End-to-end first run, against disposable game and emulator metadata only.
#![cfg(feature = "desktop")]
use anyhow::Result;
use cartridges::{
    library::Library,
    model::{Scope, Source, Target, retroarch_key},
};
use serde_json::json;
use std::{fs, path::Path, process::Command};

fn app(home: &Path, library: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_cartridges"));
    c.env_clear()
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .arg("--library-dir")
        .arg(library);
    c
}

#[test]
fn import_and_reopen_real_profiles_without_a_display() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let home = temp.path();
    let root = home.join("native");
    let retro = home.join(".config/retroarch");
    let legacy = home.join(".local/share/cartridges/games");
    fs::create_dir_all(&legacy)?;
    fs::create_dir_all(retro.join("cores"))?;
    fs::create_dir_all(retro.join("playlists"))?;
    fs::write(retro.join("retroarch.cfg"), "")?;
    let core = retro.join("cores/example_libretro.so");
    fs::write(&core, "not an actual core")?;
    let mut items = Vec::new();
    for (n, flag) in ["active", "hidden", "removed", "blacklisted", "edited"]
        .iter()
        .enumerate()
    {
        let rom = home.join(format!("Example {n}'s game.rom"));
        fs::write(&rom, [])?;
        let key = format!("retroarch_{}", retroarch_key(rom.to_str().unwrap()));
        let mut command = shell_words::join([
            "retroarch",
            "-L",
            core.to_str().unwrap(),
            rom.to_str().unwrap(),
        ]);
        if *flag == "edited" {
            command.push_str(" --extra");
        }
        let record = json!({"game_id":key,"name":format!("My label {n}"),"version":1.5,
            "source":"retroarch","executable":command,"added":100,"last_played":50,
            "removed":*flag=="removed","hidden":*flag=="hidden","blacklisted":*flag=="blacklisted"});
        fs::write(legacy.join(format!("{key}.json")), record.to_string())?;
        items.push(json!({"path":rom,"label":"From source","core_path":"DETECT"}));
    }
    let playlist = json!({"default_core_path":core, "items":items});
    fs::write(retro.join("playlists/Console.lpl"), playlist.to_string())?;
    let scan = app(home, &root).arg("--scan").output()?;
    assert!(scan.status.success());
    assert!(!root.exists());
    let import = app(home, &root).arg("--import-local").output()?;
    assert!(import.status.success(), "{:?}", import.stderr);
    let dbpath = root.join("data/library.sqlite3");
    let db = Library::inspect(&dbpath)?;
    let snap = db.snapshot()?;
    assert_eq!(snap.games.len(), 4);
    assert_eq!(snap.count(&Scope::Hidden), 2);
    assert_eq!(snap.count(&Scope::Platform("Console".into())), 2);
    assert_eq!(snap.platforms()["Console"], 2);
    assert_eq!(snap.count(&Scope::Source(Source::RetroArch)), 2);
    assert_eq!(
        snap.profiles
            .iter()
            .filter(|p| p.source == Source::RetroArch)
            .count(),
        1
    );
    let game = |n| {
        snap.games
            .iter()
            .find(|g| g.title() == format!("My label {n}"))
            .unwrap()
    };
    assert!(matches!(game(0).target(), Target::RetroArch { .. }));
    assert!(game(0).entry.available);
    assert_eq!(game(0).last_played, Some(50));
    assert!(game(1).prefs.hidden);
    assert!(!game(3).entry.available);
    assert!(matches!(game(4).target(), Target::Review(_)));
    let before = fs::read(&dbpath)?;
    // Once initialized, updates use the saved profiles. Another GTK data
    // folder appearing later must not block the read-only check or reopen.
    fs::create_dir_all(home.join(".var/app/page.kramo.Cartridges/data/cartridges/games"))?;
    assert!(app(home, &root).arg("--scan").output()?.status.success());
    assert!(
        app(home, &root)
            .arg("--import-local")
            .output()?
            .status
            .success()
    );
    assert_eq!(before, fs::read(dbpath)?);
    Ok(())
}

#[test]
fn overlapping_destination_does_not_touch_a_legacy_directory() -> Result<()> {
    let home = tempfile::tempdir()?;
    let old = home.path().join("legacy");
    fs::create_dir_all(old.join("games"))?;
    let link = home.path().join("alias");
    std::os::unix::fs::symlink(&old, &link)?;
    for root in [old.clone(), link.join("subdirectory")] {
        let output = app(home.path(), &root)
            .arg("--legacy-dir")
            .arg(&old)
            .arg("--import-local")
            .output()?;
        assert!(!output.status.success());
        assert_eq!(fs::read_dir(&old)?.count(), 1);
    }
    Ok(())
}
