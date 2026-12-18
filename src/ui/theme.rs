//! Same light/dark palette and density as the local ARBOR editor.
use super::glyph as ph;
use eframe::egui::{self, *};
pub struct Palette {
    pub surface: Color32,
    pub raised: Color32,
    pub control: Color32,
    pub sidebar: Color32,
    pub soft: Color32,
    pub desk: Color32,
    pub preview: Color32,
    pub line: Color32,
    pub stroke: Color32,
    pub hot: Color32,
    pub track: Color32,
    pub ink: Color32,
    pub dark: Color32,
    pub strong: Color32,
    pub muted: Color32,
    pub placeholder: Color32,
    pub hover: Color32,
    pub green: Color32,
    pub primary: Color32,
    pub primary_hover: Color32,
    pub on_primary: Color32,
    pub accent: Color32,
    pub success: Color32,
    pub tint: Color32,
    pub tint_hover: Color32,
    pub focus: Color32,
    pub warning: Color32,
    pub warning_bg: Color32,
    pub danger: Color32,
}
const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
static DAY: Palette = Palette {
    surface: rgb(0xffffff),
    raised: rgb(0xffffff),
    control: rgb(0xffffff),
    sidebar: rgb(0xfbfcfc),
    soft: rgb(0xf5f7f7),
    desk: rgb(0xeef1f3),
    preview: rgb(0xe5e9ea),
    line: rgb(0xe2e6e8),
    stroke: rgb(0xd9dfe0),
    hot: rgb(0xa6bfb6),
    track: rgb(0xcdd4d4),
    ink: rgb(0x24322f),
    dark: rgb(0x18241f),
    strong: rgb(0x394441),
    muted: rgb(0x73807f),
    placeholder: rgb(0x899591),
    hover: rgb(0xf1f4f4),
    green: rgb(0x116b52),
    primary: rgb(0x116b52),
    primary_hover: rgb(0x0a5944),
    on_primary: rgb(0xffffff),
    accent: rgb(0x164d3a),
    success: rgb(0x558673),
    tint: rgb(0xeaf5f0),
    tint_hover: rgb(0xd6eee4),
    focus: rgb(0x308b70),
    warning: rgb(0x975127),
    warning_bg: rgb(0xffefdb),
    danger: rgb(0xb84536),
};
static NIGHT: Palette = Palette {
    surface: rgb(0x1b2224),
    raised: rgb(0x232c2e),
    control: rgb(0x151c1e),
    sidebar: rgb(0x171e20),
    soft: rgb(0x283133),
    desk: rgb(0x101517),
    preview: rgb(0x0d1113),
    line: rgb(0x303b3d),
    stroke: rgb(0x404e50),
    hot: rgb(0x61877b),
    track: rgb(0x475456),
    ink: rgb(0xe1eae8),
    dark: rgb(0xf3f8f6),
    strong: rgb(0xcbd6d4),
    muted: rgb(0xa3b4b2),
    placeholder: rgb(0x91a4a1),
    hover: rgb(0x303b3d),
    green: rgb(0x77daba),
    primary: rgb(0x68d4af),
    primary_hover: rgb(0x8ee3c8),
    on_primary: rgb(0x0a3025),
    accent: rgb(0xa0e8cf),
    success: rgb(0x79c8ac),
    tint: rgb(0x203f37),
    tint_hover: rgb(0x295347),
    focus: rgb(0x67cfad),
    warning: rgb(0xffbc95),
    warning_bg: rgb(0x482e25),
    danger: rgb(0xffa29b),
};
thread_local! { static NIGHT_MODE:std::cell::Cell<bool>=const{std::cell::Cell::new(false)}; }
pub fn colors() -> &'static Palette {
    if NIGHT_MODE.get() { &NIGHT } else { &DAY }
}
pub fn setup(ctx: &Context, dark: bool) {
    let mut fonts = FontDefinitions::default();
    for (k, b) in [
        ("ui", include_bytes!("../../assets/ui/Pretendard-Regular.ttf").as_slice()),
        ("bold", include_bytes!("../../assets/ui/Pretendard-SemiBold.ttf").as_slice()),
    ] {
        fonts.font_data.insert(k.into(), FontData::from_static(b).into());
    }
    fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "ui".into());
    fonts.families.get_mut(&FontFamily::Monospace).unwrap().push("ui".into());
    let mut strong = fonts.families[&FontFamily::Proportional].clone();
    strong.insert(0, "bold".into());
    fonts.families.insert(FontFamily::Name("bold".into()), strong);
    super::rich::install(ctx, &mut fonts);
    ctx.set_fonts(fonts);
    apply_theme(ctx, dark);
}
pub fn apply_theme(ctx: &Context, dark: bool) {
    NIGHT_MODE.set(dark);
    let theme = if dark { Theme::Dark } else { Theme::Light };
    ctx.set_theme(theme);
    // The native title bar otherwise follows Windows independently of the editor.
    let window_theme = if dark { SystemTheme::Dark } else { SystemTheme::Light };
    ctx.send_viewport_cmd(ViewportCommand::SetTheme(window_theme));
    ctx.style_mut_of(theme, |s| {
        s.visuals = if dark { Visuals::dark() } else { Visuals::light() };
        s.text_styles.insert(TextStyle::Body, normal(13.3));
        s.text_styles.insert(TextStyle::Button, normal(13.));
        s.text_styles.insert(TextStyle::Small, normal(12.));
        s.text_styles.insert(TextStyle::Heading, bold(20.));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(13.));
        s.spacing.item_spacing = vec2(6., 7.);
        s.spacing.scroll.fade.strength = 0.;
        s.spacing.button_padding = vec2(9., 5.);
        s.spacing.interact_size = vec2(23., 22.);
        s.spacing.window_margin = Margin::same(18);
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.slider_width = 128.;
        s.spacing.icon_width = 16.;
        s.spacing.icon_width_inner = 10.;
        s.spacing.icon_spacing = 6.;
        s.animation_time = 0.1;
        let v = &mut s.visuals;
        v.override_text_color = Some(colors().ink);
        v.weak_text_color = Some(colors().muted);
        v.panel_fill = colors().surface;
        v.window_fill = colors().raised;
        v.faint_bg_color = colors().soft;
        v.extreme_bg_color = colors().control;
        v.window_corner_radius = 12.into();
        v.menu_corner_radius = 8.into();
        v.window_stroke = Stroke::new(1., colors().stroke);
        v.text_edit_bg_color = Some(colors().control);
        v.selection.bg_fill = colors().tint_hover;
        v.selection.stroke = Stroke::new(1., colors().accent);
        v.hyperlink_color = colors().green;
        v.interact_cursor = Some(CursorIcon::PointingHand);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1., colors().stroke);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1., colors().strong);
        v.widgets.inactive.weak_bg_fill = colors().control;
        v.widgets.inactive.bg_fill = colors().soft;
        v.widgets.inactive.bg_stroke = Stroke::new(1., colors().stroke);
        v.widgets.inactive.fg_stroke = Stroke::new(1.2, colors().strong);
        v.widgets.hovered.weak_bg_fill = colors().soft;
        v.widgets.hovered.bg_fill = colors().tint;
        v.widgets.hovered.bg_stroke = Stroke::new(1., colors().hot);
        v.widgets.hovered.fg_stroke = Stroke::new(1.3, colors().green);
        v.widgets.active.bg_fill = colors().tint;
        v.widgets.active.weak_bg_fill = colors().tint;
        v.widgets.active.fg_stroke = Stroke::new(1.5, colors().green);
        v.widgets.active.bg_stroke = Stroke::new(1., colors().green);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = 6.into();
            w.expansion = 0.;
        }
    });
}
pub fn normal(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn strong(s: impl Into<String>, size: f32) -> RichText {
    RichText::new(s).font(bold(size)).color(colors().ink)
}
pub fn muted(s: impl Into<String>) -> RichText {
    RichText::new(s).size(12.5).color(colors().muted)
}
pub fn hex(s: &str) -> Color32 {
    Color32::from_hex(s).unwrap_or(colors().green)
}
pub fn color(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}
pub fn input_frame() -> Frame {
    Frame::new()
        .fill(colors().control)
        .corner_radius(7)
        .stroke(Stroke::new(1., colors().stroke))
        .inner_margin(Margin::symmetric(10, 10))
}
pub fn field(
    ui: &mut Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    s: &mut String,
    hint: &str,
    max: usize,
) -> Response {
    super::field::tracked_input(ui, ui.make_persistent_id(key), s, |s| {
        TextEdit::singleline(s)
            .hint_text(hint.to_owned())
            .char_limit(max)
            .frame(input_frame())
            .desired_width(f32::INFINITY)
            .font(normal(13.))
    })
}
pub fn rule(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1., colors().line));
}
pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(5.);
    ui.label(strong(title, 14.5));
    ui.add_space(1.);
}
pub fn label(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).font(bold(12.5)).color(colors().strong));
}
pub fn small_tag(ui: &mut Ui, s: &str, fg: Color32, bg: Color32) {
    Frame::new().fill(bg).corner_radius(5).inner_margin(Margin::symmetric(7, 3)).show(ui, |ui| {
        ui.label(RichText::new(s).font(bold(11.8)).color(fg));
    });
}
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Bare,
    Border,
    Accent,
    On,
    Warn,
}
pub fn button(ui: &mut Ui, glyph: &str, label: &str, w: f32, h: f32, kind: Kind) -> Response {
    let enabled = ui.is_enabled();
    let icon_size = if h < 29. { 14. } else { 17. };
    let font = if kind == Kind::Accent {
        bold(13.8)
    } else if h < 29. {
        normal(12.)
    } else {
        normal(13.2)
    };
    let text = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), colors().ink);
    let tw = text.size().x;
    let gap = if !glyph.is_empty() && !label.is_empty() { 5.5 } else { 0. };
    let iw = if glyph.is_empty() { 0. } else { icon_size };
    let width = if w <= 0. { (tw + iw + gap + 18.).ceil().max(h) } else { w };
    let (r, response) = ui.allocate_exact_size(vec2(width, h), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let over = (response.hovered() || response.has_focus()) && enabled;
    let down = response.is_pointer_button_down_on();
    let (mut fg, mut bg, border) = match kind {
        Kind::Accent => {
            (colors().on_primary, if over { colors().primary_hover } else { colors().primary }, None)
        }
        Kind::On => (colors().green, if down { colors().tint_hover } else { colors().tint }, None),
        Kind::Border => (
            if over { colors().green } else { colors().strong },
            if over { colors().hover } else { colors().control },
            Some(if over { colors().placeholder } else { colors().stroke }),
        ),
        Kind::Warn => (colors().danger, if over { colors().warning_bg } else { Color32::TRANSPARENT }, None),
        Kind::Bare => (
            if over { colors().ink } else { colors().strong },
            if over { colors().hover } else { Color32::TRANSPARENT },
            None,
        ),
    };
    if !enabled && kind != Kind::Accent {
        fg = colors().placeholder;
        bg = Color32::TRANSPARENT;
    } else if down && kind != Kind::Accent {
        bg = colors().desk;
    }
    if ui.is_rect_visible(r) {
        let painter = ui.painter_at(r.expand(0.5));
        painter.rect_filled(r, 6, bg);
        if let Some(b) = border {
            painter.rect_stroke(r, 6, Stroke::new(1., b), StrokeKind::Inside);
        }
        if response.has_focus() {
            painter.rect_stroke(r, 6, (1., colors().green), StrokeKind::Inside);
        }
        let x = r.center().x - (tw + gap + iw) * 0.5;
        if iw > 0. {
            ph::draw(&painter, pos2(x + iw * 0.5, r.center().y), glyph, icon_size, fg);
        }
        if !label.is_empty() {
            painter.text(pos2(x + iw + gap, r.center().y), Align2::LEFT_CENTER, label, font, fg);
        }
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}
pub const CMD: &str = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };

pub fn keys(s: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(target_os = "macos") && s.contains("Ctrl") { s.replace("Ctrl", CMD).into() } else { s.into() }
}

pub fn tool(ui: &mut Ui, glyph: &str, tip: &str, active: bool) -> Response {
    let tip = keys(tip);
    let resp = button(ui, glyph, "", 30., 30., if active { Kind::On } else { Kind::Bare });
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tip.as_ref()));
    resp.on_hover_text(tip.as_ref())
}
pub fn primary(ui: &mut Ui, g: &str, s: &str) -> Response {
    button(ui, g, s, 0., 34., Kind::Accent)
}
pub fn secondary(ui: &mut Ui, g: &str, s: &str) -> Response {
    button(ui, g, s, 0., 32., Kind::Border)
}
pub fn plain(ui: &mut Ui, g: &str, s: &str) -> Response {
    button(ui, g, s, 0., 30., Kind::Bare)
}
pub fn menu_row(ui: &mut Ui, glyph: &str, title: &str, shortcut: &str) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width().max(190.), 32.), Sense::click());
    res.widget_info(|| WidgetInfo::labeled(egui::Role::MenuItem, ui.is_enabled(), title));
    if res.hovered() || res.has_focus() {
        ui.painter().rect_filled(r, 5, colors().tint);
    }
    ph::draw(ui.painter(), r.left_center() + vec2(15., 0.), glyph, 17., colors().muted);
    ui.painter().text(
        r.left_center() + vec2(33., 0.),
        Align2::LEFT_CENTER,
        title,
        normal(13.8),
        colors().ink,
    );
    ui.painter().text(
        r.right_center() - vec2(9., 0.),
        Align2::RIGHT_CENTER,
        keys(shortcut),
        normal(12.),
        colors().muted,
    );
    let clicked = res.on_hover_cursor(CursorIcon::PointingHand).clicked();
    if clicked {
        ui.close();
    }
    clicked
}
pub fn segmented(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut usize,
    items: &[&str],
) -> bool {
    let old = *value;
    ui.push_id(id, |ui| {
        Frame::new().fill(colors().soft).corner_radius(8).inner_margin(3).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                let w = (ui.available_width() - 2. * (items.len() - 1) as f32) / items.len() as f32;
                for (i, title) in items.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 28.), Sense::click());
                    let active = *value == i;
                    resp.widget_info(|| WidgetInfo::selected(egui::Role::Tab, true, active, *title));
                    if active {
                        ui.painter().rect_filled(r.translate(vec2(0., 1.)), 6, Color32::from_black_alpha(18));
                        ui.painter().rect_filled(r, 6, colors().surface);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, 6, Color32::from_white_alpha(115));
                    }
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        *title,
                        bold(13.4),
                        if active { colors().accent } else { colors().muted },
                    );
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        *value = i;
                    }
                }
            });
        });
    });
    old != *value
}
pub fn dialog_title(ui: &mut Ui, title: &str, icon: &str) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        let _ = icon;
        ui.label(strong(title, 19.));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            close = tool(ui, ph::X, "닫기  Esc", false).clicked();
        });
    });
    ui.add_space(10.);
    close
}
pub fn fit_title(p: &Painter, s: &str, width: f32, f: FontId) -> String {
    if p.layout_no_wrap(s.to_owned(), f.clone(), colors().ink).size().x <= width {
        return s.to_owned();
    }
    let chars: Vec<_> = s.char_indices().map(|(i, _)| i).collect();
    let n = chars.partition_point(|&i| {
        p.layout_no_wrap(format!("{}…", &s[..i]), f.clone(), colors().ink).size().x <= width
    });
    format!("{}…", &s[..chars.get(n.saturating_sub(1)).copied().unwrap_or(0)])
}

pub fn toggle(ui: &mut Ui, caption: &str, value: &mut bool) -> bool {
    let c = colors();
    let w = ui.available_width();
    let (r, mut resp) = ui.allocate_exact_size(vec2(w, 31.), Sense::click());
    let active = ui.is_enabled();
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    resp.widget_info(|| WidgetInfo::selected(egui::Role::Switch, active, *value, caption));
    let p = ui.painter();
    p.text(
        r.left_center(),
        Align2::LEFT_CENTER,
        caption,
        normal(13.),
        if active { c.strong } else { c.placeholder },
    );
    let track = Rect::from_center_size(r.right_center() - vec2(16.5, 0.), vec2(33., 19.));
    p.rect_filled(track, 10, if *value { c.primary } else { c.track });
    p.circle_filled(track.center() + vec2(if *value { 7. } else { -7. }, 0.), 7.45, Color32::WHITE);
    if resp.hovered() || resp.has_focus() {
        p.rect_stroke(track.expand(2.), 11, (1., c.hot), StrokeKind::Outside);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).changed()
}
pub fn symbol(ui: &mut Ui, glyph: &str, size: f32, fg: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ph::draw(ui.painter(), r.center(), glyph, size, fg);
}
pub fn link(ui: &mut Ui, caption: &str, size: f32, fg: Color32) -> Response {
    let (w, h) = (ui.painter().layout_no_wrap(caption.to_string(), normal(size), fg).size().x, 22.);
    let (rect, resp) = ui.allocate_exact_size(vec2(w.round() + 1., h), Sense::click());
    let fg = if resp.hovered() { colors().green } else { fg };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, caption, normal(size), fg);
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), caption));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn drop_control(ui: &mut Ui, caption: &str, w: f32, h: f32) -> Response {
    let c = colors();
    let (r, response) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, 6, c.control);
    p.rect_stroke(
        r,
        6,
        (1., if response.hovered() || response.has_focus() { c.hot } else { c.stroke }),
        StrokeKind::Inside,
    );
    p.text(r.left_center() + vec2(11., 0.), Align2::LEFT_CENTER, caption, normal(13.), c.ink);
    ph::draw(p, r.right_center() - vec2(17., 0.), ph::CARET_DOWN, 14., c.muted);
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, caption));
    response.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn single_line_title_limit(p: &arbor_native::model::Project) -> usize {
    p.template
        .as_ref()
        .and_then(|t| t["fields"].as_array()?.iter().find(|v| v["key"] == "title")?["max_length"].as_u64())
        .unwrap_or(55) as usize
}

pub fn select_option(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    selected: &mut String,
    items: &[(&str, &str)],
    height: f32,
) -> bool {
    let before = selected.clone();
    let w = ui.available_width();
    let caption = items.iter().find(|(key, _)| *key == selected.as_str()).map_or("선택", |v| v.1);
    let name = fit_title(ui.painter(), caption, w - 36., normal(13.));
    let r = drop_control(ui, &name, w, height);
    Popup::menu(&r).id(Id::unique(("options", id))).width(w.max(135.)).show(|ui| {
        ui.set_width((w - 13.).max(122.));
        ui.spacing_mut().item_spacing.y = 1.;
        ScrollArea::vertical().max_height(304.).show(ui, |ui| {
            for &(key, label) in items {
                let text = fit_title(ui.painter(), label, ui.available_width() - 24., normal(13.));
                if ui.selectable_label(selected == key, text).on_hover_text(label).clicked() {
                    *selected = key.into();
                    ui.close();
                }
            }
        });
    });
    before != *selected
}
