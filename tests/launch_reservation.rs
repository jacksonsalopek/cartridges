use anyhow::Result;
use cartridges::{launch::Coordinator, library::Library, model::*};
use std::{fs, os::unix::fs::PermissionsExt, sync::mpsc, time::Duration};
#[test]
fn two_coordinators_same_db_only_one_reserves_and_dispatches() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("lib");
    let game = dir.path().join("game");
    fs::write(&game, "#!/bin/sh\necho played >> dispatch\nsleep 0.1\n")?;
    fs::set_permissions(&game, fs::Permissions::from_mode(0o700))?;
    let a = Library::open_desktop(&file)?;
    let b = Library::open(&file)?;
    let id = a.add(
        Metadata {
            title: "Hades".into(),
            target: Target::Manual {
                exe: game,
                cwd: Some(dir.path().into()),
                args: vec![],
            },
            ..Default::default()
        },
        Prefs::default(),
    )?;
    let snap = a.snapshot()?;
    let g = snap.game(&id).unwrap();
    let mut c = Coordinator::default();
    let mut second = Coordinator::default();
    let (tx, rx) = mpsc::channel();
    c.start_recorded(
        g,
        None,
        |e| a.event(e),
        move |event| tx.send(event).unwrap(),
    )?;
    assert!(
        second
            .start_recorded(g, None, |e| b.event(e), |_| panic!())
            .is_err()
    );
    assert!(!second.pending(&id));
    for _ in 0..2 {
        let e = rx.recv_timeout(Duration::from_secs(2))?;
        assert!(c.accept(&e));
        assert!(a.event(&e)?);
    }
    assert_eq!(fs::read_to_string(dir.path().join("dispatch"))?, "played\n");
    assert!(a.snapshot()?.game(&id).unwrap().last_played.is_some());
    Ok(())
}
