//! Reproducible CPU / SQLite timings. These do not measure first paint or input latency.
use anyhow::Result;
use cartridges::{library::Library, model::*};
use std::{hint::black_box, time::Instant};

fn timings(label: &str, n: usize, mut run: impl FnMut(usize) -> Result<()>) -> Result<()> {
    let mut times = Vec::with_capacity(n);
    for i in 0..n {
        let start = Instant::now();
        run(i)?;
        times.push(start.elapsed());
    }
    times.sort();
    eprintln!(
        "{label}   n={n}   p50={:?}   p95={:?}",
        times[n / 2],
        times[(n * 95).div_ceil(100) - 1]
    );
    Ok(())
}

#[test]
#[ignore = "Run on an idle host with cargo test --release --test performance -- --ignored --nocapture"]
fn library_10k() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.sqlite3");
    let profile = Profile {
        id: uid(),
        source: Source::Steam,
        enabled: true,
        ..Default::default()
    };
    let entries = (1..=10_000)
        .map(|i| {
            let key = i.to_string();
            Candidate {
                profile: profile.id.clone(),
                key: key.clone(),
                source: Source::Steam,
                available: true,
                data: Metadata {
                    title: format!("Game {i:05}"),
                    developer: format!("Studio {}", i % 100),
                    last_played: (i % 4 != 0).then_some(1_700_000_000 - i * 60),
                    target: Target::Steam(key),
                    ..Default::default()
                },
            }
        })
        .collect::<Vec<_>>();
    let keys = entries
        .iter()
        .map(|g| (g.profile.clone(), g.key.clone()))
        .collect::<Vec<_>>();
    let db = Library::open(&path)?;
    db.commit(
        &[Scan {
            profile,
            entries,
            ..Default::default()
        }],
        &keys,
        &View::default(),
    )?;
    drop(db);
    timings("Open, snapshot and order", 30, |_| {
        let db = Library::open_desktop(&path)?;
        assert_eq!(db.snapshot()?.visible(&View::default()).len(), 10000);
        Ok(())
    })?;
    let db = Library::open_desktop(&path)?;
    let snap = db.snapshot()?;
    timings("Filter and order", 100, |i| {
        let query = match i % 4 {
            0 => "g".into(),
            1 => format!("studio {i}"),
            2 => format!("{i:02}"),
            _ => "absent".into(),
        };
        black_box(snap.visible(&View {
            query,
            ..Default::default()
        }));
        Ok(())
    })?;
    timings("Resolve launch identity", 100, |i| {
        black_box(db.launch_info(&snap.games[(i * 73) % 10_000].id)?);
        Ok(())
    })
}
