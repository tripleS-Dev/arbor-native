//! JUST chapter cover, single-problem study page and facing problem columns. The background PNGs carry
//! the continuous tones only. All variable labels and fine rules stay live.
use super::{Bytes, PH, PW, Paper, Project, Sheet, X, font, text};
use std::fmt::Write;

const K: f64 = PW / 705.;
const INK: &str = "#1B1E22";
const GRAY: &str = "#39424B";
const BLUE: &str = "#3B5785";

const COVER: &str = r##"
<g fill="none" stroke="#20242B">
 <path d="M352.2 163.2V798.1" stroke-width="1.04" stroke-opacity=".85"/>
 <path d="M352.2 39V62 M352.2 807V823" stroke-width="1.02" stroke-opacity=".85" stroke-dasharray="3.5 5.4"/>
 <path d="M124.2 239V319" stroke-width=".9" stroke-opacity=".56" stroke-dasharray="5.4 8.9"/>
 <path d="M352.2 203.9A280 280 0 0 1 620.8 408.2" stroke-opacity=".57" stroke-width=".82"/>
 <path d="M106.5 479A266.5 266.5 0 0 1 352.2 212.8" stroke-opacity=".62" stroke-width="1" stroke-dasharray="1.1 4.2"/>
 <circle cx="106.5" cy="479" r="2.7" stroke-width=".72"/>
 <path d="M108 443.5h14.3m-7.15 -7.15v14.3M581.7 168.5H596m-7.15 -7.15v14.3M581.7 620.8H596m-7.15 -7.15v14.3" stroke-width=".78" stroke-opacity=".88"/>
 <path d="M523.3 776.9H640.6M523.3 782.2H640.6M523.3 787.5H640.6M64 942.6H640.6" stroke-width=".86" stroke-opacity=".56"/>
</g>
<g fill="#1B1E22"><circle cx="352.2" cy="163.2" r="2.7"/><circle cx="352.2" cy="798.1" r="2.7"/></g>"##;

const BODY: &str = r##"
<defs>
 <radialGradient id="orb" cx=".35" cy=".25" r=".89">
  <stop stop-color="#7588C3"/><stop offset="1" stop-color="#B3DBCA"/>
 </radialGradient>
 <linearGradient id="rule"><stop stop-color="#7587B8" stop-opacity=".8"/><stop offset="1" stop-color="#7587B8" stop-opacity="0"/></linearGradient>
 <linearGradient id="foot"><stop stop-color="#788DCF"/><stop offset="1" stop-color="#CDE6DC"/></linearGradient>
</defs>
<circle cx="69.3" cy="52.6" r="5.35" fill="url(#orb)"/>
<g fill="none">
 <path d="M63.9 106.4H640.6M63.9 927.7H640.6" stroke="#AFB2B6" stroke-width=".82"/>
</g>
<rect x="325.3" y="947.2" width="39" height="3.6" rx="1.8" fill="url(#foot)"/>"##;

const COLUMNS: &str = r##"
<g fill="none">
 <path d="M352.2 138.3V896" stroke="#D5D6D7" stroke-width=".9"/>
 <path d="M585.5 549.9V904.6" stroke="#E4E4E4" stroke-width=".87"/>
 <path d="M408.1 798.3A177.4 177.4 0 0 1 585.5 620.9" stroke="#D7D8DA" stroke-dasharray="1.15 4.2"/>
</g>
<circle cx="585.5" cy="549.9" r="2.2" fill="#D7D7D7"/>"##;

fn study_art(art: &mut String, note: Option<u16>) {
    art.push_str(r##"
<defs>
 <linearGradient id="divider"><stop stop-color="#899CC7"/><stop offset=".75" stop-color="#BCCFCE"/><stop offset="1" stop-color="#C6DFD6"/></linearGradient>
</defs>
<rect x="64" y="185" width="44" height="3.6" rx="1.8" fill="url(#foot)"/>
<path d="M86 210v10m-5-5h10" stroke="#8193A7" stroke-width=".8"/>"##);
    let Some(y) = note else { return };
    let _ = write!(
        art,
        r##"
<g transform="translate(0 {y})">
 <circle cx="68.2" cy="0" r="4.2" fill="url(#orb)"/>
 <rect x="116" y="-.55" width="450" height="1.1" fill="url(#divider)"/>
 <circle cx="585" cy="0" r="4.6" fill="none" stroke="#8095AF" stroke-width=".95"/>
</g>"##
    );
    // Keep the writing grid anchored to the foot, so facing pages line up.
    for row in (0..24).map(|i| 851 - 18 * i).take_while(|r| *r >= y + 26) {
        let _ = write!(
            art,
            r##"<path d="M64.4 {row}H641" stroke="#C9D1D7" stroke-width="1.45" stroke-linecap="round" stroke-dasharray=".01 17.99"/>"##
        );
    }
    if y <= 628 {
        art.push_str(
            r##"
<g fill="none" stroke-width=".8">
 <path d="M588 664V858" stroke="#DEE5E5"/>
 <path d="M444 851A144 144 0 0 1 588 707" stroke="#BCCBD5" stroke-dasharray="1.1 4.4"/>
 <path d="M581 707h14M588 700v14" stroke="#ACBECB"/>
</g>
<circle cx="588" cy="664" r="2.3" fill="#ACC4C8"/>"##,
        );
    }
    art.push_str(
        r##"
<path d="M64 887H105M64 891H105M64 895H105" stroke="#AFBCCA" stroke-width=".85"/>
<path d="M498 897H640.5" stroke="#909FB0" stroke-width=".85"/>
<circle cx="640.5" cy="897" r="1.8" fill="#7FA5AD"/>"##,
    );
}

impl Paper {
    pub(super) fn just2(&mut self, p: &Project, s: &Sheet, note: Option<u16>) {
        let cover = s.kind == "divider";
        let single = !cover && !crate::templates::just_two_up(p);
        let mut art = String::from(if cover { COVER } else { BODY });
        if single {
            study_art(&mut art, note);
        } else if !cover {
            art.push_str(COLUMNS);
        }
        for slot in s.slots.iter().filter(|_| !single) {
            let digits = slot.number.to_string().len().max(2);
            let x = slot.x * X / K + 42. + (digits - 2) as f64 * 16.;
            let end = if slot.col == 0 { 331. } else { 641. };
            let _ = write!(
                art,
                r#"<rect x="{x}" y="150.3" width="{}" height="1.08" fill="url(#rule)"/>"#,
                end - x
            );
        }
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="705" height="997" viewBox="0 0 705 997">{art}</svg>"#
        );
        let path = self.files.add("svg", Bytes::new(svg.into_bytes()));
        self.place(0., 0., &format!("#image({path},width:{PW:.4}pt,height:{PH:.4}pt,fit:\"stretch\")"));
        self.ink = INK.into();
        self.face = "ui";
        let chapter = format!("{:0>2}", p.field("chapter_number"));
        let subject = p.field("subject");
        if cover {
            self.label("J U S T", 64. * K, 51. * K, 155. * K, 29.4 * K, "left", true, INK, "");
            self.label(subject, 64. * K, 88.5 * K, 224. * K, 14. * K, "left", false, GRAY, "subject");
            self.label("C H A P T E R", 525. * K, 49. * K, 114.5 * K, 10.8 * K, "right", false, GRAY, "");
            self.src.push_str("#set text(stroke: 1.05pt + rgb(\"#DFDEDB\"))\n");
            self.label(&chapter, 535. * K, 65. * K, 107. * K, 75. * K, "right", false, INK, "chapter_number");
            self.src.push_str("#set text(stroke: none)\n");
            for (x, y, angle, value) in [
                (59., 360.4, -90, format!("CHAPTER {chapter}")),
                (646., 232., 90, "JUST THE POINT".to_owned()),
            ] {
                self.place(x*K, y*K, &format!(
                    "#rotate({angle}deg,origin:top+left,reflow:false)[#text(font:(\"DejaVu Sans Mono\",{}),tracking:0.32em,size:{:.3}pt,fill:rgb(\"{GRAY}\"),{})]",
                    text(font("ui")), 10.8*K, text(&value)
                ));
            }
            self.label("(    1    ,    1    )", 374. * K, 746. * K, 98. * K, 11.5 * K, "left", true, INK, "");
            self.place(64.*K,846.*K,&format!(
                "#fitted({:.3}pt)[#text(font:(\"DejaVu Sans Mono\",{},{}),weight:700,size:{:.3}pt,fill:rgb(\"{GRAY}\"),{})]",
                576.*K, text(font("ui")), text(font("sans")), 14.1*K, text(&format!("CHAPTER {chapter} – JUST {subject}"))
            ));
            self.face = "ui-heavy";
            self.label(p.title(), 64. * K, 878. * K, 577. * K, 51. * K, "left", true, BLUE, "title");
        } else {
            self.label("J  U  S  T", 81.5 * K, 46. * K, 102. * K, 11.1 * K, "left", true, INK, "");
            // Reserve adjacent edit areas even for longer subject and subtitle combinations.
            let subject_w =
                subject.chars().map(|c| if c.is_ascii() { 5.9 } else { 8.9 }).sum::<f64>().clamp(24., 144.);
            self.label(subject, 64. * K, 64.3 * K, subject_w * K, 10. * K, "left", false, GRAY, "subject");
            self.label("—", (67. + subject_w) * K, 64.3 * K, 12. * K, 10. * K, "left", false, GRAY, "");
            self.label(
                p.field("subtitle"),
                (80. + subject_w) * K,
                64.3 * K,
                (270. - subject_w) * K,
                10. * K,
                "left",
                false,
                GRAY,
                "subtitle",
            );
            self.label(p.field("unit"), 372. * K, 66.5 * K, 212.5 * K, 11. * K, "right", false, INK, "unit");
            self.label(
                &chapter,
                591. * K,
                45. * K,
                49.6 * K,
                30.5 * K,
                "right",
                false,
                INK,
                "chapter_number",
            );
            if single {
                if let Some(slot) = s.slots.first() {
                    self.label(
                        &format!("{:02}", slot.number),
                        62. * K,
                        136. * K,
                        63. * K,
                        39. * K,
                        "left",
                        true,
                        BLUE,
                        "",
                    );
                }
                self.place(80.3*K,361.*K,&format!(
                    "#rotate(-90deg,origin:top+left,reflow:false)[#text(font:(\"DejaVu Sans Mono\",{}),tracking:0.32em,size:{:.3}pt,fill:rgb(\"#7C8DA3\"),\"JUST THE POINT\")]",
                    text(font("ui")),9.*K
                ));
                if let Some(y) = note {
                    let y = y as f64;
                    self.label("풀 이", 81. * K, (y - 6.3) * K, 32. * K, 12.2 * K, "left", true, BLUE, "");
                    self.label(
                        "다시 풀기",
                        596. * K,
                        (y - 5.8) * K,
                        48. * K,
                        10.7 * K,
                        "left",
                        false,
                        "#536980",
                        "",
                    );
                    self.label("정 답", 461. * K, 884. * K, 34. * K, 11.2 * K, "left", true, BLUE, "");
                }
            }
            for slot in s.slots.iter().filter(|_| !single) {
                self.label(
                    &format!("{:02}", slot.number),
                    slot.x * X,
                    139. * K,
                    65. * K,
                    25.5 * K,
                    "left",
                    true,
                    BLUE,
                    "",
                );
            }
            self.label("A  R  B  O  R", 64. * K, 944. * K, 75. * K, 9. * K, "left", true, INK, "");
            self.label(
                &format!("C H . {chapter}"),
                373.5 * K,
                944.5 * K,
                90. * K,
                8.7 * K,
                "left",
                false,
                BLUE,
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
