use super::*;
use std::collections::HashSet;

// New folder choices are appended after the current profiles. Reuse a
// matching profile even if disabled, so its overrides and hidden IDs apply.
// Keep established profiles distinct if their paths now resolve to one root.
pub fn resolve_roots(profiles: Vec<Profile>, saved: &[Profile]) -> Vec<Profile> {
    let mut owners = std::collections::HashMap::new();
    let mut result: Vec<Profile> = Vec::new();
    for mut p in profiles {
        if p.enabled && p.root.as_os_str().is_empty() {
            let roots = sources::roots(p.source);
            let mut installed = roots.iter().filter(|path| path.is_dir());
            let first = installed.next();
            if installed.next().is_none() {
                if first.is_none() && !saved.iter().any(|s| s.id == p.id) {
                    p.enabled = false;
                }
                p.root = first.or_else(|| roots.first()).cloned().unwrap_or_default();
            }
        }
        if p.root.as_os_str().is_empty() {
            result.push(p);
            continue;
        }
        let path = p.root.canonicalize().unwrap_or_else(|_| p.root.clone());
        let owner: &mut usize = owners.entry((p.source, path)).or_insert(result.len());
        if *owner != result.len() && !saved.iter().any(|s| s.id == p.id) {
            result[*owner].enabled |= p.enabled;
        } else {
            result.push(p);
        }
    }
    result
}

#[::core::prelude::v1::test]
fn adding_a_disabled_source_by_alias_keeps_its_profile() {
    let dir = tempfile::tempdir().unwrap();
    let alias = dir.path().join("alias");
    std::os::unix::fs::symlink(dir.path(), &alias).unwrap();
    let old = Profile {
        id: uid(),
        source: Source::Steam,
        root: dir.path().into(),
        ..Default::default()
    };
    let new = Profile {
        id: uid(),
        enabled: true,
        root: alias,
        ..old.clone()
    };
    let other = Profile {
        id: uid(),
        source: Source::Heroic,
        ..new.clone()
    };
    let resolved = resolve_roots(
        vec![old.clone(), new.clone(), other.clone()],
        std::slice::from_ref(&old),
    );
    assert_eq!(
        resolved,
        vec![
            Profile {
                enabled: true,
                ..old.clone()
            },
            other
        ]
    );
    let saved = vec![old, new];
    assert_eq!(resolve_roots(saved.clone(), &saved), saved);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditField {
    Title,
    Developer,
    Command,
    Directory,
}
impl EditField {
    pub const ALL: [Self; 4] = [Self::Title, Self::Developer, Self::Command, Self::Directory];

    pub fn input(self) -> usize {
        self as usize + 1
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::Developer => "Developer",
            Self::Command => "Command",
            Self::Directory => "Working directory",
        }
    }

    fn value(self, g: &Game) -> String {
        match self {
            Self::Title => g.title().into(),
            Self::Developer => g.developer().into(),
            Self::Command => command(g.target()),
            Self::Directory => cwd(g.target()),
        }
    }

    fn original(self, data: &Metadata) -> String {
        match self {
            Self::Title => data.title.clone(),
            Self::Developer => data.developer.clone(),
            Self::Command => command(&data.target),
            Self::Directory => cwd(&data.target),
        }
    }
}

#[derive(Default)]
pub struct Editor {
    // An explicit local value stays pinned even if a refresh happens to
    // report the same text. Only the restore action removes that intent.
    pinned: [bool; 4],
    pub temporary: Option<PathBuf>,
    pub reviewed: bool,
    pub game: Option<Game>,
    pub cover: Option<PathBuf>,
    pub loading: bool,
    pub hidden: bool,
    pub gpu: bool,
}
#[derive(Default)]
pub struct Import {
    pub auto_add: bool,
    pub reconnected: Option<String>,
    pub excluded: HashSet<(Id, String)>,
    pub profiles: Vec<Profile>,
    pub scans: Vec<Scan>,
    pub choices: Vec<(Candidate, bool)>,
    pub known: usize,
    pub unavailable: Vec<String>,
    pub loading: bool,
}
impl Import {
    pub fn count(&self) -> usize {
        self.choices.iter().filter(|(_, on)| *on).count()
    }
    pub fn ready(&mut self, scans: Vec<Scan>, snapshot: &Snapshot) {
        let known: HashSet<_> = snapshot
            .games
            .iter()
            .map(|g| (&g.entry.profile, &g.entry.key))
            .collect();
        let hidden: HashSet<_> = snapshot
            .games
            .iter()
            .filter(|g| g.prefs.hidden)
            .map(|g| (&g.entry.profile, &g.entry.key))
            .collect();
        // Earlier builds kept emulator entries under their original GTK IDs.
        // A fresh profile must not silently bypass their review or hidden state.
        let legacy_roms: std::collections::HashMap<_, _> = snapshot
            .games
            .iter()
            .filter(|g| g.source() == Source::Legacy)
            .filter_map(|g| Some((g.entry.key.strip_prefix("retroarch_")?, g)))
            .collect();
        for (c, on) in &self.choices {
            let key = (c.profile.clone(), c.key.clone());
            if *on {
                self.excluded.remove(&key);
            } else {
                self.excluded.insert(key);
            }
        }
        self.choices.clear();
        self.known = 0;
        self.unavailable.clear();
        for scan in scans
            .iter()
            .filter(|s| s.profile.enabled && s.error.is_none())
        {
            let mut found = HashSet::new();
            for entry in &scan.entries {
                found.insert(&entry.key);
                if hidden.contains(&(&entry.profile, &entry.key)) {
                    continue;
                }
                if entry.source == Source::RetroArch
                    && let Some(old) = legacy_roms.get(entry.key.as_str())
                {
                    if !old.prefs.hidden {
                        self.unavailable.push(format!(
                            "{} · Review the existing Legacy entry",
                            old.title()
                        ));
                    }
                    continue;
                }
                if !entry.available {
                    self.unavailable.push(entry.data.title.clone())
                } else if known.contains(&(&entry.profile, &entry.key)) {
                    self.known += 1
                } else {
                    self.choices.push((
                        entry.clone(),
                        !self
                            .excluded
                            .contains(&(entry.profile.clone(), entry.key.clone())),
                    ))
                }
            }
            if scan.invalid.is_empty() {
                for g in &snapshot.games {
                    if g.entry.profile == scan.profile.id
                        && !found.contains(&g.entry.key)
                        && !g.prefs.hidden
                    {
                        self.unavailable.push(g.title().to_owned());
                    }
                }
            }
        }
        self.choices
            .sort_by_cached_key(|(c, _)| c.data.title.to_lowercase());
        self.scans = scans;
        self.loading = false;
    }
}
#[::core::prelude::v1::test]
fn retroarch_preview_respects_entries_from_before_emulator_support() {
    let mut snap = Snapshot::default();
    let mut scan = Scan::default();
    scan.profile.id = "current".into();
    scan.profile.enabled = true;
    scan.profile.source = Source::RetroArch;
    for key in ["hidden", "edited", "new"] {
        if key != "new" {
            let mut game = Game::default();
            game.entry.source = Source::Legacy;
            game.entry.profile = "legacy".into();
            game.entry.key = format!("retroarch_{key}");
            game.entry.data.title = key.to_owned();
            game.prefs.hidden = key == "hidden";
            snap.games.push(game);
        }
        scan.entries.push(Candidate {
            profile: scan.profile.id.clone(),
            key: key.to_owned(),
            source: Source::RetroArch,
            available: true,
            ..Default::default()
        });
    }
    let mut import = Import::default();
    import.ready(vec![scan], &snap);
    assert_eq!(import.choices.len(), 1);
    assert_eq!(import.choices[0].0.key, "new");
    assert_eq!(import.unavailable.len(), 1);
    assert!(import.unavailable[0].starts_with("edited"));
}

pub fn command(target: &Target) -> String {
    match target {
        Target::Steam(n) => format!("steam steam://rungameid/{n}"),
        Target::Heroic { store, id } => format!("heroic://launch/{store}/{id}"),
        Target::Lutris(id) => format!("lutris:rungameid/{id}"),
        Target::Itch(id) => format!("itch.io · {id}"),
        Target::RetroArch { core, rom, flatpak } => {
            let bin = if *flatpak {
                "flatpak run org.libretro.RetroArch"
            } else {
                "retroarch"
            };
            format!(
                "{bin} -L {}",
                shell_words::join([core.to_string_lossy(), rom.to_string_lossy()])
            )
        }
        Target::Desktop(path) => {
            format!("gio launch {}", shell_words::quote(&path.to_string_lossy()))
        }
        Target::Flatpak(id) => format!("flatpak run {id}"),
        Target::Review(s) => s.clone(),
        Target::Unsupported => String::new(),
        Target::Manual { exe, args, .. } => shell_words::join(
            std::iter::once(exe.to_string_lossy().into_owned()).chain(args.iter().cloned()),
        ),
    }
}
pub fn cwd(target: &Target) -> String {
    match target {
        Target::Manual { cwd: Some(p), .. } => p.to_string_lossy().into_owned(),
        _ => String::new(),
    }
}
impl Launcher {
    pub fn discard_cover(&mut self) {
        if let Some(path) = self.editor.temporary.take() {
            let _ = std::fs::remove_file(path);
        }
    }
    pub fn move_game(&mut self, game: &str, rev: u64, to: usize, cx: &mut App) -> Result<()> {
        ensure!(self.view.query.is_empty(), "Clear search before reordering");
        let list = self.playlist().context("Select a playlist")?;
        self.db.reorder(&list.id, rev, game, to)?;
        self.view.selected = Some(game.to_owned());
        self.reload()?;
        self.note(
            format!("Moved to position {} of {}", to + 1, self.ids.len()),
            cx,
        );
        Ok(())
    }
    fn choose(&mut self, kind: Pick, w: &mut Window, cx: &mut Context<Self>) {
        let directories = matches!(
            kind,
            Pick::Cwd | Pick::Root(_) | Pick::AddRoot(_) | Pick::Legacy
        );
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: !directories,
            directories,
            multiple: false,
            prompt: Some(
                if directories {
                    "Choose Folder"
                } else {
                    "Choose File"
                }
                .into(),
            ),
        });
        let seq = self.generation;
        cx.spawn_in(w, async move |this, cx| {
            let paths = picker.await;
            let _ = this.update_in(cx, |app, w, cx| {
                if seq != app.generation {
                    return;
                }
                match paths {
                    Ok(Ok(Some(files))) => {
                        if let Some(path) = files.into_iter().next() {
                            app.picked(kind, path, w, cx)
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => app.error = "File chooser unavailable. Check your desktop portal.".into(),
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub fn picked(&mut self, kind: Pick, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        let text = path.to_string_lossy().into_owned();
        match kind {
            Pick::Cover => {
                self.stop_job();
                self.editor.loading = true;
                let (dir, seq, tx) = (
                    self.paths.data.clone(),
                    self.generation,
                    self.sender.clone(),
                );
                cx.background_spawn(async move {
                    let result = cartridges::artwork::copy_cover(&path, &dir);
                    let _ = tx.send(Message::Cover(seq, result)).await;
                })
                .detach();
            }
            Pick::AddRoot(source) => {
                if let Some(imp) = self.source_draft() {
                    let id = uid();
                    imp.profiles.push(Profile {
                        source,
                        id: id.clone(),
                        enabled: true,
                        root: path,
                        scanned: None,
                    });
                    self.start_scan(Some(id))
                }
            }
            Pick::Root(id) => {
                if let Some(imp) = self.source_draft()
                    && let Some(p) = imp.profiles.iter_mut().find(|p| p.id == id)
                {
                    p.root = path;
                    p.enabled = true;
                    self.start_scan(Some(id));
                }
            }
            Pick::Exe => self.set_text(3, shell_words::quote(&text).into_owned(), cx),
            Pick::Cwd => self.set_text(4, text, cx),
            Pick::Legacy => {
                self.stop_job();
                self.show(Panel::Busy, w, cx);
                let (cancel, seq, tx) = (self.cancel.clone(), self.generation, self.sender.clone());
                let db = self.paths.data.join("library.sqlite3");
                cx.background_spawn(async move {
                    let result = Library::open(&db)
                        .and_then(|db| migration::preview_for_library(&path, &db, &cancel));
                    let _ = tx.send(Message::Preview(seq, result)).await;
                })
                .detach()
            }
        }
    }
    pub fn editor_for(&mut self, id: Id, w: &mut Window, cx: &mut App) {
        let game = self.snap.game(&id).cloned();
        if game.is_some() {
            self.edit_form(game, w, cx)
        }
    }
    fn edit_form(&mut self, game: Option<Game>, w: &mut Window, cx: &mut App) {
        let prefs = game.as_ref().map(|g| g.prefs.clone()).unwrap_or_default();
        self.editor = Editor {
            pinned: [
                prefs.title.is_some(),
                prefs.developer.is_some(),
                matches!(prefs.target, Some(Target::Review(_) | Target::Unsupported)),
                false,
            ],
            game,
            cover: prefs.cover,
            hidden: prefs.hidden,
            gpu: prefs.gpu,
            ..Default::default()
        };
        self.show(Panel::Editor, w, cx);
        for field in EditField::ALL {
            let value = self.editor.game.as_ref().map(|g| field.value(g));
            self.set_text(field.input(), value.unwrap_or_default(), cx);
        }
        self.input_focus(1, w, cx);
    }
    /// Reconcile only untouched inputs. Never replace a local edit or move
    /// the caret in an unchanged field when another source is scanned.
    pub fn refresh_editor(&mut self, cx: &mut App) {
        if !matches!(self.panel, Panel::Editor) {
            return;
        }
        let Some(old) = &self.editor.game else {
            return;
        };
        let Some(latest) = self.snap.game(&old.id) else {
            return;
        };
        if old == latest {
            return;
        }
        for field in EditField::ALL {
            let prior = field.original(&old.entry.data);
            let next = field.original(&latest.entry.data);
            if prior == next || self.editor.pinned[field as usize] {
                continue;
            }
            if self.text(field.input(), cx) == prior {
                self.set_text(field.input(), next, cx);
            } else {
                self.editor.pinned[field as usize] = true;
            }
        }
        self.editor.game = Some(latest.clone());
    }
    pub fn restore_value(&self, field: EditField, cx: &App) -> Option<String> {
        let g = self.editor.game.as_ref()?;
        // A legacy command awaiting review must never become trusted via reset.
        if field == EditField::Command
            && matches!(g.entry.data.target, Target::Review(_) | Target::Unsupported)
        {
            return None;
        }
        let original = field.original(&g.entry.data);
        (self.editor.pinned[field as usize] || self.text(field.input(), cx) != original)
            .then_some(original)
    }
    pub fn command_needs_review(&self, cx: &App) -> bool {
        self.editor.game.as_ref().is_some_and(|g| {
            let base = &g.entry.data.target;
            matches!(g.target(), Target::Review(_) | Target::Unsupported)
                && (matches!(base, Target::Review(_) | Target::Unsupported)
                    || self.editor.pinned[EditField::Command as usize]
                    || self.text(3, cx) != command(base)
                    || self.text(4, cx) != cwd(base))
        })
    }
    fn save_game(&mut self, w: &mut Window, cx: &mut App) -> Result<()> {
        self.refresh_editor(cx);
        let title = self.text(1, cx).trim().to_string();
        let developer = self.text(2, cx).trim().to_string();
        let cmd = self.text(3, cx);
        let directory = self.text(4, cx);
        ensure!(!title.is_empty(), "Enter a game title");
        ensure!(!self.editor.loading, "Wait for the cover to finish loading");
        let original = self.editor.game.as_ref().map(|g| &g.entry.data);
        let locked = self.command_needs_review(cx) && !self.editor.reviewed;
        let target = if locked {
            let game = self.editor.game.as_ref().unwrap();
            ensure!(
                cmd == command(game.target()) && directory == cwd(game.target()),
                "Review the command and confirm it before saving"
            );
            game.target().clone()
        } else if let Some(data) = original
            && cmd == command(&data.target)
            && !matches!(data.target, Target::Review(_) | Target::Unsupported)
            && (!matches!(data.target, Target::Manual { .. }) || directory == cwd(&data.target))
        {
            ensure!(
                directory == cwd(&data.target),
                "Use the default working directory for a source command"
            );
            data.target.clone()
        } else {
            let mut parts = launch::parse_args(&cmd)?.into_iter();
            let exe = parts.next().context("Choose an executable")?.into();
            Target::Manual {
                exe,
                args: parts.collect(),
                cwd: (!directory.is_empty()).then(|| directory.into()),
            }
        };
        if !locked {
            launch::validate(&target)?;
        }
        let mut prefs = Prefs {
            hidden: self.editor.hidden,
            gpu: self.editor.gpu && matches!(target, Target::Manual { .. }),
            cover: self.editor.cover.clone(),
            ..Default::default()
        };
        if let Some(g) = &self.editor.game {
            let data = &g.entry.data;
            prefs.favorite = g.prefs.favorite;
            prefs.title = (data.title != title || self.editor.pinned[EditField::Title as usize])
                .then_some(title);
            prefs.developer = (data.developer != developer
                || self.editor.pinned[EditField::Developer as usize])
                .then_some(developer);
            prefs.target = if locked {
                g.prefs.target.clone()
            } else {
                (data.target != target).then_some(target)
            };
            self.db.edit(&g.id, prefs)?;
        } else {
            let hidden = prefs.hidden;
            let id = self.db.add(
                Metadata {
                    title,
                    developer,
                    target,
                    ..Default::default()
                },
                prefs,
            )?;
            self.view.scope = if hidden { Scope::Hidden } else { Scope::All };
            self.view.selected = Some(id);
            self.view.query.clear();
            self.set_text(0, String::new(), cx);
        }
        self.editor.temporary = None;
        self.leave_scan(w);
        self.reload()
    }
    fn save_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let name = self.text(5, cx);
        match &self.panel {
            Panel::Editor => return self.save_game(w, cx),
            Panel::ManageSources => return self.save_sources(w, cx),
            Panel::Picker(None) => {
                let id = self.db.create_playlist(&name, &self.checked)?;
                self.view.scope = Scope::Playlist(id);
                self.view.query.clear();
                self.set_text(0, String::new(), cx);
            }
            Panel::Picker(Some(p)) => {
                let mut games = p
                    .games
                    .iter()
                    .filter(|id| {
                        self.checked.contains(id)
                            || self.snap.game(id).is_some_and(|g| g.prefs.hidden)
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                games.extend(
                    self.checked
                        .iter()
                        .filter(|id| !p.games.contains(id))
                        .cloned(),
                );
                self.db.set_playlist(&p.id, p.revision, &p.name, &games)?;
            }
            Panel::Rename(p) => self.db.set_playlist(&p.id, p.revision, &name, &p.games)?,
            Panel::Memberships(game) => self.db.set_memberships(game, &self.checked)?,
            _ => return Ok(()),
        }
        self.close(w);
        self.reload()
    }
    pub fn workflow(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        match cmd {
            Cmd::Add | Cmd::Edit => {
                let game = if matches!(cmd, Cmd::Edit) {
                    self.selected().cloned()
                } else {
                    None
                };
                self.edit_form(game, w, cx);
            }
            Cmd::Review => self.editor.reviewed = !self.editor.reviewed,
            Cmd::Pick(p) => self.choose(p, w, cx),
            Cmd::ToggleHidden => self.editor.hidden = !self.editor.hidden,
            Cmd::ResetField(field) => {
                if let Some(value) = self.restore_value(field, cx) {
                    self.editor.pinned[field as usize] = false;
                    self.set_text(field.input(), value, cx);
                    self.input_focus(field.input(), w, cx);
                }
            }
            Cmd::ResetCover => {
                self.stop_job();
                self.editor.loading = false;
                self.discard_cover();
                self.editor.cover = None
            }
            Cmd::Gpu => self.editor.gpu = !self.editor.gpu,
            Cmd::Save => self.save_dialog(w, cx)?,
            Cmd::New(_) | Cmd::EditGames => {
                let p = if matches!(cmd, Cmd::EditGames) {
                    self.playlist().cloned()
                } else {
                    None
                };
                self.choices = self.snap.visible(&View::default());
                self.checked = p
                    .as_ref()
                    .map(|p| {
                        p.games
                            .iter()
                            .filter(|id| self.snap.game(id).is_some_and(|g| !g.prefs.hidden))
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                if matches!(cmd, Cmd::New(true))
                    && let Some(g) = self.selected()
                    && !g.prefs.hidden
                {
                    self.checked.push(g.id.clone())
                }
                self.set_text(5, String::new(), cx);
                self.show(Panel::Picker(p), w, cx);
                if matches!(cmd, Cmd::New(_)) {
                    self.input_focus(5, w, cx)
                }
            }
            Cmd::Memberships => {
                if let Some(id) = self.view.selected.clone()
                    && self.selected().is_some_and(|g| !g.prefs.hidden)
                {
                    self.checked = self
                        .snap
                        .playlists
                        .iter()
                        .filter(|p| p.games.contains(&id))
                        .map(|p| p.id.clone())
                        .collect();
                    self.choices = self.snap.playlists.iter().map(|p| p.id.clone()).collect();
                    self.show(Panel::Memberships(id), w, cx)
                }
            }
            Cmd::Toggle(id) => {
                if self.checked.contains(&id) {
                    self.checked.retain(|i| i != &id)
                } else {
                    self.checked.push(id)
                }
            }
            Cmd::Rename | Cmd::Delete => {
                if let Some(p) = self.playlist().cloned() {
                    if matches!(cmd, Cmd::Rename) {
                        self.set_text(5, p.name.clone(), cx);
                        self.show(Panel::Rename(p), w, cx);
                        self.input_focus(5, w, cx)
                    } else {
                        self.show(Panel::Delete(p), w, cx)
                    }
                }
            }
            Cmd::ConfirmDelete => {
                if let Panel::Delete(p) = &self.panel {
                    self.db.delete_playlist(&p.id)?;
                    self.close(w);
                    self.reload()?;
                }
            }
            Cmd::Remove(game) => {
                if let Some(p) = self.playlist().cloned() {
                    let mut games = p.games.clone();
                    games.retain(|id| id != &game);
                    self.db.set_playlist(&p.id, p.revision, &p.name, &games)?;
                    let title = self.snap.game(&game).map_or("Game", Game::title);
                    self.note(format!("Removed {title} from {}", p.name), cx);
                    self.removed = Some((p.clone(), p.revision + 1));
                    self.reload()?;
                    w.focus(&self.focus);
                }
            }
            Cmd::UndoRemove => {
                if let Some((p, rev)) = self.removed.take() {
                    self.status.clear();
                    self.db.set_playlist(&p.id, rev, &p.name, &p.games)?;
                    self.reload()?
                }
            }
            Cmd::ManageSources => self.open_sources(true, w, cx)?,
            Cmd::Import => self.open_sources(false, w, cx)?,
            Cmd::AutoAdd => {
                if let Some(draft) = self.manage.as_mut() {
                    draft.auto_add = !draft.auto_add;
                }
            }
            Cmd::Scan => self.start_scan(None),
            Cmd::Retry(id) => {
                // On success the Retry button disappears. Keep keyboard and
                // controller focus inside the surface that initiated the read.
                w.focus(if self.manage.is_some() {
                    &self.panel_focus
                } else {
                    &self.focus
                });
                self.start_scan(Some(id));
            }
            Cmd::Enable(id) => {
                if let Some(imp) = self.source_draft()
                    && let Some(profile) = imp.profiles.iter_mut().find(|p| p.id == id)
                {
                    profile.enabled = !profile.enabled;
                    self.start_scan(Some(id))
                }
            }
            Cmd::Sources => self.show(Panel::Sources, w, cx),
            Cmd::AddProfile(source) => {
                if self.manage.is_some() {
                    self.show(Panel::ManageSources, w, cx);
                } else {
                    self.close(w);
                }
                self.choose(Pick::AddRoot(source), w, cx)
            }
            Cmd::Mark(i) => {
                if let Some(imp) = self.import.as_mut()
                    && let Some((_, on)) = imp.choices.get_mut(i)
                {
                    *on = !*on
                }
            }
            Cmd::MarkAll => {
                if let Some(imp) = self.import.as_mut() {
                    let new = imp.count() != imp.choices.len();
                    for (_, on) in &mut imp.choices {
                        *on = new
                    }
                }
            }
            Cmd::Commit => {
                if let Some(import) = &self.import {
                    ensure!(!import.loading, "Wait for the scan to finish");
                    let selected = import
                        .choices
                        .iter()
                        .filter(|(_, on)| *on)
                        .map(|(c, _)| (c.profile.clone(), c.key.clone()))
                        .collect::<Vec<_>>();
                    let result = self.db.commit_review(
                        &import.scans,
                        &selected,
                        &self.view,
                        import.auto_add,
                    )?;
                    self.discovery.observe(&self.snap, &import.scans);
                    self.gallery.reset(w, cx);
                    if !result.added.is_empty() {
                        self.view.scope = Scope::All;
                        self.view.sort = Sort::Added;
                        self.view.query.clear();
                        self.set_text(0, String::new(), cx);
                        let mut message = match result.added.len() {
                            1 => "1 game imported".to_owned(),
                            count => format!("{count} games imported"),
                        };
                        if result.skipped > 0 {
                            message.push_str(&format!(" · {} skipped", result.skipped));
                        }
                        self.note(message, cx);
                    } else if result.skipped > 0 {
                        self.note(format!("{} skipped", result.skipped), cx)
                    }
                    self.leave_scan(w);
                    self.reload()?;
                    if !result.added.is_empty() {
                        // Scan order is independent of visible sort order.
                        let added: HashSet<_> = result.added.into_iter().collect();
                        if let Some(first) = self.ids.iter().find(|id| added.contains(*id)) {
                            self.view.selected = Some(first.clone());
                        }
                    }
                }
            }
            Cmd::Undo => {
                let changed = self.db.undo_impact()?;
                if changed.is_empty() {
                    self.workflow(Cmd::UndoConfirm(false), w, cx)?
                } else {
                    self.show(Panel::Undo(changed), w, cx)
                }
            }
            Cmd::UndoConfirm(keep) => {
                let keep = match &self.panel {
                    Panel::Undo(games) if keep => games.as_slice(),
                    _ => &[],
                };
                self.view = self.db.undo(keep)?;
                self.set_text(0, self.view.query.clone(), cx);
                self.paths.save(&self.view)?;
                self.status.clear();
                self.removed = None;
                self.close(w);
                self.reload()?;
            }
            Cmd::Migrate => self.choose(Pick::Legacy, w, cx),
            Cmd::CopyDetected => {
                let root = self
                    .gtk
                    .clone()
                    .context("Choose a legacy folder in Settings")?;
                self.picked(Pick::Legacy, root, w, cx);
            }
            Cmd::ConfirmMigration => {
                if let Panel::Legacy(preview) = &self.panel {
                    let (preview, dir, seq, cancel, tx) = (
                        preview.clone(),
                        self.paths.data.clone(),
                        self.generation,
                        self.cancel.clone(),
                        self.sender.clone(),
                    );
                    self.show(Panel::Busy, w, cx);
                    cx.background_spawn(async move {
                        let result =
                            Library::open(&dir.join("library.sqlite3")).and_then(|mut db| {
                                migration::activate_into(&preview, &mut db, &dir, &cancel)
                            });
                        let _ = tx.send(Message::Migrated(seq, result)).await;
                    })
                    .detach()
                }
            }
            _ => unreachable!("command handled by window"),
        }
        Ok(())
    }
}
