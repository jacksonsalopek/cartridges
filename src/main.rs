use cartridges::model::Scope;
mod dialogs;
mod fixture;
mod gallery;
mod input;
mod paths;
mod ui;
mod workflow;

use anyhow::{Context as _,Result,ensure};
use cartridges::{geometry::{Grid,reconcile},launch,library::{Library,Snapshot},migration,model::*,sources};
use gpui::{prelude::*,*,Context};
use input::TextInput;
use paths::Paths;
use std::{path::PathBuf,sync::{Arc,atomic::{AtomicBool,Ordering}},time::Duration};
use workflow::{Import,Editor};

#[derive(rust_embed::RustEmbed)]
#[folder="assets"]
struct Assets;
impl AssetSource for Assets {
    fn load(&self,path:&str)->Result<Option<std::borrow::Cow<'static,[u8]>>>{Ok(Self::get(path).map(|asset|asset.data))}
    fn list(&self,path:&str)->Result<Vec<SharedString>>{Ok(Self::iter().filter(|s|s.starts_with(path)).map(|s|s.to_string().into()).collect())}
}

#[derive(Clone,Debug)]
enum Cmd {
    Scope(Scope), Sidebar, List(bool), Sort(Sort), SortMenu, Select(Id), Play(Id),
    Favorite, Hidden, More, Details, Help, Settings, Search, Clear, Dismiss, Save,
    Edit, Add, Pick(Pick), Gpu, ToggleHidden, Reset, ResetCover,
    Playlists, New(bool), Memberships, EditGames, Rename, Delete, ConfirmDelete,
    Toggle(Id), Remove(Id), UndoRemove,
    Import, Scan, Enable(usize), Mark(usize), MarkAll, Commit, Undo, UndoConfirm(bool),
    Migrate, ConfirmMigration, AddProfile(Source), Sources,
}
#[derive(Clone,Debug)]
enum Pick { Cover, Exe, Cwd, Root(usize), Legacy }
#[derive(Clone)]
enum Panel {
    None, Sort, More, Details, Help, Settings, Rail, Memberships(Id), Editor,
    Picker(Option<Playlist>), Rename(Playlist), Delete(Playlist), Undo(Vec<Id>),
    Legacy(migration::Preview), Busy, Sources,
}
impl Panel {fn visible(&self)->bool{!matches!(self,Self::None)}}
enum Message {
    Photo(PathBuf,Option<Arc<RenderImage>>), 
    Scan(u64,Vec<Scan>), Results(u64,Vec<Id>), Launch(Event), Clear(u64),
    Preview(u64,Result<migration::Preview>), Cover(u64,Result<PathBuf>),
    Simulated(Id),
}
type Tx=async_channel::Sender<Message>;
struct Launcher {
    paths:Paths, db:Library, snap:Arc<Snapshot>, view:View, ids:Vec<Id>,
    grid:Grid, width:f32, height:f32, rail:bool, scroll:UniformListScrollHandle, anchor:bool,
    focus:FocusHandle, invoker:Option<FocusHandle>, panel_focus:FocusHandle, inputs:Vec<Entity<TextInput>>,
    sender:Tx, gallery:gallery::Gallery, coordinator:launch::Coordinator, fixture:Option<PathBuf>, simulated:Vec<Id>,
    panel:Panel, editor:Editor, checked:Vec<Id>, choices:Vec<Id>, picker_scroll:UniformListScrollHandle,
    import:Option<Import>, removed:Option<(Playlist,u64)>, imported:String,
    generation:u64, cancel:Arc<AtomicBool>, search:u64, notice:u64, status:String, error:String,
    failure:Option<Id>, cursor:usize, keyboard:bool,
}
impl Launcher{
    fn open(db:Library,paths:Paths,fixture:Option<PathBuf>,snap:Snapshot,window:&mut Window,cx:&mut Context<Self>)->Self{
        let (sender,receiver)=async_channel::unbounded();
        cx.spawn_in(window,async move|this,cx|{
            while let Ok(msg)=receiver.recv().await {
                if this.update_in(cx,|app,w,cx|{
                    if let Err(e)=app.message(msg,w,cx){app.error=e.to_string()}
                    cx.notify();
                }).is_err(){break}
            }
        }).detach();
        let inputs:Vec<_>=["Search games","Game title","Optional","Executable and arguments","Default","Playlist name"].into_iter().map(|p|cx.new(|cx|TextInput::new(p,cx))).collect();
        cx.observe(&inputs[0],|app,t,cx|{
            let query=t.read(cx).content.to_string();
            if query==app.view.query{return}
            app.view.query=query;
            app.search+=1;
            let (seq,snap,view,tx)=(app.search,app.snap.clone(),app.view.clone(),app.sender.clone());
            cx.background_spawn(async move{
                let ids=snap.visible(&view);
                let _=tx.send(Message::Results(seq,ids)).await;
            }).detach();
            cx.notify();
        }).detach();
        for input in &inputs[1..]{cx.observe(input,|_,_,cx|cx.notify()).detach();}
        let mut view=paths.view();
        let ids=snap.visible(&view);
        view.selected=ids.first().cloned();
        let focus=cx.focus_handle().tab_stop(true);
        window.focus(&focus);
        let gallery=gallery::Gallery::new(paths.cache.clone(),sender.clone());
        Self{paths,db,snap:Arc::new(snap),view,ids,grid:Grid::fit(1024.),width:1280.,height:760.,rail:false,scroll:UniformListScrollHandle::new(),anchor:true,
            focus,panel_focus:cx.focus_handle(),invoker:None,inputs,sender,gallery,coordinator:Default::default(),fixture,simulated:Vec::new(),
            panel:Panel::None,editor:Default::default(),checked:Vec::new(),choices:Vec::new(),picker_scroll:UniformListScrollHandle::new(),
            import:None,removed:None,imported:String::new(),generation:0,cancel:Default::default(),search:0,notice:0,status:String::new(),error:String::new(),failure:None,cursor:0,keyboard:false}
    }
    fn selected(&self)->Option<&Game>{self.snap.game(self.view.selected.as_ref()?)}
    fn playlist(&self)->Option<&Playlist>{if let Scope::Playlist(id)=&self.view.scope{self.snap.playlist(id)}else{None}}
    fn position(&self)->usize{self.ids.iter().position(|id|Some(id)==self.view.selected.as_ref()).unwrap_or(0)}
    fn set_ids(&mut self,ids:Vec<Id>){
        self.view.selected=reconcile(&ids,self.view.selected.as_ref(),self.position());
        self.ids=ids;self.anchor=true;
    }
    fn refresh(&mut self){
        self.search+=1;
        if matches!(self.view.scope,Scope::Playlist(_))&&self.playlist().is_none(){self.view.scope=Scope::All}
        self.set_ids(self.snap.visible(&self.view));
    }
    fn reload(&mut self)->Result<()> {self.snap=Arc::new(self.db.snapshot()?);self.refresh();Ok(())}
    fn set_text(&self,index:usize,text:String,cx:&mut App){self.inputs[index].update(cx,|input,cx|input.set(text,cx));}
    fn text(&self,index:usize,cx:&App)->String{self.inputs[index].read(cx).content.to_string()}
    fn input_focus(&self,index:usize,w:&mut Window,cx:&App){w.focus(&self.inputs[index].focus_handle(cx))}
    fn show(&mut self,panel:Panel,w:&mut Window,cx:&mut App){
        if !self.panel.visible(){self.invoker=w.focused(cx)}
        self.panel=panel;
        self.cursor=0;
        self.error.clear();
        self.picker_scroll=UniformListScrollHandle::new();
        w.focus(&self.panel_focus);
    }
    fn stop_job(&mut self) {
        self.cancel.store(true,Ordering::Release);
        self.cancel=Default::default();
        self.generation+=1;
    }
    fn close(&mut self,w:&mut Window){
        self.stop_job();
        self.panel=Panel::None; self.error.clear(); self.failure=None;
        w.focus(self.invoker.take().as_ref().unwrap_or(&self.focus));
    }
    fn leave_scan(&mut self,w:&mut Window){
        self.import=None;self.close(w);w.focus(&self.focus);self.anchor=true;
    }
    fn note(&mut self,text:String,cx:&mut App){
        self.status=text;self.notice+=1;
        let (seq,tx)=(self.notice,self.sender.clone());
        let timer=cx.background_executor().timer(Duration::from_secs(4));
        cx.background_spawn(async move{timer.await;let _=tx.send(Message::Clear(seq)).await;}).detach();
    }
    fn busy(&self,id:&str)->bool{self.coordinator.pending(id)||self.simulated.iter().any(|s|s==id)}
    fn play(&mut self,id:&str,w:&mut Window,cx:&mut App)->Result<()> {
        if self.busy(id)||self.coordinator.running(id){return Ok(())}
        self.close(w);
        let tx=self.sender.clone();
        if self.fixture.is_some(){
            self.simulated.push(id.to_owned());
            let id=id.to_owned();let timer=cx.background_executor().timer(Duration::from_millis(850));
            cx.background_spawn(async move{timer.await;let _=tx.send(Message::Simulated(id)).await;}).detach();
            return Ok(())
        }
        let snapshot=self.db.snapshot()?;
        let game=snapshot.game(id).context("Game no longer exists")?;
        let evt=self.coordinator.start_with_profile(game,snapshot.profiles.iter().find(|p|p.id==game.entry.profile),move|event|{let _=tx.send_blocking(Message::Launch(event));})?;
        self.db.event(&evt)?;
        Ok(())
    }
    fn message(&mut self,msg:Message,w:&mut Window,cx:&mut Context<Self>)->Result<()> {
        match msg{
            Message::Photo(path,data)=>self.gallery.receive(path,data,w,cx),
            Message::Results(seq,ids) if seq==self.search=>self.set_ids(ids),
            Message::Clear(seq) if seq==self.notice=>self.status.clear(),
            Message::Simulated(id)=>{
                self.simulated.retain(|s|s!=&id);
                if let Some(g)=self.snap.game(&id){self.note(format!("Simulated launch · {}",g.title()),cx)}
            }
            Message::Launch(evt) if self.coordinator.accept(&evt)=>{
                self.db.event(&evt)?;
                let game=self.snap.game(&evt.game).context("Game removed")?;
                match evt.outcome{
                    Outcome::Opened=>self.note(format!("{} opened in {}",game.title(),game.source().label()),cx),
                    Outcome::Failed(reason)=>{self.failure=Some(evt.game);self.error=format!("{} · {reason}",game.title())}
                    Outcome::Timeout=>{self.failure=Some(evt.game);self.error=format!("{} timed out. Status unknown.",game.title())}
                    _=>self.reload()?,
                }
            }
            Message::Scan(g,scans) if g==self.generation=>{
                if let Some(import)=self.import.as_mut(){import.profiles=scans.iter().map(|s|s.profile.clone()).collect();import.ready(scans,&self.snap);self.cursor=0;}
            }
            Message::Preview(g,result) if g==self.generation=>{
                self.show(Panel::Settings,w,cx);
                self.show(Panel::Legacy(result?),w,cx);
            }
            Message::Cover(g,result) if g==self.generation=>{
                self.editor.loading=false;self.editor.cover=Some(result?);
            }
            _=>{}
        }
        Ok(())
    }
    fn dispatch(&mut self,cmd:Cmd,w:&mut Window,cx:&mut Context<Self>){
        self.error.clear();
        if let Err(err)=self.action(cmd,w,cx){
            self.error=err.to_string();
            if self.db.revision().ok()!=Some(self.snap.revision){let _=self.reload();}
        }
        cx.notify()
    }
    fn action(&mut self,cmd:Cmd,w:&mut Window,cx:&mut Context<Self>)->Result<()>{
        match cmd{
            Cmd::Dismiss=>if self.panel.visible(){self.close(w)}else if self.import.is_some(){self.leave_scan(w)}else{self.action(Cmd::Clear,w,cx)?},
            Cmd::Clear=>{self.set_text(0,String::new(),cx);w.focus(&self.focus)}
            Cmd::Search=>{self.close(w);self.input_focus(0,w,cx)}
            Cmd::Scope(scope)=>{
                self.leave_scan(w);
                if self.view.scope!=scope{self.view.selected=None;self.ids.clear()}
                self.view.scope=scope;self.refresh();
            }
            Cmd::Sidebar=>{self.view.collapsed=!self.view.collapsed;self.paths.save(&self.view)?;self.anchor=true;w.focus(&self.focus);}
            Cmd::List(list)=>{self.view.list=list;self.close(w);self.paths.save(&self.view)?;self.anchor=true;w.focus(&self.focus)}
            Cmd::Sort(s)=>{self.view.sort=s;self.close(w);self.refresh();w.focus(&self.focus)}
            Cmd::Select(id)=>{self.view.selected=Some(id);w.focus(&self.focus)}
            Cmd::Play(id)=>{if let Err(e)=self.play(&id,w,cx){self.failure=Some(id);return Err(e)}}
            Cmd::Hidden|Cmd::Favorite=>{
                if let Some(g)=self.selected(){
                    let mut p=g.prefs.clone();
                    if matches!(cmd,Cmd::Hidden){p.hidden=!p.hidden}else{p.favorite=!p.favorite}
                    self.db.edit(&g.id,p)?;self.close(w);self.reload()?;w.focus(&self.focus);
                }
            }
            Cmd::SortMenu=>self.show(Panel::Sort,w,cx),
            Cmd::More=>self.show(Panel::More,w,cx),
            Cmd::Help=>self.show(Panel::Help,w,cx),
            Cmd::Settings=>self.show(Panel::Settings,w,cx),
            Cmd::Details=>self.show(Panel::Details,w,cx),
            Cmd::Playlists=>self.show(Panel::Rail,w,cx),
            other=>self.workflow(other,w,cx)?,
        }
        Ok(())
    }
}
impl Drop for Launcher{fn drop(&mut self){self.cancel.store(true,Ordering::Release);}}

fn main()->Result<()> {
    let fixture=std::env::var_os("CARTRIDGES_FIXTURE").map(PathBuf::from);
    let paths=Paths::open()?;
    if fixture.is_some(){
        ensure!(paths.data.parent().is_some_and(|p|p.join(".fixture-root").is_file()),"Run the fixture through scripts/demo.sh with isolated storage");
    }
    let path=paths.data.join("library.sqlite3");
    let db=Library::open_desktop(&path)?;
    let db=if let Some(root)=&fixture{fixture::seed(&db,root)?;drop(db);Library::open_desktop(&path)?}else{db};
    let snap=db.snapshot()?;
    Application::new().with_assets(Assets).run(move|cx|{
        input::bindings(cx);
        let bounds=Bounds::centered(None,size(px(1280.),px(760.)),cx);
        cx.open_window(WindowOptions{window_bounds:Some(WindowBounds::Windowed(bounds)),
            window_min_size:Some(size(px(720.),px(480.))),app_id:Some(paths::APP_ID.into()),
            ..Default::default()},move|w,cx|{
            w.set_window_title("Cartridges");
            cx.new(|cx|Launcher::open(db,paths,fixture,snap,w,cx))
        }).expect("Unable to open a GPUI window");
        cx.on_window_closed(|cx|if cx.windows().is_empty(){cx.quit()}).detach();
        cx.activate(true);
    });
    Ok(())
}
