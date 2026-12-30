//! A small off-thread thumbnail pipeline. Retain only the hot set of GPUI images.
use super::*;
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(super) struct Key {
    path: PathBuf,
    poster: bool,
}

struct Job {
    key: Key,
    cancel: Arc<AtomicBool>,
}
type Photo = Arc<RenderImage>;
type Item = (u64, Option<Photo>);
pub struct Gallery {
    sender: async_channel::Sender<Job>,
    pending: RefCell<HashMap<Key, (u64, Arc<AtomicBool>)>>,
    ready: RefCell<HashMap<Key, Item>>,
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
                    let data = cartridges::artwork::load_thumbnail(&job.key.path, &cache)
                        .ok()
                        .map(|pixels| {
                            let mut pixels = if job.key.poster {
                                crop_poster(pixels)
                            } else {
                                pixels
                            };
                            for pixel in pixels.pixels_mut() {
                                pixel.0.swap(0, 2)
                            }
                            Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
                        });
                    if !job.cancel.load(Ordering::Acquire)
                        && results
                            .send_blocking(Message::Photo(job.key, data))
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
    fn load(&self, path: &std::path::Path, poster: bool) -> Option<Photo> {
        let key = Key {
            path: path.to_owned(),
            poster,
        };
        if let Some((seen, data)) = self.ready.borrow_mut().get_mut(&key) {
            *seen = self.epoch;
            return data.clone();
        }
        let mut jobs = self.pending.borrow_mut();
        if self.ready.borrow().len() >= 128
            && self.ready.borrow().values().all(|v| v.0 + 1 >= self.epoch)
        {
            return None;
        }
        if let Some((seen, _)) = jobs.get_mut(&key) {
            *seen = self.epoch;
            return None;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        if self
            .sender
            .try_send(Job {
                key: key.clone(),
                cancel: cancel.clone(),
            })
            .is_ok()
        {
            jobs.insert(key, (self.epoch, cancel));
        }
        None
    }
    pub fn receive(&mut self, path: Key, image: Option<Photo>, window: &mut Window, cx: &mut App) {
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
            self.load(p, true);
        }
    }
    pub fn cover(&self, g: &Game, w: f32, h: f32) -> Div {
        let img = g
            .cover()
            .and_then(|path| self.load(path, w < h))
            .or_else(|| {
                g.entry
                    .data
                    .cover
                    .as_ref()
                    .and_then(|path| self.load(path, w < h))
            });
        self.poster(g.title(), img, w, h)
    }
    pub fn candidate(&self, c: &Candidate, w: f32, h: f32) -> Div {
        self.poster(
            &c.data.title,
            c.data
                .cover
                .as_ref()
                .and_then(|path| self.load(path, w < h)),
            w,
            h,
        )
    }
    fn poster(&self, title: &str, data: Option<Photo>, w: f32, h: f32) -> Div {
        let palette = [0x493037, 0x273947, 0x233932, 0x443626, 0x343148, 0x382836];
        let hash = title
            .bytes()
            .fold(0usize, |n, c| n.wrapping_mul(31).wrapping_add(c as usize));
        let radius = px(if w > h {
            0.
        } else if w > 100. {
            6.
        } else if w == h {
            1.
        } else {
            3.
        });
        let mut frame = div()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .rounded(radius)
            .overflow_hidden()
            .bg(rgb(palette[hash % palette.len()]))
            .flex()
            .justify_center()
            .items_center();
        if let Some(data) = data {
            frame = frame.child(img(data).size_full().rounded(radius).object_fit(if w < h {
                ObjectFit::Fill
            } else {
                ObjectFit::Cover
            }))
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

// GPUI applies image radii to the fitted sprite. With ObjectFit::Cover a
// wide image's corners would be outside the visible clip rectangle. Crop
// only the display thumbnail on the worker and keep banners independent.
fn crop_poster(pixels: image::RgbaImage) -> image::RgbaImage {
    let (w, h) = pixels.dimensions();
    let width = w.min((h * 2 + 1) / 3);
    let height = h.min((w * 3).div_ceil(2));
    if (w, h) == (width, height) {
        pixels
    } else {
        image::imageops::crop_imm(&pixels, (w - width) / 2, (h - height) / 2, width, height)
            .to_image()
    }
}

#[::core::prelude::v1::test]
fn poster_crop_keeps_center_and_small_images() {
    for (w, h) in [(150, 225), (250, 225), (150, 325), (1, 1)] {
        let pixels =
            image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
        let cropped = crop_poster(pixels);
        assert_eq!(cropped.dimensions(), (w.min(150), h.min(225)));
        assert_eq!(
            cropped[(0, 0)].0,
            [
                ((w - w.min(150)) / 2) as u8,
                ((h - h.min(225)) / 2) as u8,
                0,
                255
            ]
        );
    }
}
