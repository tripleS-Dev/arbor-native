use super::{
    layout::{Slot, WIDTH, X, Y},
    math,
    world::{Files, font, text},
};
use crate::{
    boxes::{equations, slice},
    media::{self, Assets, Graphic},
    model::{Project, Region, Style},
};
use anyhow::{Context, Result, ensure};
use regex::Regex;
use std::{fmt::Write, sync::LazyLock};
use typst::{foundations::Bytes, layout::Frame};

pub const FIT: &str = r#"
#let fitted(limit, body) = context {
  let w = measure(body, width: 3000pt).width
  if w > limit {
    let r = limit / w * 100%
    scale(x: r, y: r, reflow: true, body)
  } else { body }
}
#let math-row(body) = layout(area => {
  let w = measure(body, width: 3000pt).width
  let spare = calc.max(0pt, area.width - w - 0.48pt)
  let inset = calc.min(area.width * 0.2, spare)
  block(width: 100%, inset: (right: inset), align(center, fitted(area.width - 0.48pt, body)))
})
#let answer-grid(gap, row-gap: 0.6em, compact: none, ..values) = layout(area => {
  // Measure each label and answer together, at the final font size.
  let entries = values.pos()
  let items = entries.map(it => it.at(0) + it.at(1))
  let natural = items.map(it => measure(it, width: 3000pt))
  let widest = calc.max(..natural.map(size => size.width))
  // Match the web grid's allowance for radicals and italic overhang.
  let reserve = 0.15 * text.size
  let limit = area.width
  let target = if compact == none { limit } else {
    calc.min(limit, calc.max(compact, 5 * (widest + reserve) + 4 * gap))
  }
  // A fraction can wrap away from its label even when the natural width
  // rounds to the track width. Verify the constrained layout as well.
  let count = (5, 3, 2, 1).find(n => {
    let track = (target - gap * (n - 1)) / n
    n == 1 or (widest + reserve <= track and items.enumerate().all(pair =>
      measure(pair.at(1), width: track).height <= natural.at(pair.at(0)).height + 0.01pt))
  })
  if count == 1 {
    items = entries.map(it => {
      let indent = measure(it.at(0)).width
      let room = calc.max(1pt, limit - indent - 0.48pt)
      // A single formula or figure fits beside its label. Long prose wraps
      // at the start of the answer text, leaving the label in the margin.
      set par(hanging-indent: indent)
      it.at(0) + if it.at(2) { fitted(room, it.at(1)) } else { it.at(1) }
    })
  }
  // Inline boxes share the baseline of the row, including a mix of tall
  // fractions and short answers. The last row uses the same column starts.
  let track = (target - gap * (count - 1)) / count
  let rows = items.chunks(count).map(row => {
    let cells = row.map(it => box(width: track, it))
    block(width: target, align(left, cells.join(h(gap))))
  })
  stack(dir: ttb, spacing: row-gap, ..rows)
})
"#;
#[derive(Clone)]
pub struct Composed {
    pub frame: Frame,
    pub errors: Vec<String>,
}
struct Writer<'a> {
    files: Files,
    assets: &'a Assets,
    region: &'a Region,
    width: f64,
    size: f64,
    issues: Vec<String>,
    parts: Vec<Part>,
    isolate: bool,
    worksheet: bool,
    centered_math: bool,
    axis: bool,
    italic: bool,
}
struct Part {
    code: String,
    length: usize,
    display: bool,
    graphic: bool,
    align: &'static str,
}
mod legacy;
pub(crate) use legacy::restore_math_lines;
const TOKEN: u32 = 0xF0000;
static CHOICE_BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*(?:\n|<br\s*/?>)\s*").unwrap());
static PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:#{1,6}\s+)?(?:\*\*)?(?:문항\s*)?\d{1,3}(?:[.)．]|번\s+)(?:\*\*)?[ \t]*").unwrap()
});
static REFERENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[([^\]\n]{1,160})\][ \t]*").unwrap());
static HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:#{1,6}[ \t]+|(?:\*\*)?\d{1,3}(?:[.)．]|번)?[ \t]+)").unwrap());
static CONDITION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*\(([가나다라마바사아자차카타파하ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ])\)\s*\S").unwrap()
});
static BREAK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\s+\(([가나다라마바사아자차카타파하ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ])\)\s+").unwrap()
});
static TABLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\|?\s*:?-{2,}:?\s*\|[ :|\-]+$").unwrap());

fn header(mut raw: &str, hide: bool) -> &str {
    raw = raw.trim_start();
    if hide
        && let Some((line, rest)) = raw.split_once('\n')
        && !rest.trim().is_empty()
        && HEADING.is_match(line)
        && !line.contains(['$', '\\', '=', '<', '>', '!', '?', '。', '[', ']'])
        && !line.trim_end().ends_with(['.', '．'])
        && line.chars().count() < 75
        && !["하시오", "대하여", "일 때", "이다", "이고", "이면", "한다", "한다면", "이며", "있다", "구하라"]
            .iter()
            .any(|end| line.trim_end().ends_with(end))
    {
        raw = rest.trim_start();
    }
    if let Some(m) = PREFIX.find(raw)
        && !(m.as_str().ends_with('.') && raw[m.end()..].starts_with(|c: char| c.is_ascii_digit()))
    {
        raw = raw[m.end()..].trim_start();
    }
    if let Some(c) = REFERENCE.captures(raw)
        && ["출처:", "출처：", "수능", "모의평가", "모의고사", "학력평가", "학년도"]
            .iter()
            .any(|word| c[1].contains(word))
    {
        raw = raw[c[0].len()..].trim_start();
    }
    raw
}

fn axis_number_size() -> f64 {
    crate::templates::find("prop_axis").unwrap()["typography"]["number_font_px"].as_f64().unwrap() * Y
}

fn metrics(p: &Project, slot: &Slot) -> Result<(Style, bool, f64)> {
    let r = &p.regions[slot.index];
    let mut style = p.settings.style.with(&r.info.style)?;
    let native = p.native();
    if p.settings.native_size
        && !r.info.style.contains_key("size")
        && let Some(t) = native
    {
        style.size = crate::templates::question_size(t);
    }
    let number_in_body = native.is_some_and(|t| t["number_placement"] != "header");
    let indent = if p.template_id() == "prop_axis" {
        super::world::number_width(slot.number) * axis_number_size() + 15. * X
    } else if number_in_body {
        style.size * if slot.number > 9 { 1.95 } else { 1.42 }
    } else {
        0.
    };
    Ok((style, number_in_body, indent))
}

pub fn question(p: &Project, assets: &Assets, slot: &Slot) -> Result<Composed> {
    // MiTeX conversion can succeed even when a command or image cannot be
    // laid out. Pay for individual probes only if the complete frame failed.
    match compose(p, assets, slot, false) {
        Err(_) if !p.regions[slot.index].text.trim().is_empty() => compose(p, assets, slot, true),
        result => result,
    }
}

fn compose(p: &Project, assets: &Assets, slot: &Slot, isolate: bool) -> Result<Composed> {
    let r = &p.regions[slot.index];
    let (style, number_in_body, indent) = metrics(p, slot)?;
    let axis = p.template_id() == "prop_axis";
    // Web slots have a 5px border, 4px horizontal padding and 8px vertical
    // padding. Typst omits the outer half-leading of the first/last lines.
    let inset = if axis { 9. * X } else { 0. };
    let vertical = if axis { 13. * Y + 0.3 * axis_number_size() } else { 0. };
    let width = slot.w * X - 2. * inset;
    let mut ctx = Writer {
        files: Files::default(),
        assets,
        region: r,
        width: width - indent,
        size: style.size,
        issues: vec![],
        parts: vec![],
        isolate,
        worksheet: p.settings.preset.is_some(),
        axis,
        centered_math: matches!(p.template_id(), "anchor2" | "just2"),
        italic: style.italic,
    };
    if !r.text.trim().is_empty()
        && r.box_structure.as_ref().is_some_and(|b| b.boxes.iter().any(|item| item.status == "review"))
    {
        ctx.issues.push("조건 박스의 문장 범위를 확인하거나 제외하세요.".into());
    }
    let mut src = format!("#set page(width: {width:.4}pt, height: auto, margin: 0pt)\n{FIT}\n");
    if ctx.centered_math {
        src.push_str(
            "#let math-row(body) = layout(area => align(center, fitted(area.width - 0.48pt, body)))\n",
        );
    }
    // Green and Red share ANCHOR's full-width equal tracks in FIT. A lone
    // Blue question on an odd last page still occupies a narrow column.
    let compact_answers = match p.template_id() {
        "just2" => Some(357),
        "anchor2" if slot.w <= WIDTH / 2. => Some(268),
        _ => None,
    };
    if let Some(answer_width) = compact_answers {
        writeln!(src, "#let answer-grid = answer-grid.with(compact: {answer_width}pt)")?;
    }
    let face = font(&style.font);
    writeln!(
        src,
        "#set text(font: ({}, {}, \"Libertinus Serif\"), lang: \"ko\", size: {:.3}pt, fill: rgb({}), weight: {}, top-edge: 0.85em, bottom-edge: -0.15em, hyphenate: false)",
        text(face),
        text(font("sans")),
        style.size,
        text(&style.color),
        if style.bold { 700 } else { 400 }
    )?;
    writeln!(
        src,
        "#set par(leading: {:.3}em, spacing: 0.72em, justify: {}, linebreaks: \"simple\")",
        (style.line - 1.).max(0.1),
        style.align == "justify"
    )?;
    let is_source = r.text.trim().is_empty() && r.has_source();
    if let Some(d) = &p.settings.preset
        && (d.numbers || r.info.score.is_some())
    {
        write!(
            src,
            "#block(width: 100%, below: 11.9pt)[#set text(font: {},style: \"normal\",weight: 400)\n#grid(columns: (auto,auto),align: left + horizon,column-gutter: 5.76pt,",
            text(font("ui"))
        )?;
        if d.numbers {
            write!(
                src,
                "[#text(font: {},size: 18.96pt,tracking: -0.035em,number-width: \"tabular\", weight: 800, fill: rgb({}), {})],",
                text(font("ui-heavy")),
                text(&d.accent),
                text(&format!("{:02}", slot.number))
            )?;
        }
        if let Some(n) = r.info.score {
            write!(
                src,
                "[#box(inset:(x:4.8pt,y:2.16pt), stroke:0.48pt+rgb(\"#D5DDDA\"),radius:2.88pt)[#text(size: 8.4pt, weight: 500, fill: rgb(\"#68756F\"), \"{n}점\")]],"
            )?;
        }
        src.push_str(")]\n");
    }
    if axis {
        writeln!(
            src,
            "#grid(columns: ({indent:.4}pt,1fr), [#text(font: {},size: {:.4}pt, weight: 400, top-edge: 0.795em, \"{}.\")], [",
            text(font("serif")),
            axis_number_size(),
            slot.number
        )?;
    } else if number_in_body {
        write!(
            src,
            "#grid(columns: ({indent:.4}pt,1fr), [#text(size: {:.3}pt, weight: 700, \"{}.\")], [",
            style.size * 1.12,
            slot.number
        )?;
    }
    let rendered = if is_source {
        let img = assets.source(p, r)?;
        let w = ctx.width.min(
            (slot.h * Y - 2. * vertical - if p.settings.preset.is_some() { 34. } else { 3. }).max(30.)
                * img.width() as f64
                / img.height() as f64,
        );
        let name = ctx.files.add("png", Bytes::new(media::png(&img)?));
        format!("#align(center)[#image({name},width: {w:.3}pt)]")
    } else if r.text.trim().is_empty() {
        "#block(width: 100%, fill: rgb(\"#f3f7f5\"), inset: 11pt, radius: 3pt)[#text(fill: rgb(\"#73887f\"),size: 10pt, \"여기를 눌러 문항을 작성하세요.\")]".to_owned()
    } else {
        ctx.body(p.options.exclude_subtitles.unwrap_or(false))
    };
    let align = match style.align.as_str() {
        "center" => "center",
        "right" => "right",
        _ => "left",
    };
    write!(src, "#align({align})[")?;
    let body = styled(&style, &rendered);
    src.push_str(&body);
    src.push(']');
    if number_in_body {
        src.push_str("])");
    }
    let doc = ctx.files.compile(src)?;
    ensure!(doc.pages().len() == 1, "문항을 한 영역에 배치할 수 없습니다.");
    let mut frame = doc.pages()[0].frame.clone();
    if axis {
        use typst::layout::{Abs, Point};
        frame.translate(Point::new(Abs::pt(inset), Abs::pt(vertical)));
        frame.size_mut().x += Abs::pt(2. * inset);
        frame.size_mut().y += Abs::pt(2. * vertical);
    }
    Ok(Composed { frame, errors: ctx.issues })
}
fn styled(style: &Style, body: &str) -> String {
    let mut v = body.to_owned();
    if style.underline {
        v = format!("#show text: underline\n{v}");
    }
    v
}
impl Writer<'_> {
    fn body(&mut self, hide: bool) -> String {
        let raw = &self.region.text;
        let ranges = self.region.box_structure.as_ref().map(|b| b.active()).unwrap_or_default();
        let infer = self.region.box_structure.as_ref().is_none_or(|s| s.boxes.is_empty());
        let mut rendered = vec![];
        let mut cursor = 0;
        let mut add = |s: &mut Self, txt: &str, first: bool, boxed: bool| {
            let value = if first { header(txt, hide) } else { txt };
            let grouped = media::group_source_figures(value.trim(), s.region);
            let codes = s.tokens(&grouped);
            if !codes.trim().is_empty() {
                let chunk = s.blocks(&codes, infer && !boxed);
                if boxed {
                    rendered.push(condition_box(&chunk));
                } else {
                    rendered.push(chunk);
                }
            }
        };
        for span in ranges {
            add(self, slice(raw, cursor..span.start), cursor == 0, false);
            add(self, slice(raw, span.clone()), false, true);
            cursor = span.end;
        }
        add(self, &raw[crate::boxes::byte(raw, cursor)..], cursor == 0, false);
        rendered.join("\n\n")
    }
    fn push(&mut self, p: Part) -> char {
        let idx = self.parts.len();
        self.parts.push(p);
        char::from_u32(TOKEN + idx as u32).unwrap_or('�')
    }
    fn token(&self, c: char) -> Option<&Part> {
        self.parts.get((c as u32).checked_sub(TOKEN)? as usize)
    }
    fn display_line(&self, line: &str) -> bool {
        // equations() already classified standalone lines, including punctuation.
        line.chars().find_map(|c| self.token(c)).is_some_and(|p| p.display)
    }
    fn write_math_line(&self, row: &mut String, line: &str) {
        for c in line.chars() {
            if let Some(part) = self.token(c) {
                row.push_str(&part.code);
            } else {
                let _ = write!(row, "#text({})", text(&c.to_string()));
            }
        }
    }
    fn check_part(&self, code: String) -> Result<String> {
        if self.isolate {
            self.files.compile(format!(
                "#set page(width: {:.4}pt, height: auto, margin: 0pt)\n{code}",
                self.width
            ))?;
        }
        Ok(code)
    }
    fn graphic(&mut self, src: &str, placement: &media::Placement) -> Result<String> {
        let g = self.assets.figure(self.region, src)?;
        let target = placement.auto_ratio(self.region, &g) * self.width;
        let Graphic { data, ext, width, height, .. } = g;
        let w = placement.width_percent.map_or_else(
            || target.min(191. * width / height),
            |percent| self.width * f64::from(percent) / 100.,
        );
        ensure!(w > 0. && w * height / width <= 2000., "그림의 가로세로 비율을 확인하세요.");
        let key = self.files.add(ext, Bytes::new(data));
        self.check_part(format!("#image({key}, width: {w:.4}pt)"))
    }
    fn non_math(&mut self, raw: &str, buf: &mut String) {
        let mut at = 0;
        for c in media::MARKDOWN.captures_iter(raw) {
            let m = c.get(0).unwrap();
            buf.push_str(&raw[at..m.start()]);
            let (_, placement) = media::Placement::parse(&c[1]);
            let code = match self.graphic(&c[2], &placement) {
                Ok(code) => code,
                Err(e) => {
                    self.issues.push(format!("그림 · {e}"));
                    error_text("그림을 확인하세요")
                }
            };
            let token =
                self.push(Part { code, length: 24, display: false, graphic: true, align: placement.align });
            buf.push(token);
            at = m.end();
        }
        buf.push_str(&raw[at..]);
    }
    fn tokens(&mut self, raw: &str) -> String {
        let raw = raw.replace('\r', "").replace(|c: char| c as u32 >= TOKEN, "�");
        let mut at = 0;
        let mut out = String::new();
        for span in equations(&raw) {
            self.non_math(&raw[at..span.bytes.start], &mut out);
            let tex = &raw[span.inner.clone()];
            let code = match math::display(tex).and_then(|code| self.check_part(code)) {
                Ok(code) => code,
                Err(e) => {
                    self.issues.push(format!("수식 원문 표시 · {e}"));
                    error_text(tex)
                }
            };
            let length = tex
                .replace(r"\dfrac", "")
                .replace(r"\frac", "")
                .replace(['{', '}'], "")
                .chars()
                .count()
                .min(100);
            let token =
                self.push(Part { code, length, display: span.block, graphic: false, align: "center" });
            out.push(token);
            at = span.bytes.end;
        }
        self.non_math(&raw[at..], &mut out);
        out
    }
    fn inline(&self, s: &str) -> String {
        self.inline_text(s, 0, self.italic)
    }
    fn inline_text(&self, s: &str, depth: usize, italic: bool) -> String {
        if depth > 8 {
            return format!("#text({})", text(s));
        }
        let mut out = String::new();
        let mut start = 0;
        let mut pos = 0;
        let flush = |out: &mut String, a, b| {
            if a >= b {
                return;
            }
            let segment = &s[a..b];
            if !italic && (!self.worksheet || !segment.chars().any(|c| ('가'..='힣').contains(&c))) {
                let _ = write!(out, "#text({})", text(segment));
                return;
            }
            // CSS keep-all for ordinary Korean words. Very long runs can
            // still break across lines like overflow-wrap: anywhere.
            let mut last = 0;
            for word in segment.split_inclusive(char::is_whitespace) {
                let token = word.trim_end();
                let length = token.chars().count();
                let end = last + token.len();
                if italic && !token.is_empty() {
                    // The bundled Korean faces have no italic cut. Slant only
                    // glyph runs, leaving the paragraph, math, boxes, tables,
                    // drawings and page geometry untouched.
                    let limit = ((self.width * 0.62 / self.size) as usize).max(1);
                    let mut chars = token.chars().peekable();
                    while chars.peek().is_some() {
                        let run: String = chars.by_ref().take(limit).collect();
                        let _ = write!(
                            out,
                            "#box[#skew(ax: -9deg, origin: left + horizon)[#text({})]]",
                            text(&run)
                        );
                    }
                } else if length >= 2
                    && (length as f64) * self.size < self.width * 0.70
                    && token.chars().all(|c| ('가'..='힣').contains(&c) || "?!.,·".contains(c))
                {
                    let _ = write!(out, "#box[#text({})]", text(token));
                } else if !token.is_empty() {
                    let _ = write!(out, "#text({})", text(token));
                }
                last += word.len();
                if end < last {
                    let _ = write!(out, "#text({})", text(&segment[end..last]));
                }
            }
        };
        let markers = [
            ("**", "**", "strong"),
            ("__", "__", "strong"),
            ("<b>", "</b>", "strong"),
            ("<strong>", "</strong>", "strong"),
            ("<i>", "</i>", "emph"),
            ("<em>", "</em>", "emph"),
            ("<u>", "</u>", "underline"),
            ("~~", "~~", "strike"),
            ("<del>", "</del>", "strike"),
            ("<sup>", "</sup>", "super"),
            ("<sub>", "</sub>", "sub"),
            ("<mark>", "</mark>", "highlight"),
            ("*", "*", "emph"),
        ];
        while pos < s.len() {
            let rest = &s[pos..];
            let c = rest.chars().next().unwrap();
            if let Some(part) = self.token(c) {
                flush(&mut out, start, pos);
                if part.graphic {
                    out.push_str(&part.code);
                } else if part.length > 16 {
                    let _ =
                        write!(out, "#fitted({:.3}pt)[#text(size: 1.07em)[{}]]", self.width - 2., part.code);
                } else {
                    let _ = write!(out, "#text(size: 1.07em)[{}]", part.code);
                }
                pos += c.len_utf8();
                start = pos;
                continue;
            }
            if rest.starts_with("<br>") || rest.starts_with("<br/>") || rest.starts_with("<br />") {
                flush(&mut out, start, pos);
                out.push_str("#linebreak()");
                pos += rest.find('>').unwrap() + 1;
                start = pos;
                continue;
            }
            if matches!(c, '<' | '*' | '_' | '~')
                && let Some((a, b, cmd, offset)) = markers.iter().find_map(|&(a, b, cmd)| {
                    let inner = rest.strip_prefix(a)?;
                    inner.find(b).filter(|k| *k > 0).map(|k| (a, b, cmd, k))
                })
            {
                flush(&mut out, start, pos);
                let inner =
                    self.inline_text(&rest[a.len()..a.len() + offset], depth + 1, italic || cmd == "emph");
                if cmd == "emph" {
                    out.push_str(&inner);
                } else {
                    let _ = write!(out, "#{cmd}[{inner}]");
                }
                pos += a.len() + offset + b.len();
                start = pos;
                continue;
            }
            pos += c.len_utf8();
        }
        flush(&mut out, start, s.len());
        out
    }
    fn blocks(&self, raw: &str, infer: bool) -> String {
        let mut body = raw;
        let mut answers = None;
        let mut tail = None;
        let mut marks = vec![];
        for (i, c) in raw.char_indices() {
            if "①②③④⑤".contains(c) {
                marks.push((i, c));
            }
        }
        for window in marks.windows(5).rev() {
            if window.iter().map(|p| p.1).eq("①②③④⑤".chars()) {
                let mut items: Vec<_> = (0..5)
                    .map(|i| raw[window[i].0 + 3..window.get(i + 1).map(|m| m.0).unwrap_or(raw.len())].trim())
                    .collect();
                let last = items[4];
                let figure = last.char_indices().find(|&(pos, c)| {
                    self.token(c).is_some_and(|part| part.graphic)
                        && last[..pos].trim_end_matches([' ', '\t']).ends_with('\n')
                });
                if let Some((pos, _)) = figure {
                    items[4] = items[4][..pos].trim_end();
                }
                // TeX and graphics are already protected tokens. OCR wrapping
                // inside an option must not become a forced line break.
                let items: Vec<_> = items.iter().map(|item| CHOICE_BREAK.replace_all(item, " ")).collect();
                if items.iter().all(|item| !item.trim().is_empty()) {
                    tail = figure.map(|(pos, _)| &last[pos..]);
                    answers = Some(items);
                    body = raw[..window[0].0].trim_end();
                    break;
                }
            }
        }
        let mut lines = vec![];
        for l in body.lines() {
            let l = l.trim();
            if infer
                && CONDITION.is_match(l)
                && !["과 ", "와 ", "또는 ", "및 "].iter().any(|ending| l.contains(ending))
            {
                let mut cursor = 0;
                for m in BREAK.find_iter(l) {
                    lines.push(&l[cursor..m.start()]);
                    cursor = m.start() + m.as_str().len() - m.as_str().trim_start().len();
                }
                lines.push(&l[cursor..]);
            } else {
                lines.push(l);
            }
        }
        let mut out = String::new();
        let mut i = 0;
        let mut hard = false;
        while i < lines.len() {
            let line = lines[i].trim();
            i += 1;
            if line.is_empty() {
                hard = true;
                continue;
            }
            if infer
                && let Some(mark) = CONDITION.captures(line)
                && matches!(&mark[1], "가" | "ㄱ")
            {
                let family = if &mark[1] == "가" {
                    "가나다라마바사아자차카타파하"
                } else {
                    "ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ"
                };
                let mut items = vec![self.inline(line)];
                let mut next = i;
                for ch in family.chars().skip(1) {
                    while next < lines.len() && lines[next].is_empty() {
                        next += 1;
                    }
                    if next >= lines.len() || !lines[next].starts_with(&format!("({ch})")) {
                        break;
                    }
                    items.push(self.inline(lines[next]));
                    next += 1;
                }
                if items.len() >= 2 {
                    out.push_str("\n\n");
                    out.push_str(&condition_box(&items.join("#linebreak()")));
                    out.push_str("\n\n");
                    i = next;
                    hard = false;
                    continue;
                }
            }
            if line.contains('|') && i < lines.len() && TABLE.is_match(lines[i]) {
                let cols = line.trim_matches('|').split('|').count().clamp(1, 20);
                let mut rows = vec![line];
                i += 1;
                while i < lines.len() && lines[i].contains('|') {
                    rows.push(lines[i]);
                    i += 1;
                }
                let _ = write!(out, "\n\n#table(columns: (1fr,)*{cols}, stroke: 0.5pt, inset: 4pt,");
                for row in rows {
                    for cell in row.trim_matches('|').split('|') {
                        let _ = write!(out, "[{}],", self.inline(cell.trim()));
                    }
                }
                out.push_str(")\n\n");
                hard = false;
                continue;
            }
            let graphic = line
                .chars()
                .next()
                .and_then(|c| self.token(c))
                .filter(|p| p.graphic && line.chars().count() == 1);
            let display = self.display_line(line);
            if !out.is_empty() && !out.ends_with('\n') {
                out.push_str(if hard || display || graphic.is_some() { "\n\n" } else { "#linebreak()" });
            }
            if let Some(part) = graphic {
                if self.worksheet {
                    let _ = write!(
                        out,
                        "#block(width: 100%, inset:(top:0.40em,bottom:0.14em))[#align({})[{}]]\n\n",
                        part.align, part.code
                    );
                } else {
                    let _ = write!(out, "#align({})[{}]\n\n", part.align, part.code);
                }
            } else if display {
                let mut row = String::new();
                // Give consecutive display equations one shared left edge and
                // one outer inset. A blank line explicitly starts a new block.
                let start = i - 1;
                while i < lines.len() && self.display_line(lines[i]) {
                    i += 1;
                }
                if i == start + 1 {
                    self.write_math_line(&mut row, line);
                } else {
                    row.push_str("#grid(columns: (auto,), align: left, row-gutter: 0.55em,");
                    for item in &lines[start..i] {
                        row.push('[');
                        self.write_math_line(&mut row, item.trim());
                        row.push_str("],");
                    }
                    row.push(')');
                }
                let (inset, size) = if self.axis {
                    ("y:0.65em", "1.07em")
                } else if self.centered_math {
                    if self.width > 350. {
                        ("top:2.18em,bottom:1.93em", "1.21em")
                    } else {
                        ("top:1.53em,bottom:1.65em", "1.21em")
                    }
                } else if self.worksheet {
                    ("top:1.17em,bottom:1.25em", "1.18em")
                } else {
                    ("y:0.65em", "1em")
                };
                let _ = write!(
                    out,
                    "#block(width: 100%, inset: ({inset}))[#math-row[#text(size: {size})[{row}]]]\n\n"
                );
            } else if line.starts_with('#') && line.trim_start_matches('#').starts_with(' ') {
                let _ = write!(out, "#strong[{}]", self.inline(line.trim_start_matches('#').trim()));
            } else {
                out.push_str(&self.inline(line));
            }
            hard = false;
        }
        if let Some(items) = answers {
            // Measure each shaped answer, including its label and formula.
            // A character-count estimate is unreliable for Korean and TeX.
            let (gap, pad, spacing) = if self.axis {
                (0.65, 0.25, 2.6)
            } else if self.centered_math {
                (0.65, 0.24, if self.width > 350. { 2.9 } else { 2.63 })
            } else if self.worksheet {
                (0.36, 0.32, 1.2)
            } else {
                (0.65, 0.25, 1.8)
            };
            let _ = write!(
                out,
                "\n\n#block(above: {spacing}em,width: 100%)[#answer-grid({:.4}pt,",
                gap * self.size
            );
            if self.axis {
                // CSS adds half-leading above and below each choice row.
                out.push_str("row-gap: 1.4em,");
            }
            for (mark, item) in "①②③④⑤".chars().zip(items) {
                let item = item.trim();
                let atomic =
                    item.chars().count() == 1 && item.chars().next().and_then(|c| self.token(c)).is_some();
                let code = self.inline(item);
                let label = if self.worksheet || self.centered_math {
                    format!("#text(font: {}, size: 0.97em, \"{mark}\")", text(font("sans")))
                } else {
                    format!("#text(\"{mark}\")")
                };
                let _ = write!(out, "([{label}#h({pad}em)], [{code}], {atomic}),");
            }
            out.push_str(")]");
        }
        if let Some(line) = tail {
            out.push_str("\n\n");
            out.push_str(&self.blocks(line, false));
        }
        out
    }
}
fn condition_box(code: &str) -> String {
    format!(
        "#block(width: 100%, stroke: 0.55pt + rgb(\"#8D9995\"), inset: (x: 1em, y: 0.75em), above: 1.05em, below: 0.85em)[{code}]"
    )
}
fn error_text(raw: &str) -> String {
    format!("#text(fill: rgb(\"#b22c27\"),{})", text(raw))
}
pub fn error_frame(slot: &Slot, raw: &str, msg: &str) -> Result<Composed> {
    let src = format!(
        "#set page(width: {:.4}pt, margin: 0pt, height: auto)\n#text(font: {},size: 10pt,fill: rgb(\"#b22c27\"), {})",
        slot.w * X,
        text(font("ui")),
        text(if raw.trim().is_empty() { "원본 그림을 확인하세요." } else { raw })
    );
    let d = Files::default().compile(src)?;
    Ok(Composed {
        frame: d.pages().first().context("조판 오류")?.frame.clone(),
        errors: vec![msg.to_owned()],
    })
}

#[test]
fn consecutive_display_rows_share_left_edge_in_all_templates() -> Result<()> {
    use crate::{library::Library, templates};
    use typst::layout::{FrameItem, Point};
    fn starts(frame: &Frame, origin: Point, rows: &mut Vec<Point>) {
        for (pos, item) in frame.items() {
            let at = origin + *pos;
            match item {
                FrameItem::Group(group) => {
                    starts(&group.frame, at + Point::new(group.transform.tx, group.transform.ty), rows)
                }
                FrameItem::Text(t) if t.text.starts_with('9') => rows.push(at),
                _ => {}
            }
        }
    }
    let temp = tempfile::tempdir()?;
    let doc = Library::open(temp.path())?.create("QA", false)?;
    for id in templates::IDS.into_iter().chain(["classic", "modern", "minimal"]) {
        let mut p = doc.project.clone();
        let count = templates::find(id).and_then(templates::count).unwrap_or(1);
        p.regions = (0..count).map(|n| Region::new(&p.pages[0].id, n, "QA".into())).collect();
        templates::apply(&mut p, id, templates::builtin().into_iter().find(|d| d.id == id))?;
        let slot = Slot { index: 0, number: 1, w: 995., h: 2400., ..Default::default() };
        let source = "QA\n$9+1=10$,\n$$9+2+3+4=18$$\n\\[9=3^2\\]";
        for (grouped, body) in [(true, source.to_owned()), (false, source.replace('\n', "\n\n"))] {
            p.regions[0].text = body;
            let result = question(&p, &doc.assets, &slot)?;
            assert!(result.errors.is_empty(), "{id}: {:?}", result.errors);
            let mut rows = Vec::new();
            starts(&result.frame, Point::zero(), &mut rows);
            assert_eq!(rows.len(), 3, "{id}: {rows:?}");
            let dx = (rows[0].x - rows[1].x).to_pt().abs();
            assert_eq!(dx < 0.05, grouped, "{id}: {rows:?}");
            if grouped {
                let em = metrics(&p, &slot)?.0.size;
                for pair in rows.windows(2) {
                    assert!((pair[0].x - pair[1].x).to_pt().abs() < 0.05, "{id}: {rows:?}");
                    assert!((1.0..2.5).contains(&((pair[1].y - pair[0].y).to_pt() / em)), "{id}: {rows:?}");
                }
            }
        }
    }
    Ok(())
}
