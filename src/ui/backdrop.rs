//! In-memory modal backdrop. Only the application's own rendered viewport is
//! sampled, once on open. Native window contents never leave this process.
use super::*;
#[derive(Default)]
pub(super) struct Backdrop {
    pending: Option<mpsc::Receiver<ColorImage>>,
    texture: Option<TextureHandle>,
    active: bool,
    size: Vec2,
    document: String,
    revision: u64,
}
fn soften(image: &ColorImage, step: usize) -> ColorImage {
    let w = image.width();
    let h = image.height();
    let nw = w.div_ceil(step);
    let nh = h.div_ceil(step);
    let mut reduced = Vec::with_capacity(nw * nh);
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            let (mut red, mut green, mut blue, mut n) = (0u32, 0u32, 0u32, 0u32);
            for v in y..(y + step).min(h) {
                for p in &image.pixels()[v * w + x..v * w + (x + step).min(w)] {
                    red += p.r() as u32;
                    green += p.g() as u32;
                    blue += p.b() as u32;
                    n += 1;
                }
            }
            reduced.push(Color32::from_rgb((red / n) as u8, (green / n) as u8, (blue / n) as u8));
        }
    }
    let mix = |a: Color32, b: Color32, c: Color32| {
        let mean = |a: u8, b: u8, c: u8| ((a as u16 + 2 * b as u16 + c as u16 + 2) / 4) as u8;
        Color32::from_rgb(mean(a.r(), b.r(), c.r()), mean(a.g(), b.g(), c.g()), mean(a.b(), b.b(), c.b()))
    };
    let mut horizontal = Vec::with_capacity(nw * nh);
    for row in reduced.chunks(nw) {
        for x in 0..nw {
            horizontal.push(mix(row[x.saturating_sub(1)], row[x], row[(x + 1).min(nw - 1)]));
        }
    }
    for y in 0..nh {
        for x in 0..nw {
            reduced[y * nw + x] = mix(
                horizontal[y.saturating_sub(1) * nw + x],
                horizontal[y * nw + x],
                horizontal[(y + 1).min(nh - 1) * nw + x],
            );
        }
    }
    ColorImage::new([nw, nh], reduced)
}
impl Editor {
    pub(super) fn modal_backdrop(&mut self, ui: &Ui) -> bool {
        let ctx = &self.ctx;
        let r = ctx.content_rect();
        let bg = &mut self.backdrop;
        if self.modal == Dialog::None {
            if bg.active {
                *bg = Backdrop::default();
            }
            return true;
        }
        if !bg.active {
            bg.active = true;
            if self.error.is_some()
                || self.task.is_some()
                || matches!(self.modal, Dialog::Conflict | Dialog::Close)
                || !self.worker.page_drawn(self.page)
            {
                return true;
            }
            bg.size = r.size();
            bg.document = self.doc.id.clone();
            bg.revision = self.doc.project.revision;
            let (tx, rx) = mpsc::channel();
            bg.pending = Some(rx);
            let ui = ctx.clone();
            let step = (2.5 * ui.pixels_per_point()).round().clamp(2., 12.) as usize;
            // Render one clean frame before the modal. Never block interaction
            // waiting for a readback on a slow or unsupported adapter.
            ctx.request_screenshot(move |img| {
                if img.width() > 0
                    && img.height() > 0
                    && img.width().saturating_mul(img.height()) <= 20_000_000
                {
                    let _ = tx.send(soften(&img, step));
                    ui.request_repaint();
                }
            });
            ctx.request_repaint();
            return false;
        }
        if bg.size != r.size() || bg.document != self.doc.id || bg.revision != self.doc.project.revision {
            bg.pending = None;
            bg.texture = None;
            return true;
        }
        if let Some(rx) = &bg.pending
            && let Ok(img) = rx.try_recv()
        {
            bg.pending = None;
            bg.texture = Some(ctx.load_texture("arbor-backdrop", img, TextureOptions::LINEAR));
        }
        if let Some(tex) = &bg.texture {
            ui.painter().with_clip_rect(r).image(
                tex.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        true
    }
}
