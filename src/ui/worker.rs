//! Layout and raster jobs are independent: scrolling never waits for a whole-book raster.
use arbor_native::{
    media::Assets,
    model::Project,
    render::{Book, Engine},
};
use eframe::egui::{self, TextureHandle, TextureOptions};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Instant,
};

enum Update {
    Book(u64, Result<Arc<Book>, String>),
    Tile(Key, Result<egui::ColorImage, String>),
}
struct Layout {
    epoch: u64,
    model: Project,
    assets: Arc<Assets>,
}
type Key = (u64, u32);
struct Tile {
    key: Key,
    book: Arc<Book>,
    page: usize,
}
struct Cached {
    handle: TextureHandle,
    used: Instant,
}
pub struct Worker {
    typeset: Sender<Layout>,
    raster: Sender<Tile>,
    recv: Receiver<Update>,
    pending: HashSet<Key>,
    textures: HashMap<Key, Cached>,
    // Exact tiles painted on the document canvas. A small navigator preview
    // must never certify a new full-size page as having reached the display.
    displayed: HashMap<usize, Key>,
    pub book: Option<Arc<Book>>,
    pub ready: u64,
    pub sent: u64,
    pub problem: Option<String>,
}
fn worker(name: &str, run: impl FnOnce() + Send + 'static) {
    thread::Builder::new().name(name.into()).stack_size(16 * 1024 * 1024).spawn(run).expect("worker thread");
}
impl Worker {
    pub fn new(ctx: &egui::Context) -> Self {
        let (typeset, rx) = mpsc::channel::<Layout>();
        let (raster, pixels) = mpsc::channel::<Tile>();
        let (send, recv) = mpsc::channel();
        let tx = send.clone();
        let ui = ctx.clone();
        worker("arbor-layout", move || {
            let mut engine = Engine::default();
            while let Ok(mut job) = rx.recv() {
                while let Ok(newest) = rx.try_recv() {
                    job = newest;
                }
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    engine.compose(&job.model, &job.assets)
                }))
                .map_err(|_| "조판이 중단되었습니다. 수식과 그림을 확인하세요.".to_owned())
                .and_then(|v| v.map(Arc::new).map_err(|e| format!("{e:#}")));
                if tx.send(Update::Book(job.epoch, result)).is_err() {
                    break;
                }
                ui.request_repaint();
            }
        });
        let ui = ctx.clone();
        worker("arbor-pages", move || {
            while let Ok(job) = pixels.recv() {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    job.book.raster(job.page, job.key.1)
                }))
                .map_err(|_| "쪽 이미지를 그리지 못했습니다.".to_owned())
                .and_then(|v| v.map_err(|e| e.to_string()))
                .map(|pic| {
                    egui::ColorImage::from_rgba_unmultiplied(
                        [pic.width() as usize, pic.height() as usize],
                        pic.as_raw(),
                    )
                });
                if send.send(Update::Tile(job.key, result)).is_err() {
                    break;
                }
                ui.request_repaint();
            }
        });
        Self {
            typeset,
            raster,
            recv,
            pending: HashSet::new(),
            textures: HashMap::new(),
            displayed: HashMap::new(),
            book: None,
            ready: 0,
            sent: 0,
            problem: None,
        }
    }
    pub fn layout(&mut self, epoch: u64, model: &Project, assets: Arc<Assets>) {
        self.sent = epoch;
        if self.typeset.send(Layout { epoch, model: model.clone(), assets }).is_err() {
            self.problem = Some("조판기를 시작하지 못했습니다.".into());
        }
    }
    pub fn clear(&mut self) {
        self.book = None;
        self.ready = 0;
        self.problem = None;
        self.textures.clear();
        self.displayed.clear();
    }
    pub fn poll(&mut self, ctx: &egui::Context, epoch: u64) {
        while let Ok(result) = self.recv.try_recv() {
            match result {
                Update::Book(id, r) if id == epoch => {
                    self.ready = id;
                    match r {
                        Ok(d) => {
                            self.book = Some(d);
                            self.problem = None;
                        }
                        Err(msg) => self.problem = Some(msg),
                    }
                }
                Update::Book(..) => {}
                Update::Tile(k, r) => {
                    self.pending.remove(&k);
                    match r {
                        Ok(pix) => {
                            let handle = ctx.load_texture(
                                format!("sheet-{}-{}", k.0, k.1),
                                pix,
                                TextureOptions::LINEAR,
                            );
                            self.textures.insert(k, Cached { handle, used: Instant::now() });
                        }
                        Err(msg) => self.problem = Some(msg),
                    }
                }
            }
        }
        let mut bytes: usize = self.textures.values().map(|c| c.handle.byte_size()).sum();
        while bytes > 160 * 1024 * 1024 && self.textures.len() > 3 {
            let k = *self.textures.iter().min_by_key(|(_, v)| v.used).unwrap().0;
            if let Some(c) = self.textures.remove(&k) {
                bytes -= c.handle.byte_size();
            }
            self.displayed.retain(|_, tile| *tile != k);
        }
    }
    pub fn canvas_tile(&mut self, page: usize, width: u32) -> Option<TextureHandle> {
        let tile = self.texture(page, width);
        let &hash = self.book.as_ref()?.hashes.get(page)?;
        let key = (hash, width.div_ceil(48).saturating_mul(48).clamp(144, 2784));
        if self.textures.contains_key(&key) {
            self.displayed.insert(page, key);
            return tile;
        }
        // Keep a crisp page during a short render. Once there is a new tile,
        // prefer current content at any resolution to the previous revision.
        tile.or_else(|| {
            self.displayed.get(&page).and_then(|k| self.textures.get(k)).map(|t| t.handle.clone())
        })
    }
    pub fn texture(&mut self, page: usize, width: u32) -> Option<TextureHandle> {
        let book = self.book.as_ref()?;
        let hash = *book.hashes.get(page)?;
        let w = width.div_ceil(48).saturating_mul(48).clamp(144, 2784);
        let key = (hash, w);
        if let Some(c) = self.textures.get_mut(&key) {
            c.used = Instant::now();
            return Some(c.handle.clone());
        }
        if self.pending.len() < 10 && self.pending.insert(key) {
            let _ = self.raster.send(Tile { key, book: book.clone(), page });
        }
        self.textures
            .iter()
            .filter(|(k, _)| k.0 == hash)
            .min_by_key(|(k, _)| k.1.abs_diff(w))
            .map(|(_, c)| c.handle.clone())
    }
}

impl Worker {
    pub(super) fn page_drawn(&self, n: usize) -> bool {
        self.book
            .as_ref()
            .and_then(|b| b.hashes.get(n))
            .is_some_and(|hash| self.displayed.get(&n).is_some_and(|key| key.0 == *hash))
    }
}
