//! Editing projection. A formula or embedded image is one selectable character
//! in the widget only. The document, history and clipboard always retain ARBOR text.
use super::*;
use arbor_native::{boxes, render};
use egui::epaint::text::{GlyphBitmap, GlyphRasterizer, RasterizedGlyph};
use egui::text::LayoutJob;
use std::collections::HashMap;
use typst::utils::Scalar;
const FIRST: u32 = 0xf0000;
const MAX_INLINE: usize = 160;

pub(super) fn install(ctx: &egui::Context, fonts: &mut FontDefinitions) {
    let family = FontFamily::Name("arbor-objects".into());
    fonts.families.insert(family.clone(), vec!["ui".into()]);
    ctx.add_glyph_rasterizer(
        GlyphRasterizer::new("arbor::inline", move |request| {
            if *request.family != family {
                return None;
            }
            Some(RasterizedGlyph {
                bitmap: GlyphBitmap {
                    image: ColorImage::filled([1, 1], Color32::TRANSPARENT),
                    offset_px: Vec2::ZERO,
                    is_color: false,
                },
                advance_px: request.font_size_px * 8.,
            })
        })
        .with_priority(egui::FontPriority::Highest),
    );
}
pub(super) fn math_image(expr: &str) -> Result<ColorImage> {
    let doc = render::math::preview(expr)?;
    let page = doc.pages().first().context("수식을 표시할 수 없습니다.")?;
    let (w, h) = (page.frame.width().to_pt(), page.frame.height().to_pt());
    ensure!(w > 0. && h > 0. && w < 10000. && h < 5000., "수식 크기를 확인하세요.");
    let factor = 2.5_f64.min(1740. / w).min(495. / h);
    let pix = typst_render::render(
        page,
        &typst_render::RenderOptions { pixel_per_pt: Scalar::new(factor), ..Default::default() },
    );
    Ok(ColorImage::from_rgba_premultiplied([pix.width() as usize, pix.height() as usize], pix.data()))
}
#[derive(Clone)]
pub(super) struct MathSprite {
    pub texture: Option<TextureHandle>,
    pub text: String,
}
#[derive(Default)]
pub(super) struct MathCache {
    map: HashMap<String, MathSprite>,
    bytes: usize,
}
impl MathCache {
    pub fn get(&mut self, ctx: &egui::Context, expr: &str) -> MathSprite {
        let key = expr.to_owned();
        if let Some(t) = self.map.get(&key) {
            return t.clone();
        }
        if self.map.len() >= 500 || self.bytes > 32 * 1024 * 1024 {
            self.map.clear();
            self.bytes = 0;
        }
        let data = std::panic::catch_unwind(|| math_image(expr)).ok().and_then(Result::ok);
        let texture = data.map(|img| ctx.load_texture("math-token", img, TextureOptions::LINEAR));
        self.bytes += texture.as_ref().map_or(0, TextureHandle::byte_size);
        let value = MathSprite { texture, text: expr.into() };
        self.map.insert(key, value.clone());
        value
    }
}
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Math(usize),
    Picture,
}
#[derive(Clone, Debug)]
struct Token {
    kind: Kind,
    raw: String,
    caption: String,
    start: usize,
    end: usize,
}
struct Projection {
    value: String,
    tokens: Vec<Token>,
}
fn token_index(c: char) -> Option<usize> {
    (c as u32).checked_sub(FIRST).map(|k| k as usize).filter(|k| *k < MAX_INLINE)
}
fn contains_objects(s: &str) -> bool {
    s.chars().any(|c| token_index(c).is_some())
}
impl Projection {
    fn new(text: &str, code: bool) -> Self {
        let literal = || Self { value: text.into(), tokens: Vec::new() };
        if code || contains_objects(text) {
            return literal();
        }
        let mut ranges = boxes::equations(text)
            .into_iter()
            .enumerate()
            .map(|(n, s)| (s.bytes, Kind::Math(n), text[s.inner].to_owned()))
            .collect::<Vec<_>>();
        for m in media::MARKDOWN.captures_iter(text) {
            let (label, _) = media::Placement::parse(&m[1]);
            ranges.push((
                m.get(0).unwrap().range(),
                Kind::Picture,
                if label.is_empty() { "그림".to_owned() } else { label.to_owned() },
            ));
        }
        if ranges.is_empty() || ranges.len() > MAX_INLINE {
            return literal();
        }
        ranges.sort_by_key(|x| x.0.start);
        let mut pos = 0;
        let mut logical = 0;
        let mut value = String::new();
        let mut tokens = vec![];
        for (span, kind, caption) in ranges {
            if span.start < pos {
                continue;
            }
            let prefix = &text[pos..span.start];
            value.push_str(prefix);
            logical += prefix.chars().count();
            let raw = &text[span.clone()];
            let start = logical;
            logical += raw.chars().count();
            value.push(char::from_u32(FIRST + tokens.len() as u32).unwrap());
            tokens.push(Token { kind, raw: raw.to_owned(), caption, start, end: logical });
            pos = span.end;
        }
        value.push_str(&text[pos..]);
        Self { value, tokens }
    }
    fn raw(&self, value: &str) -> String {
        if self.tokens.is_empty() {
            return value.to_owned();
        }
        let mut out = String::with_capacity(value.len());
        for ch in value.chars() {
            if let Some(t) = token_index(ch).and_then(|i| self.tokens.get(i)) {
                out.push_str(&t.raw);
            } else {
                out.push(ch);
            }
        }
        out
    }
    fn source(&self, val: &str, index: usize) -> usize {
        val.chars()
            .take(index)
            .map(|c| token_index(c).and_then(|i| self.tokens.get(i)).map_or(1, |t| t.end - t.start))
            .sum()
    }
    fn caret(&self, index: usize, end: bool) -> usize {
        let mut hidden = 0;
        for token in &self.tokens {
            if index <= token.start {
                break;
            }
            if index < token.end {
                return token.start - hidden + usize::from(end);
            }
            hidden += token.end - token.start - 1;
        }
        index.saturating_sub(hidden)
    }
}
pub(super) fn view_range(text: &str, r: Range<usize>, code: bool) -> Range<usize> {
    let p = Projection::new(text, code);
    p.caret(r.start, false)..p.caret(r.end, !r.is_empty())
}

struct Item {
    sprite: MathSprite,
    size: Vec2,
    image: bool,
}
fn layout(ui: &Ui, text: &str, w: f32, objects: &[Item], code: bool) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = w;
    let normal = TextFormat {
        font_id: if code { FontId::monospace(13.3) } else { normal(14.) },
        color: colors().ink,
        line_height: Some(24.),
        valign: Align::Center,
        ..Default::default()
    };
    let mut last = 0;
    for (offset, ch) in text.char_indices() {
        let Some(t) = token_index(ch).and_then(|idx| objects.get(idx)) else {
            continue;
        };
        if offset > last {
            job.append(&text[last..offset], 0., normal.clone());
        }
        let end = offset + ch.len_utf8();
        let format = TextFormat {
            font_id: FontId::new((t.size.x.min(w) / 8.).max(1.), FontFamily::Name("arbor-objects".into())),
            line_height: Some(t.size.y.max(24.)),
            color: Color32::TRANSPARENT,
            valign: Align::Center,
            ..Default::default()
        };
        job.append(&text[offset..end], 0., format);
        last = end;
    }
    if last < text.len() || job.sections.is_empty() {
        job.append(&text[last..], 0., normal);
    }
    ui.fonts_mut(|f| f.layout_job(job))
}
impl Editor {
    pub(super) fn body_editor(&mut self, ui: &mut Ui, h: f32) {
        let Some(i) = self.selected else {
            return;
        };
        let wide = self.inline;
        let id = self.body_id();
        let code = self.code_view;
        let max_width = ui.available_width().max(80.);
        let before = self.doc.project.regions[i].text.clone();
        let projection = Projection::new(&before, code);
        let mut value = projection.value.clone();
        let mut objects = vec![];
        for t in &projection.tokens {
            let (sprite, image) = match t.kind {
                Kind::Math(_) => (self.math_cache.get(&self.ctx, &t.caption), false),
                Kind::Picture => (MathSprite { texture: None, text: t.caption.clone() }, true),
            };
            let size = if let Some(tex) = &sprite.texture {
                let dim = tex.resolution_vec2();
                let scale = (if wide { 0.447_f32 } else { 0.393_f32 })
                    .min((max_width - 12.) / dim.x)
                    .min(96. / dim.y);
                dim * scale + vec2(4., 4.)
            } else {
                vec2(
                    (sprite.text.chars().count() as f32 * 12. + if image { 29. } else { 10. })
                        .min(max_width - 4.),
                    23.,
                )
            };
            objects.push(Item { sprite, size, image });
        }
        ScrollArea::vertical()
            .id_salt(("body", id))
            .max_height(h)
            .min_scrolled_height(h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // An unfocused TextEdit collapses programmatic selections while
                // loading its state, before the response is available.
                if self.focus_body {
                    self.focus_body = false;
                    ui.memory_mut(|m| m.request_focus(id));
                }
                let mut layouter =
                    |ui: &Ui, b: &dyn TextBuffer, w: f32| layout(ui, b.as_str(), w, &objects, code);
                let result = TextEdit::multiline(&mut value)
                    .id(id)
                    .desired_rows(3)
                    .min_size(vec2(24., h))
                    .font(normal(14.))
                    .char_limit(arbor_native::model::MAX_TEXT)
                    .hint_text("여기에 문항 내용을 입력하세요.")
                    .frame(Frame::NONE)
                    .margin(0)
                    .desired_width(f32::INFINITY)
                    .layouter(&mut layouter)
                    .show(ui);
                if !objects.is_empty() && ui.memory(|mem| mem.has_focus(id)) {
                    self.ctx.output_mut(|out| {
                        for command in &mut out.commands {
                            if let OutputCommand::CopyText(text) = command
                                && contains_objects(text)
                            {
                                *text = projection.raw(text);
                            }
                        }
                    });
                }
                let mut selection = None;
                if ui.memory(|mem| mem.has_focus(id))
                    && let Some(cur) = result.cursor_range
                {
                    let r = cur.as_sorted_char_range();
                    selection =
                        Some(projection.source(&value, r.start.0)..projection.source(&value, r.end.0));
                    self.cursor = selection.clone();
                }
                if result.response.changed() {
                    let raw = projection.raw(&value);
                    if raw.chars().count() > arbor_native::model::MAX_TEXT {
                        self.notify("문항은 최대 100,000자까지 입력할 수 있습니다.");
                        return;
                    }
                    let changed_tokens = Projection::new(&raw, code).value != value;
                    self.update("body", true, |p| p.regions[i].set_text(raw));
                    if changed_tokens && let Some(r) = selection {
                        self.set_cursor(r);
                    }
                }
                let c = colors();
                let p = ui.painter_at(result.text_clip_rect);
                let mut hit = None;
                for row in &result.galley.rows {
                    for g in &row.glyphs {
                        let Some(n) = token_index(g.chr).filter(|i| *i < objects.len()) else {
                            continue;
                        };
                        let item = &objects[n];
                        let pos = result.galley_pos + row.pos.to_vec2() + vec2(g.pos.x, row.size.y / 2.);
                        let r = Rect::from_center_size(
                            pos + vec2(g.advance_width * 0.5, 0.),
                            vec2(g.advance_width, item.size.y),
                        );
                        let over = result.response.hovered()
                            && ui.input(|s| s.pointer.hover_pos()).is_some_and(|pos| r.contains(pos));
                        if over {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            hit = Some(n);
                        }
                        let invalid = item.sprite.texture.is_none() && !item.image;
                        p.rect_filled(
                            r.shrink(0.5),
                            4,
                            if invalid {
                                c.warning_bg
                            } else if over {
                                c.tint_hover
                            } else {
                                c.tint
                            },
                        );
                        if let Some(tex) = &item.sprite.texture {
                            p.image(
                                tex.id(),
                                r.shrink(2.),
                                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                c.accent,
                            );
                        } else {
                            if item.image {
                                ph::draw(&p, r.left_center() + vec2(10., 0.), ph::IMAGE, 14., c.green);
                            }
                            let label = fit_title(
                                &p,
                                &item.sprite.text,
                                r.width() - if item.image { 24. } else { 6. },
                                normal(12.5),
                            );
                            p.text(
                                r.left_center() + vec2(if item.image { 20. } else { 4. }, 0.),
                                Align2::LEFT_CENTER,
                                label,
                                normal(12.5),
                                if invalid { c.danger } else { c.green },
                            );
                        }
                    }
                }
                if let Some(n) = hit {
                    let token = &projection.tokens[n];
                    if result.response.clicked() {
                        self.set_cursor(token.start..token.end);
                        match token.kind {
                            Kind::Math(index) => self.open_equation(Some(index)),
                            Kind::Picture => self.act(|s| s.open_figure(None)),
                        }
                    }
                    result.response.response.clone().on_hover_text(if token.kind == Kind::Picture {
                        "그림 편집 및 배치".into()
                    } else {
                        format!("수식 수정 · {}", token.caption)
                    });
                }
            });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projection_roundtrip() {
        let source = "한글🎋 $x^2$ ![그림](figure_1.png)\n$$x+y$$ 끝";
        let p = Projection::new(source, false);
        assert_eq!(p.tokens.len(), 3);
        assert_eq!(p.raw(&p.value), source);
        for pos in 0..=p.value.chars().count() {
            assert_eq!(p.caret(p.source(&p.value, pos), false), pos);
        }
        let other = p.value.replacen("한글", "문제", 1);
        assert_eq!(p.raw(&other), source.replacen("한글", "문제", 1));
        let reserved = format!("{}{}", char::from_u32(FIRST).unwrap(), source);
        let safe = Projection::new(&reserved, false);
        assert!(safe.tokens.is_empty());
        assert_eq!(safe.raw(&safe.value), reserved);
    }
}
