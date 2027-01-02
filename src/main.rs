use cartridges::model::Scope;
mod accessibility;
mod controller;
mod dialogs;
mod discovery;
mod fixture;
mod friends;
mod gallery;
mod gamepad;
mod icons;
mod input;
mod local;
mod paths;
mod search_pad;
mod settings;
mod sidebar;
mod sort_menu;
mod ui;
mod workflow;

use anyhow::{Context as _, Result, ensure};
use cartridges::{
    geometry::{Grid, reconcile},
    launch,
    library::{Library, Snapshot},
    migration,
    model::*,
    sources,
};
use gpui::{Context, prelude::*, *};
use input::TextInput;
use paths::Paths;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use workflow::{EditField, Editor, Import};

#[derive(rust_embed::RustEmbed)]
#[folder = "assets"]
#[exclude = "**/*.zip"]
struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<std::borrow::Cow<'static, [u8]>>> {
        Ok(Self::get(path).map(|asset| asset.data))
    }
    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(Self::iter()
            .filter(|s| s.starts_with(path))
            .map(|s| s.to_string().into())
            .collect())
    }
}

#[derive(Clone, Debug)]
enum Cmd {
    Friends,
    Scope(Scope),
    Sidebar,
    FocusSidebar,
    DefaultList(bool),
    DefaultRail(bool),
    List(bool),
    Sort(Sort),
    SortMenu,
    Select(Id),
    Play(Id),
    Favorite,
    Hidden,
    More,
    Details,
    Help,
    Settings,
    Search,
    SearchKey(search_pad::Key),
    Clear,
    Dismiss,
    Save,
    Edit,
    Add,
    Pick(Pick),
    Gpu,
    ToggleHidden,
    ResetField(EditField),
    ResetCover,
    Playlists,
    New(bool),
    Memberships,
    EditGames,
    Rename,
    Delete,
    ConfirmDelete,
    Toggle(Id),
    Remove(Id),
    UndoRemove,
    ManageSources,
    AutoAdd,
    Retry(Id),
    Import,
    Scan,
    Enable(Id),
    Mark(usize),
    MarkAll,
    Commit,
    Undo,
    UndoConfirm(bool),
    Review,
    Migrate,
    CopyDetected,
    Systems,
    ConfirmMigration,
    AddProfile(Source),
    Sources,
}
#[derive(Clone, Debug)]
enum Pick {
    Cover,
    Exe,
    Cwd,
    Root(Id),
    AddRoot(Source),
    Legacy,
}
#[derive(Clone)]
enum Panel {
    None,
    Sort,
    More,
    // Controller focus in the existing Gallery bar. Details is the
    // reading view used by Ctrl+D and by playlists without a handle.
    GalleryDetails,
    Details,
    Help,
    Settings,
    ControllerSearch {
        original: String,
        selected: Option<Id>,
    },
    Memberships(Id),
    Editor,
    Picker(Option<Playlist>),
    Rename(Playlist),
    Delete(Playlist),
    Undo(Vec<Id>),
    Legacy(migration::Preview),
    Busy,
    ManageSources,
    Sources,
    Systems,
}
impl Panel {
    fn visible(&self) -> bool {
        !matches!(self, Self::None)
    }
    fn is_details(&self) -> bool {
        matches!(self, Self::GalleryDetails | Self::Details)
    }
}
enum Message {
    Gamepad(gamepad::Button),
    Connection(gamepad::Status),
    Photo(gallery::Key, Option<Arc<RenderImage>>),
    Scan(u64, Vec<Profile>, Vec<Scan>),
    Discovered(u64, Vec<Scan>),
    Results(u64, Vec<Id>),
    Launch(Event),
    Clear(u64),
    Preview(u64, Result<migration::Preview>),
    Cover(u64, Result<PathBuf>),
    Migrated(u64, Result<migration::Report>),
    Simulated(Id),
}
type Tx = async_channel::Sender<Message>;
struct Launcher {
    gtk: Option<PathBuf>,
    friends: cartridges::presence::Presence,
    friends_open: Option<Id>,
    access: accessibility::Accessibility,
    paths: Paths,
    db: Library,
    snap: Arc<Snapshot>,
    view: View,
    ids: Vec<Id>,
    grid: Grid,
    selection_ring: ui::SelectionRing,
    width: f32,
    height: f32,
    gallery_height: f32,
    rail: bool,
    sidebar_layout: sidebar::Layout,
    drawer: bool,
    drawer_focus: FocusHandle,
    scroll: UniformListScrollHandle,
    anchor: bool,
    focus: FocusHandle,
    invoker: Option<FocusHandle>,
    panel_focus: FocusHandle,
    detail_content_focus: FocusHandle,
    inputs: Vec<Entity<TextInput>>,
    sender: Tx,
    gallery: gallery::Gallery,
    coordinator: launch::Coordinator,
    fixture: Option<PathBuf>,
    simulated: Vec<Id>,
    panel: Panel,
    editor: Editor,
    checked: Vec<Id>,
    choices: Vec<Id>,
    picker_scroll: UniformListScrollHandle,
    import: Option<Import>,
    manage: Option<Import>,
    discovery: discovery::Discovery,
    removed: Option<(Playlist, u64)>,
    scan_seq: u64,
    scan_guard: Arc<AtomicBool>,
    generation: u64,
    cancel: Arc<AtomicBool>,
    search: u64,
    notice: u64,
    status: String,
    error: String,
    failure: Option<Id>,
    cursor: usize,
    input_mode: controller::InputMode,
    controller: gamepad::Status,
}
impl Launcher {
    fn open(
        db: Library,
        paths: Paths,
        fixture: Option<PathBuf>,
        mut snap: Snapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.set_global(ui::Controls::default());
        cx.text_system()
            .add_fonts(
                ["fonts/NotoSans-Regular.ttf", "fonts/NotoSans-Medium.ttf"]
                    .into_iter()
                    .filter_map(|name| Assets::get(name).map(|f| f.data))
                    .collect(),
            )
            .expect("embedded Noto Sans");
        let (sender, receiver) = async_channel::unbounded();
        let active = Arc::new(AtomicBool::new(window.is_window_active()));
        if !cfg!(test) {
            gamepad::start(active.clone(), sender.clone());
        }
        cx.observe_window_activation(window, move |app, w, _| {
            if w.is_window_active() {
                app.discovery.request();
            }
            active.store(w.is_window_active(), Ordering::Release);
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(msg) = receiver.recv().await {
                if this
                    .update_in(cx, |app, w, cx| {
                        if let Err(e) = app.message(msg, w, cx) {
                            app.error = e.to_string()
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let inputs: Vec<_> = [
            "Search games",
            "Game title",
            "Optional",
            "Executable and arguments",
            "Default",
            "Playlist name",
        ]
        .into_iter()
        .map(|p| cx.new(|cx| TextInput::new(p, cx)))
        .collect();
        cx.observe(&inputs[0], |app, t, cx| {
            app.friends_open = None;
            let query = t.read(cx).content.to_string();
            if query == app.view.query {
                return;
            }
            app.view.query = query;
            app.search += 1;
            let (seq, snap, view, tx) = (
                app.search,
                app.snap.clone(),
                app.view.clone(),
                app.sender.clone(),
            );
            cx.background_spawn(async move {
                let ids = snap.visible(&view);
                let _ = tx.send(Message::Results(seq, ids)).await;
            })
            .detach();
            cx.notify();
        })
        .detach();
        for input in &inputs[1..] {
            cx.observe(input, |_, _, cx| cx.notify()).detach();
        }
        cx.observe(&inputs[3], |app, _, _| app.editor.reviewed = false)
            .detach();
        let mut view = paths.view();
        let gtk = if fixture.is_none() && snap.games.is_empty() {
            let mut locations = migration::locations();
            (locations.len() == 1).then(|| locations.remove(0))
        } else {
            None
        };
        if fixture.is_some() {
            fixture::dates(&mut snap);
        }
        let ids = snap.visible(&view);
        view.selected = ids.first().cloned();
        let focus = cx.focus_handle().tab_stop(true);
        window.focus(&focus);
        let gallery = gallery::Gallery::new(paths.cache.clone(), sender.clone());
        let friends = fixture
            .as_deref()
            .filter(|_| std::env::var("CARTRIDGES_DEMO_FRIENDS").as_deref() == Ok("1"))
            .map(|root| fixture::friends(root, cx))
            .unwrap_or_default();
        let mut app = Self {
            gtk,
            friends,
            friends_open: None,
            access: accessibility::Accessibility::new(),
            sidebar_layout: sidebar::Layout::new(&paths, window, cx),
            paths,
            db,
            snap: Arc::new(snap),
            view,
            ids,
            grid: Grid::fit(1024.),
            selection_ring: ui::SelectionRing::default(),
            width: 1280.,
            height: 760.,
            gallery_height: 0.,
            rail: false,
            drawer: false,
            drawer_focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            anchor: true,
            focus,
            panel_focus: cx.focus_handle(),
            detail_content_focus: cx.focus_handle(),
            invoker: None,
            inputs,
            sender,
            gallery,
            coordinator: Default::default(),
            fixture,
            simulated: Vec::new(),
            panel: Panel::None,
            editor: Default::default(),
            checked: Vec::new(),
            choices: Vec::new(),
            picker_scroll: UniformListScrollHandle::new(),
            import: None,
            manage: None,
            discovery: Default::default(),
            removed: None,
            scan_seq: 0,
            scan_guard: Default::default(),
            generation: 0,
            cancel: Default::default(),
            search: 0,
            notice: 0,
            status: String::new(),
            error: String::new(),
            failure: None,
            cursor: 0,
            input_mode: controller::InputMode::Pointer,
            controller: gamepad::Status {
                connection: gamepad::Connection::Unavailable,
                touchpads: false,
                faces: gamepad::ABXY,
            },
        };
        app.watch_sources(true);
        app
    }
    fn navigation(&self) -> fluid_ui::Sidebar {
        fluid_ui::Sidebar::for_window(self.width < 1080., self.drawer, self.view.collapsed)
    }
    fn mobile(&self) -> bool {
        self.width < 600.
    }
    fn content_width(&self) -> f32 {
        self.width - self.sidebar_space()
    }
    fn selected(&self) -> Option<&Game> {
        self.snap.game(self.view.selected.as_ref()?)
    }
    fn playlist(&self) -> Option<&Playlist> {
        if let Scope::Playlist(id) = &self.view.scope {
            self.snap.playlist(id)
        } else {
            None
        }
    }
    fn position(&self) -> usize {
        self.ids
            .iter()
            .position(|id| Some(id) == self.view.selected.as_ref())
            .unwrap_or(0)
    }
    fn set_ids(&mut self, ids: Vec<Id>) {
        self.view.selected = reconcile(&ids, self.view.selected.as_ref(), self.position());
        self.ids = ids;
        self.anchor = true;
    }
    fn refresh(&mut self) {
        self.search += 1;
        if matches!(self.view.scope, Scope::Playlist(_)) && self.playlist().is_none() {
            self.view.scope = Scope::All
        }
        self.set_ids(self.snap.visible(&self.view));
    }
    fn reload(&mut self) -> Result<()> {
        let mut snap = self.db.snapshot()?;
        if self.fixture.is_some() {
            fixture::dates(&mut snap);
        }
        self.snap = Arc::new(snap);
        if let Some((old, rev)) = &self.removed
            && self.snap.playlist(&old.id).map(|p| p.revision) != Some(*rev)
        {
            self.removed = None
        }
        self.refresh();
        Ok(())
    }
    fn set_text(&self, index: usize, text: String, cx: &mut App) {
        self.inputs[index].update(cx, |input, cx| input.set(text, cx));
    }
    fn text(&self, index: usize, cx: &App) -> String {
        self.inputs[index].read(cx).content.to_string()
    }
    fn input_focus(&self, index: usize, w: &mut Window, cx: &App) {
        w.focus(&self.inputs[index].focus_handle(cx))
    }
    fn show(&mut self, panel: Panel, w: &mut Window, cx: &mut App) {
        if !self.panel.visible() {
            self.invoker = w.focused(cx)
        }
        let controls = cx.global::<ui::Controls>();
        controls.dialog_scroll.set_offset(Default::default());
        controls.editor_scroll.set_offset(Default::default());
        controls.pending.borrow_mut().take();
        self.panel = panel;
        self.cursor = 0;
        self.error.clear();
        self.picker_scroll = UniformListScrollHandle::new();
        w.focus(&self.panel_focus);
    }
    fn stop_job(&mut self) {
        self.cancel.store(true, Ordering::Release);
        self.cancel = Default::default();
        self.generation += 1;
    }
    fn close(&mut self, w: &mut Window) {
        self.stop_job();
        if matches!(self.panel, Panel::Editor) {
            self.discard_cover()
        }
        if self.manage.take().is_some() {
            self.stop_scan();
        }
        self.panel = Panel::None;
        self.error.clear();
        self.failure = None;
        w.focus(self.invoker.take().as_ref().unwrap_or(&self.focus));
    }
    fn stop_scan(&mut self) {
        self.scan_guard.store(true, Ordering::Release);
        self.scan_guard = Default::default();
        self.scan_seq += 1;
    }
    fn leave_scan(&mut self, w: &mut Window) {
        self.stop_scan();
        self.import = None;
        self.close(w);
        w.focus(&self.focus);
        self.anchor = true;
    }
    fn note(&mut self, text: String, cx: &mut App) {
        self.status = text;
        self.removed = None;
        self.notice += 1;
        let (seq, tx) = (self.notice, self.sender.clone());
        let timer = cx.background_executor().timer(Duration::from_secs(4));
        cx.background_spawn(async move {
            timer.await;
            let _ = tx.send(Message::Clear(seq)).await;
        })
        .detach();
    }
    fn busy(&self, id: &str) -> bool {
        self.coordinator.pending(id) || self.simulated.iter().any(|s| s == id)
    }
    fn play(&mut self, id: &str, w: &mut Window, cx: &mut App) -> Result<()> {
        if self.busy(id) || self.coordinator.running(id) {
            w.focus(&self.focus);
            return Ok(());
        }
        if self.snap.game(id).is_some_and(|g| self.needs_reconnect(g)) {
            return self.open_sources(true, w, cx);
        }
        self.close(w);
        self.removed = None;
        if let Some(g) = self.snap.game(id) {
            self.speak(
                format!("Play {}, {}. Starting.", g.title(), g.source().label()),
                w,
            )
        }
        let tx = self.sender.clone();
        if self.fixture.is_some() {
            self.simulated.push(id.to_owned());
            let id = id.to_owned();
            let timer = cx.background_executor().timer(Duration::from_millis(850));
            cx.background_spawn(async move {
                timer.await;
                let _ = tx.send(Message::Simulated(id)).await;
            })
            .detach();
            return Ok(());
        }
        let (game, profile) = self.db.launch_info(id)?;
        self.coordinator.start_recorded(
            &game,
            Some(&profile),
            |evt| self.db.event(evt),
            move |event| {
                let _ = tx.send_blocking(Message::Launch(event));
            },
        )?;
        Ok(())
    }
    fn message(&mut self, msg: Message, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        match msg {
            Message::Gamepad(button) => self.controller_input(button, w, cx),
            Message::Connection(connection) => self.controller = connection,
            Message::Photo(path, data) => self.gallery.receive(path, data, w, cx),
            Message::Results(seq, ids) if seq == self.search => {
                self.set_ids(ids);
                self.announce_selection(w)
            }
            Message::Clear(seq) if seq == self.notice => {
                self.status.clear();
                self.removed = None
            }
            Message::Simulated(id) => {
                self.simulated.retain(|s| s != &id);
                if let Some(g) = self.snap.game(&id) {
                    self.note(format!("Simulated launch · {}", g.title()), cx)
                }
            }
            Message::Launch(evt) if self.coordinator.accept(&evt) => {
                if !self.db.event(&evt)? {
                    return Ok(());
                }
                let game = self.snap.game(&evt.game).context("Game removed")?;
                match evt.outcome {
                    Outcome::Opened => self.note(
                        format!("{} opened in {}", game.title(), game.source().label()),
                        cx,
                    ),
                    Outcome::Failed(reason) => {
                        self.failure = Some(evt.game);
                        self.error = format!("{} · {reason}", game.title())
                    }
                    Outcome::Timeout => {
                        self.failure = Some(evt.game);
                        self.error = format!("{} timed out. Status unknown.", game.title())
                    }
                    _ => self.reload()?,
                }
            }
            Message::Scan(g, profiles, scans) if g == self.scan_seq => {
                self.finish_scan(profiles, scans, w);
            }
            Message::Discovered(g, scans) if self.discovery.current(g) => {
                let auto = self.db.auto_add()?;
                self.apply_discovery(&scans, auto, cx)?;
            }
            Message::Preview(g, result) if g == self.generation => {
                self.show(Panel::Settings, w, cx);
                self.show(Panel::Legacy(result?), w, cx);
            }
            Message::Migrated(g, result) => {
                let active = g == self.generation;
                if g == self.generation {
                    self.close(w)
                } else if result.is_err() {
                    return Ok(());
                }
                let report = result?;
                self.reload()?;
                if active
                    && report.imported > 0
                    && self.snap.profiles.iter().any(|p| {
                        p.root.as_os_str().is_empty()
                            && matches!(p.source, Source::RetroArch | Source::Itch)
                    })
                {
                    self.workflow(Cmd::Import, w, cx)?;
                }
                self.note(
                    format!(
                        "{} copied · {} skipped · {} conflicts",
                        report.imported, report.skipped, report.conflicts
                    ),
                    cx,
                );
            }
            Message::Cover(g, result) if g == self.generation => {
                self.editor.loading = false;
                let path = result?;
                self.discard_cover();
                self.editor.temporary = Some(path.clone());
                self.editor.cover = Some(path);
            }
            Message::Cover(_, Ok(path)) => {
                let _ = std::fs::remove_file(path);
            }
            _ => {}
        }
        Ok(())
    }
    fn dispatch(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        if !self.error.is_empty() && !self.panel.visible() && matches!(cmd, Cmd::Dismiss) {
            self.error.clear();
            self.failure = None;
            cx.notify();
            return;
        }
        if matches!(cmd, Cmd::Edit)
            && !self.error.is_empty()
            && let Some(id) = self.failure.take()
        {
            self.editor_for(id, w, cx);
            cx.notify();
            return;
        }
        self.error.clear();
        self.failure = None;
        let was_selected = self.view.selected.clone();
        let was_focused = matches!(self.panel, Panel::GalleryDetails);
        let option = matches!(cmd, Cmd::Toggle(_) | Cmd::Mark(_));
        let shortcut = matches!(
            cmd,
            Cmd::Play(_)
                | Cmd::Select(_)
                | Cmd::Commit
                | Cmd::Save
                | Cmd::Undo
                | Cmd::UndoConfirm(_)
                | Cmd::Remove(_)
                | Cmd::UndoRemove
                | Cmd::Hidden
                | Cmd::Favorite
        );
        if let Err(err) = self.action(cmd, w, cx) {
            self.error = err.to_string();
            if self.db.revision().ok() != Some(self.snap.revision) {
                let _ = self.reload();
            }
            self.speak(self.error.clone(), w);
        } else if option {
            self.announce_option(w)
        } else if !self.panel.visible() && self.import.is_none() {
            if shortcut {
                w.focus(&self.focus)
            }
            if was_selected != self.view.selected {
                self.announce_selection(w)
            }
        }
        // Controller focus temporarily reveals a collapsed bar. If the
        // handle already opened it, entering or leaving focus changes only
        // the bindings, without resizing or updating the saved preference.
        let focused = matches!(self.panel, Panel::GalleryDetails);
        if was_focused != focused && self.sidebar_layout.sizes.details_collapsed {
            self.sidebar_layout.animate_details(focused, cx);
        }
        self.watch_sources(false);
        cx.notify()
    }
    fn save_layout(&mut self, list: bool, collapsed: bool) -> Result<()> {
        let next = View {
            list,
            collapsed,
            ..self.view.clone()
        };
        self.paths
            .save_with_sizes(&next, self.sidebar_layout.sizes)?;
        self.view = next;
        self.anchor = true;
        Ok(())
    }
    fn action(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        if self.drawer && !matches!(cmd, Cmd::Sidebar) {
            self.drawer = false;
            w.focus(&self.focus);
            if matches!(cmd, Cmd::Dismiss) {
                return Ok(());
            }
        }
        if self.friends_open.take().is_some() && matches!(cmd, Cmd::Friends | Cmd::Dismiss) {
            w.focus(&self.focus);
            return Ok(());
        }
        match cmd {
            Cmd::Friends => {
                if self.activity().is_some() {
                    self.friends_open = self.view.selected.clone();
                }
            }
            Cmd::Dismiss => {
                if matches!(self.panel, Panel::ControllerSearch { .. }) {
                    self.finish_search(false, w, cx);
                } else if matches!(self.panel, Panel::Sources) && self.manage.is_some() {
                    self.show(Panel::ManageSources, w, cx)
                } else if self.panel.visible() {
                    self.close(w)
                } else if self.import.is_some() {
                    self.leave_scan(w)
                } else {
                    self.action(Cmd::Clear, w, cx)?
                }
            }
            Cmd::Clear => {
                self.set_text(0, String::new(), cx);
                w.focus(&self.focus)
            }
            Cmd::Search => {
                if self.using_pad() {
                    self.open_search_pad(w, cx);
                } else {
                    self.close(w);
                    self.input_focus(0, w, cx)
                }
            }
            Cmd::SearchKey(key) => self.search_key(key, w, cx),
            Cmd::Scope(scope) => {
                self.leave_scan(w);
                self.status.clear();
                if self.view.scope != scope {
                    self.view.selected = None;
                    self.ids.clear()
                }
                self.view.scope = scope;
                self.refresh();
            }
            Cmd::Systems => self.show(Panel::Systems, w, cx),
            Cmd::Playlists => {
                use controller::SidebarItem;
                if !self.navigation().expanded() {
                    self.action(Cmd::Sidebar, w, cx)?;
                }
                // Resolve the target against the expanded sidebar before the next render.
                self.rail = false;
                let item = self
                    .playlist()
                    .or_else(|| self.snap.playlists.first())
                    .map_or(SidebarItem::NewPlaylist, |p| {
                        SidebarItem::Scope(Scope::Playlist(p.id.clone()))
                    });
                self.reveal_sidebar_item(item, w, cx);
            }
            Cmd::FocusSidebar => self.focus_sidebar(w, cx),
            Cmd::Sidebar => match self.navigation().toggled() {
                fluid_ui::Sidebar::Compact { open } => {
                    self.drawer = open;
                    w.focus(if open {
                        &self.drawer_focus
                    } else {
                        &self.focus
                    });
                }
                fluid_ui::Sidebar::Docked { collapsed } => {
                    self.save_layout(self.view.list, collapsed)?;
                    w.focus(&self.focus);
                }
            },
            Cmd::DefaultList(list) => self.save_layout(list, self.view.collapsed)?,
            Cmd::DefaultRail(collapsed) => self.save_layout(self.view.list, collapsed)?,
            Cmd::List(list) => {
                self.save_layout(list, self.view.collapsed)?;
                self.close(w);
                w.focus(&self.focus)
            }
            Cmd::Sort(s) => {
                if matches!(self.panel, Panel::Sort) {
                    self.view.sort = s;
                    self.close(w);
                    self.refresh();
                }
            }
            Cmd::Select(id) => {
                if self.ids.contains(&id) {
                    self.view.selected = Some(id);
                    w.focus(&self.focus)
                }
            }
            Cmd::Play(id) => {
                if let Err(e) = self.play(&id, w, cx) {
                    self.failure = Some(id);
                    return Err(e);
                }
            }
            Cmd::Hidden | Cmd::Favorite => {
                if let Some(g) = self.selected() {
                    let mut p = g.prefs.clone();
                    if matches!(cmd, Cmd::Hidden) {
                        p.hidden = !p.hidden
                    } else {
                        p.favorite = !p.favorite
                    }
                    self.db.edit(&g.id, p)?;
                    self.close(w);
                    self.reload()?;
                    w.focus(&self.focus);
                }
            }
            Cmd::SortMenu => self.open_sort_menu(w, cx),
            Cmd::More => self.show(Panel::More, w, cx),
            Cmd::Help => {
                self.show(Panel::Help, w, cx);
                if self.using_pad() {
                    let [play, sidebar, details, playlists] = self.controller.faces;
                    self.speak(
                        format!("Controller shortcuts. {play} plays. {sidebar} focuses the sidebar. {details} opens details. {playlists} edits playlists. Left trigger searches. Right trigger sorts. View opens shortcuts. Menu opens settings or confirms a form."),
                        w,
                    );
                }
            }
            Cmd::Settings => {
                self.show(Panel::Settings, w, cx);
                if let (status, Some(tip)) = self.controller_status() {
                    self.speak(format!("Settings. {status}. Hold Menu {tip}"), w);
                }
            }
            Cmd::Details => {
                let panel = if self.using_pad() && self.can_dock_details() {
                    Panel::GalleryDetails
                } else {
                    Panel::Details
                };
                self.show(panel, w, cx);
            }
            other => self.workflow(other, w, cx)?,
        }
        Ok(())
    }
}
impl Drop for Launcher {
    fn drop(&mut self) {
        self.sender.close();
        self.discard_cover();
        self.scan_guard.store(true, Ordering::Release);
        self.cancel.store(true, Ordering::Release);
    }
}

fn main() -> Result<()> {
    // SAFETY: this is the first operation in main, before any threads start.
    unsafe { launch::enable_steam_input() };
    let options = local::Options::parse()?;
    if options.run()? {
        return Ok(());
    }
    let fixture = std::env::var_os("CARTRIDGES_FIXTURE").map(PathBuf::from);
    let paths = Paths::for_root(options.root.as_deref())?;
    if fixture.is_some() {
        ensure!(
            paths
                .data
                .parent()
                .is_some_and(|p| p.join(".fixture-root").is_file()),
            "Run the fixture through scripts/demo.sh with isolated storage"
        );
    }
    let path = paths.data.join("library.sqlite3");
    let db = Library::open_desktop(&path)?;
    let db = if let Some(root) = &fixture {
        fixture::seed(&db, root)?;
        drop(db);
        Library::open_desktop(&path)?
    } else {
        db
    };
    let snap = db.snapshot()?;
    Application::new().with_assets(Assets).run(move |cx| {
        input::bindings(cx);
        let bounds = Bounds::centered(None, size(px(1280.), px(760.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(360.), px(480.))),
                app_id: Some(paths::APP_ID.into()),
                ..Default::default()
            },
            move |w, cx| {
                w.set_window_title("Cartridges");
                cx.new(|cx| Launcher::open(db, paths, fixture, snap, w, cx))
            },
        )
        .expect("Unable to open a GPUI window");
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        cx.activate(true);
    });
    Ok(())
}
