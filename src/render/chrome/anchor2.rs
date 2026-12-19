//! Anchor2 artwork uses a 705 × 997 design grid. Only the lettering is
//! typeset separately, keeping chapter fields editable and all art scalable.
use super::{Bytes, PH, PW, Paper, Project, Sheet, X};
use std::fmt::Write;

const K: f64 = PW / 705.;
const INK: &str = "#202429";
const SOFT: &str = "#565D66";
struct Stage {
    n: usize,
    heading: &'static str,
    accent: &'static str,
    dark: &'static str,
    paper: &'static str,
    tint: &'static str,
    pale: &'static str,
}

impl Stage {
    fn get(s: &Sheet) -> Self {
        let (n, heading, accent, paper, tint, pale) = match s.section.as_str() {
            "GREEN" => (2, "Green", "#1A8163", "#E2E7E5", "#C0D4CD", "#D8E5DF"),
            "RED" => (3, "Red", "#C84450", "#EBE4E4", "#E7C7C8", "#EFDDDD"),
            _ => (1, "BLUE STEP", "#2945E3", "#E4E5E9", "#C4CBE4", "#DADCEC"),
        };
        let dark = s.pattern.and_then(|v| v["color"].as_str()).unwrap_or(accent);
        Self { n, heading, accent, dark, paper, tint, pale }
    }

    fn cover(&self) -> String {
        let Self { accent: a, paper, tint, pale, .. } = *self;
        let shift = (self.n - 1) * 26;
        let focus = 248.5 + (self.n - 1) as f64 * 159.6;
        let mut art = format!(
            r##"
<defs>
 <radialGradient id="wash" cx="16%" cy="86%" r="51%" gradientTransform="translate(0 .252) scale(1 .707)">
  <stop stop-color="{tint}"/><stop offset="1" stop-color="{paper}"/>
 </radialGradient>
 <radialGradient id="light" cx="96%" cy="6%" r="49%" gradientTransform="translate(0 .018) scale(1 .707)">
  <stop stop-color="#FFFFFF" stop-opacity=".64"/><stop offset="1" stop-color="#FFFFFF" stop-opacity="0"/>
 </radialGradient>
 <linearGradient id="sphere" x1="0" y1=".35" x2="1" y2=".65">
  <stop stop-color="{a}" stop-opacity=".94"/><stop offset="1" stop-color="{pale}"/>
 </linearGradient>
 <linearGradient id="left" x1=".65" y1="0" x2=".34" y2="1">
  <stop stop-color="{pale}"/><stop offset="1" stop-color="{a}" stop-opacity=".94"/>
 </linearGradient>
 <linearGradient id="right" x1=".35" y1="0" x2=".65" y2="1">
  <stop stop-color="{pale}"/><stop offset="1" stop-color="{a}" stop-opacity=".86"/>
 </linearGradient>
</defs>
<path fill="url(#wash)" d="M0 0H705V997H0Z"/><path fill="url(#light)" d="M0 0H705V997H0Z"/>
<g transform="translate(0 {shift})">
 <circle cx="390.4" cy="204" r="124.2" fill="url(#sphere)"/>
 <circle cx="213" cy="452.2" r="35.5" fill="url(#left)"/>
 <circle cx="567.7" cy="452.2" r="56.8" fill="url(#right)"/>
 <g stroke="{INK}" fill="none">
  <circle cx="417" cy="186.3" r="124.2" stroke-opacity=".56" stroke-width=".92"/>
  <path d="M390.4 -60V629.7M333.6 363.6H447.2" stroke-width=".87"/>
  <path d="M213 452.2a177.35 177.35 0 0 0 354.7 0" stroke-width="1"/>
  <path d="M168.6 452.2a221.75 221.75 0 0 0 443.5 0" stroke-dasharray="2.5 4.5" stroke-opacity=".6"/>
  <circle cx="390.4" cy="629.7" r="56.8" stroke-dasharray="2.5 4.5" stroke-width=".86" stroke-opacity=".68"/>
 </g>
 <circle cx="333.6" cy="363.6" r="3.1" fill="{INK}"/><circle cx="447.2" cy="363.6" r="3.1" fill="{INK}"/>
 <circle cx="390.4" cy="629.7" r="4" fill="{a}"/>
</g>
<g fill="none" stroke="{INK}">
 <path d="M601.5 0V88.5a28.2 28.2 0 0 0 56.4 0V0" stroke-width=".7"/>
 <path d="M652.6 177.5V674" stroke-width=".8" stroke-opacity=".42"/>
 <path d="M64 928.4H640.8" stroke-opacity=".55" stroke-width=".92"/>
</g>"##
        );
        for i in 0..27 {
            let y = 195.3 + i as f64 * 159.6 / 9.;
            let (x, alpha) = if i % 9 == 3 { (640., 0.75) } else { (647., 0.38) };
            let _ = write!(
                art,
                r#"<path d="M{x} {y}H652.6" stroke="{INK}" stroke-width=".85" stroke-opacity="{alpha}"/>"#
            );
        }
        let _ = write!(art, r#"<circle cx="652.6" cy="{focus}" r="4.5" fill="{a}"/>"#);
        art
    }

    fn body(&self, s: &Sheet, note: Option<u16>) -> String {
        let a = self.accent;
        let mut art = format!(
            r##"
<defs>
 <radialGradient id="corner" cx=".98" cy="-.035" r=".32" gradientTransform="scale(1 .707)">
  <stop stop-color="{a}" stop-opacity=".115"/><stop offset="1" stop-color="{a}" stop-opacity="0"/>
 </radialGradient>
 <linearGradient id="dot"><stop stop-color="{a}"/><stop offset="1" stop-color="{a}" stop-opacity=".38"/></linearGradient>
 <linearGradient id="line"><stop stop-color="{a}" stop-opacity=".72"/><stop offset="1" stop-color="{a}" stop-opacity="0"/></linearGradient>
</defs>
<path fill="#FAF9F7" d="M0 0H705V997H0Z"/><path fill="url(#corner)" d="M0 0H705V997H0Z"/>
<path d="M605.5 0V68.2a20.6 20.6 0 0 0 41.2 0V0" fill="#FAF9F7" stroke="{INK}" stroke-width=".58"/>
<circle cx="69.3" cy="52.8" r="5.3" fill="url(#dot)"/><circle cx="626.1" cy="73.2" r="4.5" fill="url(#dot)"/>
<path d="M64 106.5H640.7M64 927.8H640.7" fill="none" stroke="#ACB0B4" stroke-width=".8"/>
<g fill="none" stroke="#E8E8E7" stroke-width="1">
 <circle cx="594.3" cy="621" r="56.8"/>
 <path d="M594.3 677.8V913.9M461.2 780.8a133.1 133.1 0 0 0 266.2 0"/>
</g>"##
        );
        if self.n == 1 {
            art.push_str(r##"<path d="M352.3 138.5V896" stroke="#D5D7DA" stroke-width=".9"/>"##);
        }
        for slot in &s.slots {
            let x = slot.x * X / K
                + if self.n == 1 { 42. } else { 47. }
                + slot.number.to_string().len().saturating_sub(2) as f64 * 16.;
            let end = if self.n == 1 && slot.col == 0 { 331. } else { 641. };
            let y = if self.n == 1 { 150.3 } else { 152.3 };
            let _ =
                write!(art, r#"<rect x="{x}" y="{y}" width="{}" height="1" fill="url(#line)"/>"#, end - x);
        }
        if let Some(y) = note {
            let _ = write!(art, r##"<path d="M104 {y}H641" stroke="#BDBEC0" stroke-width=".85"/>"##);
            for row in (y + 28..=897).step_by(16) {
                let _ = write!(
                    art,
                    r##"<path d="M72 {row}H633" stroke="#C4C7CD" stroke-width="1.8" stroke-linecap="round" stroke-dasharray=".01 15.95"/>"##
                );
            }
        }
        let offset = if self.n == 2 { 314. } else { 318.5 };
        for i in 0..3 {
            let color = if i < self.n { a } else { "#D2D5DB" };
            let x = offset + i as f64 * 21.3;
            let _ = write!(
                art,
                r#"<path d="M{x} 949h14" stroke="{color}" stroke-linecap="round" stroke-width="2.3"/>"#
            );
        }
        art
    }
}

impl Paper {
    pub(super) fn anchor2_background(&mut self, s: &Sheet, note: Option<u16>) {
        let stage = Stage::get(s);
        let divider = s.kind.starts_with("divider");
        let art = if divider { stage.cover() } else { stage.body(s, note) };
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="705" height="997" viewBox="0 0 705 997">{art}</svg>"#
        );
        let path = self.files.add("svg", Bytes::new(svg.into_bytes()));
        self.place(0., 0., &format!("#image({path},width:{PW:.4}pt,height:{PH:.4}pt,fit:\"stretch\")"));
    }

    pub(super) fn anchor2(&mut self, p: &Project, s: &Sheet, note: Option<u16>) {
        let stage = Stage::get(s);
        let divider = s.kind.starts_with("divider");
        self.face = "ui";
        self.ink = INK.into();
        let level = format!("{:02}", stage.n);
        let chapter = format!("VOL. {:0>2}", p.field("chapter_number"));
        let spaced = |word: &str| word.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
        let (x, y, size) = if divider { (64., 74., 10.8) } else { (64., 65., 10.) };
        self.label(&chapter, x * K, y * K, 41. * K, size * K, "left", false, SOFT, "chapter_number");
        self.label("—", (x + 40.) * K, y * K, 12. * K, size * K, "left", false, SOFT, "");
        self.label(
            p.field("subject"),
            (x + 53.) * K,
            y * K,
            188. * K,
            size * K,
            "left",
            false,
            SOFT,
            "subject",
        );
        if divider {
            self.label("A  N  C  H  O  R", 64. * K, 55. * K, 122. * K, 12.5 * K, "left", true, INK, "");
            self.center("L V", 629.7 * K, 56. * K, 35. * K, 8.7 * K, "");
            self.label(&level, 603. * K, 63. * K, 53.4 * K, 28. * K, "center", false, INK, "");
            self.label(
                &spaced(&s.section),
                603. * K,
                94. * K,
                53.4 * K,
                8.2 * K,
                "center",
                true,
                stage.accent,
                "",
            );
            let shift = (stage.n - 1) as f64 * 26.;
            self.label(
                &format!("A N C H O R  /  {level}"),
                459.5 * K,
                (353. + shift) * K,
                110. * K,
                8.6 * K,
                "left",
                false,
                SOFT,
                "",
            );
            self.label("x → a", 409. * K, (675. + shift) * K, 45. * K, 9. * K, "left", false, SOFT, "");
            for i in 1..=3 {
                let active = stage.n == i;
                self.label(
                    &format!("LV. {i}"),
                    590. * K,
                    (242.5 + (i - 1) as f64 * 159.6) * K,
                    44. * K,
                    10. * K,
                    "right",
                    active,
                    if active { stage.accent } else { "#747D88" },
                    "",
                );
            }
            let title = p.title().replace(',', " | ");
            let chars = title.chars().map(|c| if c.is_whitespace() { 0.3 } else { 1.0 }).sum::<f64>().max(1.);
            let step = (490. / chars).min(20.);
            let mut y = 169.;
            for ch in title.chars() {
                if ch.is_whitespace() {
                    y += step * 0.3;
                    continue;
                }
                self.label(
                    &ch.to_string(),
                    58. * K,
                    y * K,
                    33. * K,
                    (step * 0.65).min(12.6) * K,
                    "center",
                    true,
                    SOFT,
                    "",
                );
                y += step;
            }
            self.label(
                &format!("(   Level  {level}    )    ×    ("),
                64. * K,
                801. * K,
                119. * K,
                12. * K,
                "left",
                false,
                SOFT,
                "",
            );
            self.label(
                &format!("{}   )", p.title()),
                186. * K,
                801. * K,
                453. * K,
                11.7 * K,
                "left",
                false,
                SOFT,
                "title",
            );
            self.src.push_str("#set text(tracking: -0.014em)\n");
            self.label(stage.heading, 63. * K, 829. * K, 580. * K, 93. * K, "left", true, stage.dark, "");
        } else {
            self.label("A  N  C  H  O  R", 81. * K, 46. * K, 98. * K, 11.1 * K, "left", true, INK, "");
            self.label(p.title(), 310. * K, 67. * K, 273. * K, 11. * K, "right", false, INK, "title");
            self.center("LV", 626. * K, 39.5 * K, 22. * K, 7.5 * K, "");
            self.label(&level, 606. * K, 44. * K, 40. * K, 19.2 * K, "center", false, INK, "");
            let blue = stage.n == 1;
            for slot in &s.slots {
                self.label(
                    &format!("{:02}", slot.number),
                    slot.x * X,
                    139. * K,
                    65. * K,
                    if blue { 25.5 * K } else { 28.5 * K },
                    "left",
                    true,
                    stage.dark,
                    "",
                );
            }
            if let Some(y) = note {
                self.label(
                    "N O T E",
                    64. * K,
                    (y as f64 - 5.) * K,
                    37. * K,
                    8.7 * K,
                    "left",
                    false,
                    SOFT,
                    "",
                );
            }
            self.label("A  R  B  O  R", 64. * K, 944. * K, 75. * K, 9. * K, "left", true, INK, "");
            self.label(
                &spaced(&s.section),
                if stage.n == 2 { 383. * K } else { 387. * K },
                944. * K,
                65. * K,
                8.9 * K,
                "left",
                true,
                stage.dark,
                "",
            );
            self.label(
                &format!("{:02}", s.body),
                560. * K,
                942. * K,
                81. * K,
                11.6 * K,
                "right",
                true,
                INK,
                "",
            );
        }
    }
}
