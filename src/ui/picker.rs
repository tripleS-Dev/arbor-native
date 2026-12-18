//! The web worksheet uses HSV on sRGB channel values. Keep the same palette,
//! keyboard increments and HEX/RGB conversions across all editing surfaces.
use super::*;
const PRESETS: [&str; 6] = ["#126850", "#284975", "#754B92", "#9A4F3C", "#282E33", "#A78537"];

#[derive(Clone, Copy)]
struct Hsv {
    h: f32,
    s: f32,
    v: f32,
}
impl Hsv {
    fn from_color(c: Color32, previous_hue: f32) -> Self {
        let [r, g, b] = [c.r(), c.g(), c.b()].map(|v| f32::from(v) / 255.);
        let v = r.max(g).max(b);
        let d = v - r.min(g).min(b);
        let h = if d == 0. {
            previous_hue
        } else if v == r {
            60. * ((g - b) / d).rem_euclid(6.)
        } else if v == g {
            60. * ((b - r) / d + 2.)
        } else {
            60. * ((r - g) / d + 4.)
        };
        Self { h, s: if v == 0. { 0. } else { d / v }, v }
    }
    fn rgb(self) -> Color32 {
        let h = self.h.rem_euclid(360.) / 60.;
        let c = self.s * self.v;
        let x = c * (1. - (h.rem_euclid(2.) - 1.).abs());
        let raw = match h as u8 {
            0 => [c, x, 0.],
            1 => [x, c, 0.],
            2 => [0., c, x],
            3 => [0., x, c],
            4 => [x, 0., c],
            _ => [c, 0., x],
        };
        let [r, g, b] = raw.map(|k| ((k + self.v - c) * 255.).round() as u8);
        Color32::from_rgb(r, g, b)
    }
    fn full(h: f32) -> Color32 {
        Self { h, s: 1., v: 1. }.rgb()
    }
}

fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.trim();
    let clean = s.strip_prefix('#').unwrap_or(s);
    if !clean.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match clean.len() {
        3 => Color32::from_hex(&format!("#{}", clean.chars().flat_map(|c| [c, c]).collect::<String>())).ok(),
        6 => Color32::from_hex(&format!("#{clean}")).ok(),
        _ => None,
    }
}
#[derive(Clone)]
struct Picker {
    hsv: Hsv,
    expanded: bool,
    drafts: [Option<String>; 4],
    gradient: Option<(Color32, TextureHandle)>,
}
impl Picker {
    fn new(selected: Color32) -> Self {
        Self {
            hsv: Hsv::from_color(selected, 0.),
            expanded: false,
            drafts: Default::default(),
            gradient: None,
        }
    }
    fn set_rgb(&mut self, c: Color32) {
        self.hsv = Hsv::from_color(c, self.hsv.h);
        self.drafts = Default::default();
    }
    fn header(&mut self, ui: &mut Ui, caption: &str, inline: bool) -> bool {
        let c = colors();
        let show = inline || self.expanded;
        let (r, response) = ui.allocate_exact_size(
            vec2(ui.available_width(), 40.),
            if inline { Sense::hover() } else { Sense::click() },
        );
        let p = ui.painter();
        p.text(r.left_center(), Align2::LEFT_CENTER, caption, bold(13.), c.strong);
        let current = self.hsv.rgb();
        let right = r.right_center() - vec2(if inline { 0. } else { 21. }, 0.);
        p.text(right, Align2::RIGHT_CENTER, color(current), normal(12.6), c.muted);
        let chip = Rect::from_center_size(right - vec2(66., 0.), vec2(23., 23.));
        p.rect_filled(chip, 6, current);
        p.rect_stroke(chip, 6, (1., Color32::from_black_alpha(28)), StrokeKind::Inside);
        if !inline {
            ph::draw(
                p,
                r.right_center() - vec2(7.5, 0.),
                if show { ph::CHEVRON_UP } else { ph::CARET_DOWN },
                15.,
                c.muted,
            );
            response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, show, caption));
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.expanded = !self.expanded;
                return self.expanded;
            }
        }
        false
    }
    fn plane(&mut self, ui: &mut Ui) {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 144.), Sense::click_and_drag());
        if (resp.is_pointer_button_down_on() || resp.clicked() || resp.dragged())
            && let Some(pos) = resp.interact_pointer_pos()
        {
            resp.request_focus();
            self.hsv.s = ((pos.x - r.left()) / r.width()).clamp(0., 1.);
            self.hsv.v = ((r.bottom() - pos.y) / r.height()).clamp(0., 1.);
            self.drafts = Default::default();
        }
        if resp.has_focus() {
            let delta = if ui.input(|i| i.modifiers.shift) { 0.1 } else { 0.01 };
            let key = |k| ui.input_mut(|i| i.consume_key(i.modifiers, k));
            let h = &mut self.hsv;
            if key(Key::Home) {
                h.s = 0.;
            }
            if key(Key::End) {
                h.s = 1.;
            }
            if key(Key::ArrowLeft) {
                h.s -= delta;
            }
            if key(Key::ArrowRight) {
                h.s += delta;
            }
            if key(Key::ArrowDown) {
                h.v -= delta;
            }
            if key(Key::ArrowUp) {
                h.v += delta;
            }
            h.s = h.s.clamp(0., 1.);
            h.v = h.v.clamp(0., 1.);
        }
        let tint = Hsv::full(self.hsv.h);
        if self.gradient.as_ref().is_none_or(|(c, _)| *c != tint) {
            // Regenerate a small texture only when the actual hue changes.
            let channels = [tint.r(), tint.g(), tint.b()];
            let mut pixels = Vec::with_capacity(256 * 145);
            for y in 0..145u32 {
                for x in 0..256u32 {
                    let [r, g, b] = channels.map(|c| {
                        let top = 255 * (255 - x) + x * u32::from(c);
                        ((top * (144 - y) + 18360) / 36720) as u8
                    });
                    pixels.push(Color32::from_rgb(r, g, b));
                }
            }
            self.gradient = Some((
                tint,
                ui.ctx().load_texture(
                    "arbor-hsv",
                    ColorImage::new([256, 145], pixels),
                    TextureOptions::LINEAR,
                ),
            ));
        }
        let texture = &self.gradient.as_ref().unwrap().1;
        Image::new((texture.id(), r.size())).corner_radius(12).paint_at(ui, r);
        let p = ui.painter();
        p.rect_stroke(r, 12, (1., Color32::from_black_alpha(23)), StrokeKind::Inside);
        let point = pos2(r.left() + r.width() * self.hsv.s, r.bottom() - r.height() * self.hsv.v);
        p.circle_filled(point + vec2(0., 1.), 10.8, Color32::from_black_alpha(65));
        p.circle(point, 8.3, self.hsv.rgb(), (2.9, Color32::WHITE));
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Slider, true, "채도와 밝기"));
        resp.on_hover_cursor(CursorIcon::Crosshair);
    }
    fn hue(&mut self, ui: &mut Ui) {
        let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
        let mid = outer.center().y;
        let r = Rect::from_min_max(pos2(outer.left() + 34., mid - 7.), pos2(outer.right(), mid + 7.));
        let resp = ui.interact(r.expand(5.), ui.scope_id().with("hue"), Sense::click_and_drag());
        if (resp.is_pointer_button_down_on() || resp.clicked() || resp.dragged())
            && let Some(pos) = resp.interact_pointer_pos()
        {
            resp.request_focus();
            self.hsv.h = ((pos.x - r.left()) / r.width() * 360.).round().clamp(0., 360.);
            self.drafts = Default::default();
        }
        if resp.has_focus() {
            let key = |k| ui.input_mut(|i| i.consume_key(i.modifiers, k));
            let delta = if ui.input(|i| i.modifiers.shift) { 10. } else { 1. };
            if key(Key::ArrowLeft) || key(Key::ArrowDown) {
                self.hsv.h = (self.hsv.h - delta).max(0.);
            }
            if key(Key::ArrowRight) || key(Key::ArrowUp) {
                self.hsv.h = (self.hsv.h + delta).min(360.);
            }
        }
        let key = Id::unique("arbor-hue-strip");
        let texture = ui.data(|d| d.get_temp::<TextureHandle>(key)).unwrap_or_else(|| {
            let pixels = (0..=360).map(|x| Hsv::full(x as f32)).collect();
            let tex = ui.ctx().load_texture("hue", ColorImage::new([361, 1], pixels), TextureOptions::LINEAR);
            ui.data_mut(|d| d.insert_temp(key, tex.clone()));
            tex
        });
        Image::new((texture.id(), r.size())).corner_radius(7).paint_at(ui, r);
        let p = ui.painter();
        p.text(outer.left_center(), Align2::LEFT_CENTER, "색조", normal(12.8), colors().strong);
        let point = pos2(r.left() + r.width() * self.hsv.h / 360., mid);
        p.circle_filled(point + vec2(0., 0.7), 15., Color32::from_black_alpha(50));
        p.circle(point, 12.7, Hsv::full(self.hsv.h), (3., Color32::WHITE));
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Slider, true, "색조"));
        resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    fn fields(&mut self, ui: &mut Ui) {
        let current = self.hsv.rgb();
        let mut next = None;
        let mut error = None;
        let sw = ui.available_width();
        let main = sw * 0.327;
        let mut channels = [current.r(), current.g(), current.b()];
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            for (n, name) in ["HEX", "R", "G", "B"].iter().enumerate() {
                let w = if n == 0 { main } else { (sw - main - 18.) / 3. };
                ui.allocate_ui_with_layout(vec2(w, 53.), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w);
                    ui.spacing_mut().item_spacing.y = 4.;
                    ui.label(muted(*name));
                    let fallback = if n == 0 { color(current) } else { channels[n - 1].to_string() };
                    let mut draft = self.drafts[n].clone().unwrap_or(fallback);
                    let id = ui.scope_id().with(("channel", n));
                    let r = ui.add(
                        TextEdit::singleline(&mut draft)
                            .id(id)
                            .char_limit(if n == 0 { 7 } else { 3 })
                            .align(Align2::CENTER_CENTER)
                            .frame(input_frame().inner_margin(Margin::symmetric(3, 9)))
                            .desired_width(w)
                            .font(normal(13.2)),
                    );
                    if r.gained_focus() {
                        let mut st = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(draft.chars().count()),
                        )));
                        st.store(ui.ctx(), id);
                    }
                    if r.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                        self.drafts[n] = None;
                        return;
                    }
                    if r.changed() {
                        self.drafts[n] = Some(draft.clone());
                    }
                    if self.drafts[n].is_none() {
                        return;
                    }
                    let parsed = if n == 0 {
                        parse_hex(&draft)
                    } else {
                        draft.parse::<u8>().ok().map(|v| {
                            channels[n - 1] = v;
                            Color32::from_rgb(channels[0], channels[1], channels[2])
                        })
                    };
                    if let Some(c) = parsed {
                        if r.lost_focus()
                            || (r.changed() && (n != 0 || draft.trim_start_matches('#').len() == 6))
                        {
                            next = Some(c);
                        }
                        if r.lost_focus() {
                            self.drafts[n] = None;
                        }
                    } else {
                        ui.painter().rect_stroke(r.rect, 6, (1., colors().danger), StrokeKind::Inside);
                        error = Some(if n == 0 {
                            "HEX 색상은 3자리 또는 6자리로 입력하세요."
                        } else {
                            "RGB 값은 0~255 사이로 입력하세요."
                        });
                    }
                });
            }
        });
        if let Some(c) = next {
            self.hsv = Hsv::from_color(c, self.hsv.h);
        }
        if let Some(e) = error {
            ui.colored_label(colors().danger, e);
        }
    }
    fn samples(&mut self, ui: &mut Ui, tones: bool) {
        let c = self.hsv.rgb();
        let colors = if tones {
            [
                (0.18, 0.98),
                (0.35, 0.94),
                (0.60, 0.88),
                (0.85, 0.78),
                (0.65, 0.52),
                (0.40, 0.30),
                (0., 1.),
                (0., 0.),
            ]
            .map(|(s, v)| Hsv { h: self.hsv.h, s, v }.rgb())
            .to_vec()
        } else {
            PRESETS.map(hex).to_vec()
        };
        let gap = if tones { 6. } else { (ui.available_width() - 6. * 22.) / 5. };
        let w = if tones { (ui.available_width() - 18.) / 4. } else { 22. };
        let mut choose = None;
        for row in colors.chunks(if tones { 4 } else { 6 }) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &v in row {
                    let (r, resp) =
                        ui.allocate_exact_size(vec2(w, if tones { 29. } else { 25. }), Sense::click());
                    let p = ui.painter();
                    if tones {
                        p.rect_filled(r, 7, v);
                        p.rect_stroke(
                            r,
                            7,
                            (
                                1.,
                                if resp.hovered() {
                                    super::colors().green
                                } else {
                                    Color32::from_black_alpha(42)
                                },
                            ),
                            StrokeKind::Inside,
                        );
                    } else {
                        p.circle_filled(r.center(), 11., v);
                        if v == c || resp.hovered() {
                            p.circle_stroke(r.center(), 13.4, (1.25, v));
                        }
                    }
                    if v == c {
                        ph::draw(
                            p,
                            r.center(),
                            ph::CHECK,
                            15.,
                            if v.r().max(v.g()).max(v.b()) > 168 { Color32::BLACK } else { Color32::WHITE },
                        );
                    }
                    resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, v == c, color(v)));
                    if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(color(v)).clicked() {
                        choose = Some(v);
                    }
                }
            });
        }
        if let Some(v) = choose {
            self.set_rgb(v);
        }
    }
}
pub(super) fn picker(
    ui: &mut Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    selected: &str,
    inline: bool,
) -> Option<String> {
    ui.push_id(key, |ui| {
        ui.spacing_mut().item_spacing.y = 6.;
        let id = ui.scope_id().with("picker");
        let current = parse_hex(selected).unwrap_or(Color32::BLACK);
        let mut state = ui.data(|d| d.get_temp::<Picker>(id)).unwrap_or_else(|| Picker::new(current));
        if current != state.hsv.rgb() {
            state.set_rgb(current);
        }
        let top = ui.cursor().min;
        let opened = state.header(ui, label, inline);
        if inline || state.expanded {
            ui.add_space(4.);
            Frame::new().inner_margin(Margin::symmetric(3, 0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                state.plane(ui);
                ui.add_space(1.);
                ui.label(muted("좌우로 채도, 위아래로 밝기를 조절해요."));
                state.hue(ui);
                state.fields(ui);
                ui.add_space(1.);
                state.samples(ui, true);
                ui.add_space(5.);
            });
        }
        state.samples(ui, false);
        if opened {
            ui.scroll_to_rect(Rect::from_min_max(top, ui.min_rect().max), Some(Align::Center));
        }
        let next = state.hsv.rgb();
        ui.data_mut(|d| d.insert_temp(id, state));
        (next != current).then(|| color(next))
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn srgb_roundtrip_and_hex_shorthand() {
        assert_eq!(color(parse_hex("aB3").unwrap()), "#AABB33");
        assert_eq!(color(parse_hex("#4c01c0").unwrap()), "#4C01C0");
        for bad in ["0", "##ABC", "#FFFQ22", "#112233FF", "-1", "한글"] {
            assert!(parse_hex(bad).is_none());
        }
        for r in (0..=255).step_by(13) {
            for g in (0..=255).step_by(17) {
                for b in (0..=255).step_by(11) {
                    let c = Color32::from_rgb(r, g, b);
                    assert_eq!(Hsv::from_color(c, 315.).rgb(), c);
                }
            }
        }
        assert_eq!(Hsv::from_color(Color32::WHITE, 245.).h, 245.);
    }
}
