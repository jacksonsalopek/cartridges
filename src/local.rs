//! A one-time, explicit import into the native library. The normal GUI never
//! starts a scan or promotes discovered launch commands on startup.
use super::*;
use anyhow::bail;
use std::{collections::HashSet, env};

#[derive(Default)]
pub struct Options {
    pub root: Option<PathBuf>,
    legacy: Option<PathBuf>,
    scan: bool,
    import: bool,
    help: bool,
}

impl Options {
    pub fn parse() -> Result<Self> {
        let mut args = env::args_os().skip(1);
        let mut options = Self::default();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--library-dir") => {
                    options.root = Some(args.next().context("Specify a library directory")?.into());
                }
                Some("--legacy-dir") => {
                    options.legacy = Some(
                        args.next()
                            .context("Specify the GTK data directory")?
                            .into(),
                    );
                }
                Some("--import-local") => options.import = true,
                Some("--scan") => options.scan = true,
                Some("--help" | "-h") => options.help = true,
                _ => bail!("Unknown option. Run cartridges --help for usage"),
            }
        }
        ensure!(
            !(options.scan && options.import),
            "Choose --scan or --import-local"
        );
        ensure!(
            options.scan || options.import || options.legacy.is_none(),
            "Use --legacy-dir with --scan or --import-local"
        );
        Ok(options)
    }

    /// Return true if the command is complete and no GUI should be started.
    pub fn run(&self) -> Result<bool> {
        if self.help {
            println!(
                "cartridges [--library-dir DIR] [--scan | --import-local] [--legacy-dir DIR]\n\
                Without a command, open the desktop library.\n\
                --scan           Preview local installations and GTK migration counts read-only.\n\
                --import-local   Copy the old library and import valid games from detected sources.\n\
                --legacy-dir     Choose a GTK Cartridges data folder containing games/.\n\
                --library-dir    Keep app data, preferences and cache under a separate directory."
            );
            return Ok(true);
        }
        if !(self.scan || self.import) {
            return Ok(false);
        }
        ensure!(
            env::var_os("CARTRIDGES_FIXTURE").is_none(),
            "Real imports are disabled in the design demo"
        );
        let stop = AtomicBool::new(false);
        let paths = Paths::resolve(self.root.as_deref())?;
        let database = paths.data.join("library.sqlite3");
        let snapshot = if database.try_exists()? {
            Library::inspect(&database)?.snapshot()?
        } else {
            Snapshot::default()
        };
        // Initialize once. A repeated GTK copy can otherwise create a second
        // profile for a source added independently in the meantime.
        if !snapshot.games.is_empty() {
            if self.scan {
                discover(&snapshot, &stop);
            } else {
                println!("Library already initialized. Use Import Games to review changes.");
            }
            summary(&snapshot);
            return Ok(true);
        }
        let legacy = if let Some(path) = &self.legacy {
            Some(path.clone())
        } else {
            let mut dirs = migration::locations();
            ensure!(
                dirs.len() <= 1,
                "Multiple older libraries found. Choose one with --legacy-dir"
            );
            dirs.pop()
        };
        let preview = legacy
            .as_deref()
            .map(|root| {
                paths.ensure_separate(root)?;
                migration::preview(root)
            })
            .transpose()?;
        if let Some(preview) = &preview {
            println!(
                "GTK library   {} ready   {} disabled   {} for review   {} malformed   {} conflicts   {} covers",
                preview.ready,
                preview.unsupported,
                preview.review,
                preview.malformed,
                preview.conflicts,
                preview.covers()
            );
        }
        if self.scan {
            discover(&snapshot, &stop);
        } else {
            let paths = Paths::for_root(self.root.as_deref())?;
            let mut db = Library::open_desktop(&database)?;
            ensure!(
                db.snapshot()?.games.is_empty(),
                "Library changed. Scan again"
            );
            let mut removed = HashSet::new();
            if let Some(preview) = preview {
                let report = migration::activate_into(&preview, &mut db, &paths.data, &stop)?;
                println!(
                    "GTK library   {} copied   {} skipped   {} conflicts",
                    report.imported, report.skipped, report.conflicts
                );
                removed = preview.removed;
            }
            let snapshot = db.snapshot()?;
            let scans = discover(&snapshot, &stop);
            let known: HashSet<_> = snapshot
                .games
                .iter()
                .map(|g| (&g.entry.profile, &g.entry.key))
                .collect();
            let selected: Vec<_> = scans
                .iter()
                .flat_map(|s| &s.entries)
                .filter(|e| {
                    e.available
                        && !known.contains(&(&e.profile, &e.key))
                        && !removed.contains(&(e.source, e.key.clone()))
                })
                .map(|e| (e.profile.clone(), e.key.clone()))
                .collect();
            if !scans.is_empty() {
                let batch = db.commit(&scans, &selected, &View::default())?;
                println!(
                    "New installations   {} added   {} skipped",
                    batch.added.len(),
                    batch.skipped
                );
            }
            db.verify()?;
            summary(&db.snapshot()?);
        }
        Ok(true)
    }
}

fn summary(snap: &Snapshot) {
    let visible = snap.count(&Scope::All);
    println!(
        "Library   {visible} visible   {} hidden   {} visible with targets   {} covers   {} emulator systems",
        snap.count(&Scope::Hidden),
        snap.games
            .iter()
            .filter(|g| !g.prefs.hidden
                && g.entry.available
                && !matches!(g.target(), Target::Review(_) | Target::Unsupported))
            .count(),
        snap.games
            .iter()
            .filter(|g| g.cover().is_some_and(|p| p.is_file()))
            .count(),
        snap.platforms().len()
    );
}

fn discover(snapshot: &Snapshot, stop: &AtomicBool) -> Vec<Scan> {
    let mut scans = Vec::new();
    for source in Source::SCANNABLE {
        let profiles: Vec<_> = snapshot
            .profiles
            .iter()
            .filter(|p| p.source == source)
            .collect();
        let mut p = match profiles.as_slice() {
            [] => Profile {
                source,
                id: uid(),
                enabled: true,
                ..Default::default()
            },
            [p] => (*p).clone(),
            _ => {
                println!(
                    "{}   multiple profiles, review in Import Games",
                    source.label()
                );
                continue;
            }
        };
        if p.root.as_os_str().is_empty() {
            let roots: Vec<_> = sources::roots(source)
                .into_iter()
                .filter(|p| p.is_dir())
                .collect();
            match roots.as_slice() {
                [] => {
                    println!("{}   no local folder found", source.label());
                    continue;
                }
                [root] => p.root = root.clone(),
                _ => {
                    println!(
                        "{}   multiple installations, choose a folder in Import Games",
                        source.label()
                    );
                    continue;
                }
            }
            p.enabled = true;
        }
        if !p.enabled {
            continue;
        }
        let scan = sources::scan(&p, stop);
        if let Some(error) = scan.error {
            println!("{}   {error}", source.label());
            continue;
        }
        let available = scan.entries.iter().filter(|e| e.available).count();
        println!(
            "{}   {available} available   {} unavailable   {} invalid",
            source.label(),
            scan.entries.len() - available,
            scan.invalid.len()
        );
        scans.push(scan);
    }
    scans
}
