//! A small off-thread thumbnail pipeline. Retain only the hot set of GPUI images.
use super::*;
use std::cell::RefCell;
use std::collections::HashMap;

struct Job {
    path: PathBuf,
    cancel: Arc<AtomicBool>,
}
type Photo = Arc<RenderImage>;
type Item = (u64, Option<Photo>);
pub struct Gallery {
    sender: async_channel::Sender<Job>,
    pending: RefCell<HashMap<PathBuf, (u64, Arc<AtomicBool>)>>,
    ready: RefCell<HashMap<PathBuf, Item>>,
    epoch: u64,
}
impl Gallery {
    pub fn new(cache: PathBuf, results: async_channel::Sender<Message>) -> Self {
        let (sender, rx) = async_channel::bounded::<Job>(160);
        for _ in 0..3 {
            let rx = rx.clone();
            let cache = cache.clone();
            let results = results.clone();
            std::thread::spawn(move || {
                while let Ok(job) = rx.recv_blocking() {
                    if job.cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    let data = cartridges::artwork::load_thumbnail(&job.path, &cache)
                        .ok()
                        .map(|mut pixels| {
                            for pixel in pixels.pixels_mut() {
                                pixel.0.swap(0, 2)
                            }
                            Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
                        });
                    if !job.cancel.load(Ordering::Acquire)
                        && results
                            .send_blocking(Message::Photo(job.path, data))
                            .is_err()
                    {
                        break;
                    }
                }
            });
        }
        Self {
            sender,
            pending: RefCell::default(),
            ready: RefCell::default(),
            epoch: 0,
        }
    }
    pub fn reset(&mut self, w: &mut Window, cx: &mut App) {
        for (_, (_, cancel)) in self.pending.get_mut().drain() {
            cancel.store(true, Ordering::Release)
        }
        for (_, (_, data)) in self.ready.get_mut().drain() {
            if let Some(img) = data {
                cx.drop_image(img, Some(w))
            }
        }
    }
    pub fn frame(&mut self) {
        self.epoch += 1;
        self.pending.get_mut().retain(|_, (seen, cancel)| {
            if *seen + 1 >= self.epoch {
                return true;
            }
            cancel.store(true, Ordering::Release);
            false
        });
    }
    fn load(&self, path: &PathBuf) -> Option<Photo> {
        if let Some((seen, data)) = self.ready.borrow_mut().get_mut(path) {
            *seen = self.epoch;
            return data.clone();
        }
        let mut jobs = self.pending.borrow_mut();
        if self.ready.borrow().len() >= 128
            && self.ready.borrow().values().all(|v| v.0 + 1 >= self.epoch)
        {
            return None;
        }
        if let Some((seen, _)) = jobs.get_mut(path) {
            *seen = self.epoch;
            return None;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        if self
            .sender
            .try_send(Job {
                path: path.clone(),
                cancel: cancel.clone(),
            })
            .is_ok()
        {
            jobs.insert(path.clone(), (self.epoch, cancel));
        }
        None
    }
    pub fn receive(
        &mut self,
        path: PathBuf,
        image: Option<Photo>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.pending.get_mut().remove(&path).is_none() {
            return;
        }
        let ready = self.ready.get_mut();
        if ready.len() >= 128
            && let Some(key) = ready
                .iter()
                .min_by_key(|(_, v)| v.0)
                .map(|(p, _)| p.clone())
            && let Some((_, Some(old))) = ready.remove(&key)
        {
            cx.drop_image(old, Some(window))
        }
        ready.insert(path, (self.epoch, image));
    }
    pub fn prefetch(&self, g: &Game) {
        if let Some(p) = g.cover() {
            self.load(p);
        }
    }
    pub fn cover(&self, g: &Game, w: f32, h: f32) -> Div {
        let img = g
            .cover()
            .and_then(|path| self.load(path))
            .or_else(|| g.entry.data.cover.as_ref().and_then(|path| self.load(path)));
        self.poster(g.title(), img, w, h)
    }
    pub fn candidate(&self, c: &Candidate, w: f32, h: f32) -> Div {
        self.poster(
            &c.data.title,
            c.data.cover.as_ref().and_then(|path| self.load(path)),
            w,
            h,
        )
    }
    fn poster(&self, title: &str, data: Option<Photo>, w: f32, h: f32) -> Div {
        let palette = [0x493037, 0x273947, 0x233932, 0x443626, 0x343148, 0x382836];
        let hash = title
            .bytes()
            .fold(0usize, |n, c| n.wrapping_mul(31).wrapping_add(c as usize));
        let mut frame = div()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .rounded(px(if w > 100. { 6. } else { 3. }))
            .overflow_hidden()
            .bg(rgb(palette[hash % palette.len()]))
            .flex()
            .justify_center()
            .items_center();
        if let Some(data) = data {
            frame = frame.child(img(data).size_full().object_fit(ObjectFit::Cover))
        } else if w >= 90. {
            frame = frame
                .p(px(12.))
                .text_center()
                .text_size(px(18.))
                .line_height(px(24.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(0xeee8e8))
                .child(title.to_owned())
        } else if w >= 20. {
            frame = frame
                .text_size(px(12.))
                .child(title.chars().take(1).collect::<String>())
        }
        frame
    }
}
