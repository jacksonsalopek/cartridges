use super::*;
use std::collections::HashSet;
#[derive(Default)]
pub struct Editor {
    pub game:Option<Game>, pub cover:Option<PathBuf>, pub loading:bool, pub hidden:bool,pub gpu:bool,
}
#[derive(Default)]
pub struct Import {
    pub profiles:Vec<Profile>, pub scans:Vec<Scan>, pub choices:Vec<(Candidate,bool)>,
    pub known:usize, pub unavailable:Vec<String>,pub loading:bool,
}
impl Import {
    pub fn count(&self)->usize{self.choices.iter().filter(|(_,on)|*on).count()}
    pub fn ready(&mut self,scans:Vec<Scan>,snapshot:&Snapshot){
        let known:HashSet<_>=snapshot.games.iter().map(|g|(&g.entry.profile,&g.entry.key)).collect();
        self.choices.clear();self.known=0;self.unavailable.clear();
        for scan in scans.iter().filter(|s|s.profile.enabled&&s.error.is_none()){
            let mut found=HashSet::new();
            for entry in &scan.entries{
                found.insert(&entry.key);
                if !entry.available{self.unavailable.push(entry.data.title.clone())}
                else if known.contains(&(&entry.profile,&entry.key)){self.known+=1}
                else{self.choices.push((entry.clone(),true))}
            }
            if scan.invalid.is_empty(){
                for g in &snapshot.games{
                    if g.entry.profile==scan.profile.id&&!found.contains(&g.entry.key)&&!g.prefs.hidden{
                        self.unavailable.push(g.title().to_owned());
                    }
                }
            }
        }
        self.choices.sort_by_cached_key(|(c,_)|c.data.title.to_lowercase());
        self.scans=scans;self.loading=false;
    }
}
pub fn command(target:&Target)->String{
    match target{
        Target::Steam(n)=>format!("steam steam://rungameid/{n}"),
        Target::Heroic{store,id}=>format!("heroic://launch/{store}/{id}"),
        Target::Lutris(id)=>format!("lutris:rungameid/{id}"),
        Target::Itch(id)=>format!("itch.io · {id}"),
        Target::Review(s)=>s.clone(),
        Target::Unsupported=>String::new(),
        Target::Manual{exe,args,..}=>shell_words::join(std::iter::once(exe.to_string_lossy().into_owned()).chain(args.iter().cloned()))
    }
}
pub fn cwd(target:&Target)->String{
    match target{Target::Manual{cwd:Some(p),..}=>p.to_string_lossy().into_owned(),_=>String::new()}
}
impl Launcher {
    pub fn move_game(&mut self,game:&str,rev:u64,to:usize,cx:&mut App)->Result<()> {
        ensure!(self.view.query.is_empty(),"Clear search before reordering");
        let list=self.playlist().context("Select a playlist")?;
        self.db.reorder(&list.id,rev,game,to)?;
        self.view.selected=Some(game.to_owned());self.reload()?;
        self.note(format!("Moved to position {} of {}",to+1,self.ids.len()),cx);
        Ok(())
    }
    fn start_scan(&mut self,w:&mut Window){
        self.stop_job();
        let guard=self.cancel.clone();
        let Some(import)=&mut self.import else{return};
        import.loading=true;
        let mut profiles=import.profiles.clone();
        let fixture=self.fixture.clone();
        let (seq,tx)=(self.generation,self.sender.clone());
        w.focus(&self.focus);
        std::thread::spawn(move||{
            let scans=if let Some(root)=fixture{
                fixture::scans(&root,&profiles)
            }else{
                for p in &mut profiles{
                    if p.root.as_os_str().is_empty(){p.root=sources::roots(p.source).into_iter().next().unwrap_or_default()}
                }
                profiles.iter().map(|p|if p.enabled{sources::scan(p,&guard)}else{Scan{profile:p.clone(),..Default::default()}}).collect()
            };
            if !guard.load(Ordering::Acquire){let _=tx.send_blocking(Message::Scan(seq,scans));}
        });
    }
    fn choose(&mut self,kind:Pick,w:&mut Window,cx:&mut Context<Self>){
        let directories=matches!(kind,Pick::Cwd|Pick::Root(_)|Pick::Legacy);
        let picker=cx.prompt_for_paths(PathPromptOptions{files:!directories,directories,multiple:false,prompt:Some(if directories{"Choose Folder"}else{"Choose File"}.into())});
        let seq=self.generation;
        cx.spawn_in(w,async move |this,cx|{
            let paths=picker.await;
            let _=this.update_in(cx,|app,w,cx|{
                if seq!=app.generation{return}
                match paths{
                    Ok(Ok(Some(files)))=>if let Some(path)=files.into_iter().next(){app.picked(kind,path,w,cx)},
                    Ok(Ok(None))=>{},
                    _=>app.error="File chooser unavailable. Check your desktop portal.".into(),
                }
                cx.notify()
            });
        }).detach()
    }
    pub fn picked(&mut self,kind:Pick,path:PathBuf,w:&mut Window,cx:&mut Context<Self>){
        let text=path.to_string_lossy().into_owned();
        match kind{
            Pick::Cover=>{
                self.stop_job(); self.editor.loading=true;
                let (dir,seq,tx)=(self.paths.data.clone(),self.generation,self.sender.clone());
                cx.background_spawn(async move{let result=cartridges::artwork::copy_cover(&path,&dir);let _=tx.send(Message::Cover(seq,result)).await;}).detach();
            }
            Pick::Root(i)=>if let Some(imp)=self.import.as_mut(){
                imp.profiles[i].root=path;imp.profiles[i].enabled=true;self.start_scan(w);
            }
            Pick::Exe=>self.set_text(3,shell_words::quote(&text).into_owned(),cx),
            Pick::Cwd=>self.set_text(4,text,cx),
            Pick::Legacy=>{
                self.stop_job();self.show(Panel::Busy,w,cx);
                let (cancel,seq,tx)=(self.cancel.clone(),self.generation,self.sender.clone());
                cx.background_spawn(async move{let result=migration::preview_cancellable(&path,&cancel);let _=tx.send(Message::Preview(seq,result)).await;}).detach()
            }
        }
    }
    fn fields(&self,reset:bool,cx:&mut App){
        let mut values=[String::new(),String::new(),String::new(),String::new()];
        if let Some(g)=&self.editor.game{
            let data=&g.entry.data;
            let target=if reset{&data.target}else{g.target()};
            values=[if reset{data.title.clone()}else{g.title().into()},if reset{data.developer.clone()}else{g.developer().into()},command(target),cwd(target)];
        }
        for (i,s) in values.into_iter().enumerate(){self.set_text(i+1,s,cx)}
    }
    fn save_game(&mut self,w:&mut Window,cx:&mut App)->Result<()>{
        let title=self.text(1,cx).trim().to_string();
        let developer=self.text(2,cx).trim().to_string();
        let cmd=self.text(3,cx);
        let directory=self.text(4,cx);
        ensure!(!title.is_empty(),"Enter a game title");
        ensure!(!self.editor.loading,"Wait for the cover to finish loading");
        let original=self.editor.game.as_ref().map(|g|&g.entry.data);
        let target=if let Some(data)=original && cmd==command(&data.target)&&directory==cwd(&data.target)&&!matches!(data.target,Target::Review(_)|Target::Unsupported){
            data.target.clone()
        }else{
            let mut parts=launch::parse_args(&cmd)?.into_iter();
            let exe=parts.next().context("Choose an executable")?.into();
            Target::Manual{exe,args:parts.collect(),cwd:(!directory.is_empty()).then(||directory.into())}
        };
        launch::validate(&target)?;
        let mut prefs=Prefs{hidden:self.editor.hidden,gpu:self.editor.gpu&&matches!(target,Target::Manual{..}),cover:self.editor.cover.clone(),..Default::default()};
        if let Some(g)=&self.editor.game{
            let data=&g.entry.data;
            prefs.favorite=g.prefs.favorite;
            prefs.title=(data.title!=title).then_some(title);
            prefs.developer=(data.developer!=developer).then_some(developer);
            prefs.target=(data.target!=target).then_some(target);
            self.db.edit(&g.id,prefs)?;
        }else{
            let hidden=prefs.hidden;
            let id=self.db.add(Metadata{title,developer,target,..Default::default()},prefs)?;
            self.view.scope=if hidden{Scope::Hidden}else{Scope::All};self.view.selected=Some(id);
            self.view.query.clear();self.set_text(0,String::new(),cx);
        }
        self.leave_scan(w);self.reload()
    }
    fn save_dialog(&mut self,w:&mut Window,cx:&mut Context<Self>)->Result<()>{
        let name=self.text(5,cx);
        match &self.panel{
            Panel::Editor=>return self.save_game(w,cx),
            Panel::Picker(None)=>{
                let id=self.db.create_playlist(&name,&self.checked)?;
                self.view.scope=Scope::Playlist(id);self.view.query.clear();self.set_text(0,String::new(),cx);
            }
            Panel::Picker(Some(p))=>{
                let mut games=p.games.iter().filter(|id|self.checked.contains(id)||self.snap.game(id).is_some_and(|g|g.prefs.hidden)).cloned().collect::<Vec<_>>();
                games.extend(self.checked.iter().filter(|id|!p.games.contains(id)).cloned());
                self.db.set_playlist(&p.id,p.revision,&p.name,&games)?;
            }
            Panel::Rename(p)=>self.db.set_playlist(&p.id,p.revision,&name,&p.games)?,
            Panel::Memberships(game)=>self.db.set_memberships(game,&self.checked)?,
            _=>return Ok(()),
        }
        self.close(w);self.reload()
    }
    pub fn workflow(&mut self,cmd:Cmd,w:&mut Window,cx:&mut Context<Self>)->Result<()> {
        match cmd{
            Cmd::Add|Cmd::Edit=>{
                let game=if matches!(cmd,Cmd::Edit){self.selected().cloned()}else{None};
                let prefs=game.as_ref().map(|g|g.prefs.clone()).unwrap_or_default();
                self.editor=Editor{game,cover:prefs.cover,hidden:prefs.hidden,gpu:prefs.gpu,loading:false};
                self.show(Panel::Editor,w,cx);self.fields(false,cx);self.input_focus(1,w,cx);
            }
            Cmd::Pick(p)=>self.choose(p,w,cx),
            Cmd::ToggleHidden=>self.editor.hidden=!self.editor.hidden,
            Cmd::Reset=>self.fields(true,cx),
            Cmd::ResetCover=>self.editor.cover=None,
            Cmd::Gpu=>self.editor.gpu=!self.editor.gpu,
            Cmd::Save=>self.save_dialog(w,cx)?,
            Cmd::New(_)|Cmd::EditGames=>{
                let p=if matches!(cmd,Cmd::EditGames){self.playlist().cloned()}else{None};
                self.choices=self.snap.visible(&View::default());
                self.checked=p.as_ref().map(|p|p.games.iter().filter(|id|self.snap.game(id).is_some_and(|g|!g.prefs.hidden)).cloned().collect()).unwrap_or_default();
                if matches!(cmd,Cmd::New(true))&&let Some(g)=self.selected()&& !g.prefs.hidden{self.checked.push(g.id.clone())}
                self.set_text(5,String::new(),cx);
                self.show(Panel::Picker(p),w,cx);
                if matches!(cmd,Cmd::New(_)){self.input_focus(5,w,cx)}
            }
            Cmd::Memberships=>{
                if let Some(id)=self.view.selected.clone(){
                    self.checked=self.snap.playlists.iter().filter(|p|p.games.contains(&id)).map(|p|p.id.clone()).collect();
                    self.choices=self.snap.playlists.iter().map(|p|p.id.clone()).collect();
                    self.show(Panel::Memberships(id),w,cx)
                }
            }
            Cmd::Toggle(id)=>if self.checked.contains(&id){self.checked.retain(|i|i!=&id)}else{self.checked.push(id)},
            Cmd::Rename|Cmd::Delete=>if let Some(p)=self.playlist().cloned(){
                if matches!(cmd,Cmd::Rename){self.set_text(5,p.name.clone(),cx);self.show(Panel::Rename(p),w,cx);self.input_focus(5,w,cx)}
                else{self.show(Panel::Delete(p),w,cx)}
            }
            Cmd::ConfirmDelete=>if let Panel::Delete(p)=&self.panel{
                self.db.delete_playlist(&p.id)?;self.close(w);self.reload()?;
            }
            Cmd::Remove(game)=>if let Some(p)=self.playlist().cloned(){
                let mut games=p.games.clone();games.retain(|id|id!=&game);
                self.db.set_playlist(&p.id,p.revision,&p.name,&games)?;
                self.removed=Some((p.clone(),p.revision+1));self.reload()?;w.focus(&self.focus);
            }
            Cmd::UndoRemove=>if let Some((p,rev))=self.removed.take(){self.db.set_playlist(&p.id,rev,&p.name,&p.games)?;self.reload()?},
            Cmd::Import=>{
                self.close(w);
                let mut profiles=Vec::new();
                for source in Source::SCANNABLE{
                    let mut existing=self.snap.profiles.iter().filter(|p|p.source==source).peekable();
                    if existing.peek().is_none(){profiles.push(Profile{source,id:uid(),enabled:true,..Default::default()})}
                    else{profiles.extend(existing.cloned())}
                }
                self.import=Some(Import{profiles,..Default::default()});self.start_scan(w)
            }
            Cmd::Scan=>self.start_scan(w),
            Cmd::Enable(i)=>if let Some(imp)=self.import.as_mut(){
                imp.profiles[i].enabled=!imp.profiles[i].enabled;self.start_scan(w)
            }
            Cmd::Sources=>self.show(Panel::Sources,w,cx),
            Cmd::AddProfile(source)=>{
                self.close(w);
                if let Some(imp)=self.import.as_mut(){let n=imp.profiles.len();imp.profiles.push(Profile{source,id:uid(),enabled:false,..Default::default()});self.choose(Pick::Root(n),w,cx)}
            }
            Cmd::Mark(i)=>if let Some(imp)=self.import.as_mut()&&let Some((_,on))=imp.choices.get_mut(i){*on=!*on},
            Cmd::MarkAll=>if let Some(imp)=self.import.as_mut(){let new=imp.count()!=imp.choices.len();for (_,on) in &mut imp.choices{*on=new}},
            Cmd::Commit=>if let Some(import)=&self.import{
                ensure!(!import.loading,"Wait for the scan to finish");
                let selected=import.choices.iter().filter(|(_,on)|*on).map(|(c,_)|(c.profile.clone(),c.key.clone())).collect::<Vec<_>>();
                let result=self.db.commit(&import.scans,&selected,&self.view)?;
                if let Some(first)=result.added.first(){
                    self.view.scope=Scope::All;self.view.sort=Sort::Added;self.view.query.clear();self.set_text(0,String::new(),cx);
                    self.view.selected=Some(first.clone());self.imported=format!("{} games imported",result.added.len());
                }
                if result.skipped>0{self.note(format!("{} skipped",result.skipped),cx)}
                self.leave_scan(w);self.reload()?;
            }
            Cmd::Undo=>{
                let changed=self.db.undo_impact()?;
                if changed.is_empty(){self.workflow(Cmd::UndoConfirm(false),w,cx)?}
                else{self.show(Panel::Undo(changed),w,cx)}
            }
            Cmd::UndoConfirm(keep)=>{
                let keep=match &self.panel{Panel::Undo(games) if keep=>games.as_slice(),_=>&[]};
                self.view=self.db.undo(keep)?;self.set_text(0,self.view.query.clone(),cx);
                self.paths.save(&self.view)?;self.imported.clear();self.removed=None;self.close(w);self.reload()?;
            }
            Cmd::Migrate=>self.choose(Pick::Legacy,w,cx),
            Cmd::ConfirmMigration=>if let Panel::Legacy(preview)=&self.panel{
                let report=migration::activate_into(preview,&mut self.db,&self.paths.data,&self.cancel)?;
                self.close(w);self.reload()?;self.note(format!("{} copied · {} skipped",report.imported,report.skipped),cx)
            }
            _=>unreachable!("command handled by window"),
        }
        Ok(())
    }
}
