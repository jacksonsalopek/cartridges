use cartridges::{
    model::{Profile, Scan, Source, Target, retroarch_key},
    sources::{roots, scan},
};
use serde_json::json;
use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
use tempfile::tempdir;

fn profile(root: &Path) -> Profile {
    Profile {
        id: "emulator".into(),
        source: Source::RetroArch,
        root: root.into(),
        enabled: true,
        ..Default::default()
    }
}

fn inspect(root: &Path) -> Scan {
    scan(&profile(root), &AtomicBool::new(false))
}

fn write(path: PathBuf, content: impl AsRef<[u8]>) -> PathBuf {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    path
}

#[test]
fn native_and_flatpak_profiles_with_item_or_default_core_and_local_boxart() {
    let locations = roots(Source::RetroArch);
    assert!(locations.iter().any(|p| p.ends_with("retroarch")));
    assert!(
        locations
            .iter()
            .any(|p| p.ends_with("org.libretro.RetroArch/config/retroarch"))
    );
    for flatpak in [false, true] {
        let tmp = tempdir().unwrap();
        let root = tmp.path().join(if flatpak {
            "org.libretro.RetroArch/config/retroarch"
        } else {
            "retroarch"
        });
        let config = write(
            root.join("retroarch.cfg"),
            "playlist_directory = \":/My playlists\"\nthumbnails_directory = \":/images\"\nlibretro_directory = \":/cores\"\n",
        );
        let core = write(root.join("cores/mgba_libretro.so"), []);
        let other = write(root.join("cores/other_libretro.so"), []);
        let first = write(root.join("My Games/A.gba"), []);
        let second = write(root.join("My Games/B.gba"), []);
        let art = write(root.join("images/Handheld/Named_Boxarts/A_B_C.png"), []);
        let list = json!({"default_core_path":"mgba_libretro.so","items":[
            {"path":first,"label":"A&B/C","core_path":"DETECT"},
            {"path":second,"label":"B","core_path":other}
        ]})
        .to_string();
        let file = write(root.join("My playlists/Handheld.lpl"), &list);
        for chosen in [&root, &config] {
            let scan = inspect(chosen);
            assert!(scan.error.is_none() && scan.invalid.is_empty());
            assert_eq!(scan.entries.len(), 2);
            assert!(scan.entries.iter().all(|item| item.available && item.data.platform.as_deref()==Some("Handheld")));
            assert_eq!(
                scan.entries[0].data.target,
                Target::RetroArch {
                    core: core.clone(),
                    rom: first.clone(),
                    flatpak
                }
            );
            assert_eq!(scan.entries[0].data.cover.as_ref(), Some(&art));
            assert_eq!(scan.entries[0].key, retroarch_key(first.to_str().unwrap()));
            assert_eq!(
                scan.entries[1].data.target,
                Target::RetroArch {
                    core: other.clone(),
                    rom: second.clone(),
                    flatpak
                }
            );
        }
        assert_eq!(fs::read_to_string(file).unwrap(), list);
    }
}

#[test]
fn recover_only_one_unambiguous_disc_wrapper_and_preserve_original_key() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let core = write(root.join("cores/rpcs3_launcher_libretro.so"), []);
    let other = write(root.join("cores/other_libretro.so"), []);
    let suffix = "PS3_GAME/USRDIR/EBOOT.BIN";
    let title = root.join("Game");
    let original = title.join(suffix);
    let moved = write(title.join("wrapper").join(suffix), []);
    let list = root.join("playlists/Console.lpl");
    let set_core = |selected: &Path| {
        write(
            list.clone(),
            json!({"items":[{"path":original,"label":"Title","core_path":selected}]}).to_string(),
        );
    };
    set_core(&other);
    assert!(!inspect(root).entries[0].available);
    set_core(&core);
    let scan = inspect(root);
    assert!(scan.entries[0].available);
    assert_eq!(
        scan.entries[0].key,
        retroarch_key(original.to_str().unwrap())
    );
    assert_eq!(
        scan.entries[0].data.target,
        Target::RetroArch {
            core: core.clone(),
            rom: moved.clone(),
            flatpak: false
        }
    );
    write(title.join("another").join(suffix), []);
    assert!(!inspect(root).entries[0].available);
    write(original.clone(), []);
    assert_eq!(
        inspect(root).entries[0].data.target,
        Target::RetroArch {
            core,
            rom: original,
            flatpak: false
        }
    );
}

#[test]
fn recovery_rejects_symlinks_deeper_matches_and_large_folders() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let core = write(root.join("cores/rpcs3_launcher_libretro.so"), []);
    let suffix = "PS3_GAME/USRDIR/EBOOT.BIN";
    let title = root.join("Game");
    let original = title.join(suffix);
    write(
        root.join("playlists/System.lpl"),
        json!({"items":[{"path":original,"label":"Title","core_path":core}]}).to_string(),
    );
    write(title.join("wrapper/nested").join(suffix), []);
    symlink(title.join("wrapper/nested"), title.join("alias")).unwrap();
    assert!(!inspect(root).entries[0].available);
    write(title.join("proper").join(suffix), []);
    for i in 0..256 {
        write(title.join(i.to_string()), []);
    }
    assert!(!inspect(root).entries[0].available);
}

#[test]
fn missing_core_rom_or_untrusted_core_stays_unavailable() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("retroarch");
    let outside = write(tmp.path().join("secret_libretro.so"), []);
    let own = write(root.join("cores/real_libretro.so"), []);
    let alias = root.join("cores/alias_libretro.so");
    symlink(&outside, &alias).unwrap();
    let rom = write(root.join("Game.rom"), []);
    let list = root.join("playlists/System.lpl");
    for core in [
        alias,
        outside,
        root.join("cores/missing_libretro.so"),
        own.clone(),
    ] {
        if core == own {
            fs::remove_file(&rom).unwrap();
        }
        write(
            list.clone(),
            json!({"items":[{"path":rom,"label":"Title","core_path":core}]}).to_string(),
        );
        let scan = inspect(&root);
        assert!(scan.error.is_none());
        assert_eq!(scan.entries.len(), 1);
        assert!(!scan.entries[0].available);
    }
    fs::rename(root.join("cores"), tmp.path().join("other")).unwrap();
    symlink(tmp.path().join("other"), root.join("cores")).unwrap();
    write(rom, []);
    assert!(!inspect(&root).entries[0].available);
}

#[test]
fn malformed_or_duplicate_rows_do_not_hide_healthy_entries() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let core = write(root.join("cores/safe_libretro.so"), []);
    let rom = write(root.join("A.gba"), []);
    let duplicate = write(root.join("B.gba"), []);
    let art = write(root.join("unrelated.png"), []);
    let folder = root.join("thumbnails/System/Named_Boxarts");
    fs::create_dir_all(&folder).unwrap();
    symlink(art, folder.join("Title.png")).unwrap();
    write(
        root.join("playlists/System.lpl"),
        json!({"items":[
            {"label":"Title","path":rom,"core_path":core},
            {"label":"Also","path":duplicate,"core_path":core},
            {"label":"Alias","path":duplicate,"core_path":core},
            {"label":"Unassigned","path":root.join("detected"),"core_path":"DETECT"},
            {"label":"Relative","path":"../escaped","core_path":core},
            {"label":"Invalid","path":root.join("bad"),"core_path":root.join("cores/bad.so")},
            42
        ]})
        .to_string(),
    );
    write(root.join("playlists/Broken.lpl"), "{");
    let scan = inspect(root);
    assert!(scan.error.is_none());
    assert_eq!(scan.invalid.len(), 6);
    assert_eq!(scan.entries.len(), 1);
    assert!(scan.entries[0].available);
    assert_eq!(scan.entries[0].data.cover, None);
}

#[test]
fn inaccessible_disabled_cancelled_or_ambiguous_config_never_claim_valid_results() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    assert!(inspect(root).error.is_some());
    let mut profile = profile(root);
    profile.enabled = false;
    let disabled = scan(&profile, &AtomicBool::new(false));
    assert!(disabled.error.is_none() && disabled.entries.is_empty());
    profile.enabled = true;
    let cancelled = scan(&profile, &AtomicBool::new(true));
    assert_eq!(cancelled.error.as_deref(), Some("Scan cancelled"));
    assert!(cancelled.entries.is_empty());
    write(
        root.join("retroarch.cfg"),
        "playlist_directory = \":/one\"\nplaylist_directory = \":/two\"",
    );
    fs::create_dir(root.join("one")).unwrap();
    fs::create_dir(root.join("two")).unwrap();
    assert!(inspect(root).error.is_some());
}
