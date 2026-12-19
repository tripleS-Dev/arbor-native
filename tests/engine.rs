use arbor_native::render::{Files, font};
#[test]
fn typesetter() {
    for name in ["serif", "serif-bold", "dotum", "dotum-bold", "sans", "malgun", "ui", "ui-bold"] {
        println!("{name} = {}", font(name));
    }
    for tex in [
        r"\left(\frac{1}{8}\right)^{-\frac{2}{3}}+\sqrt[3]{27}\times 2^{-1}",
        r"\log_2(ab)",
        r"\dfrac{7}{2}",
        r"\log_{\frac{1}{2}}(x-1)>-2",
        r"\begin{cases}x &x>0\\-x&x<0\end{cases}",
        r"\lim_{x\to 0} \frac{\sin x}{x}",
        r"\text{한글}",
        r"\displaystyle\sum_{k=1}^n",
        r"\overline{AB}",
        r"\mathbb{R}",
        r"\binom{n}{r}",
        r"\quad\quad(단,\;a>0)",
        r"\begin{aligned}a&=2\\b&=3\end{aligned}",
        r"\therefore\;x \in \{1,2\}",
        r"\left\{x\ \middle|\ \int_{0}^{x} f(t)\,dt\leq f(2)x\right\}=\{0,\ a\}",
        r"\int_0^2\bigl(f(x)+g(x)\bigr)\,dx",
        r"\Bigl[\bigg\vert x\bigg\vert\Bigr]\Bigg\{a\Bigg\}",
        r"\boxed{\text{(가)}}+\boxed{\dfrac{x}{\sqrt{1+x^2}}}=\textcircled{7}",
        r"\left.\frac{\partial f}{\partial x}\right|_{x=0}",
        r"\operatorname{rank}(A)+\operatorname*{arg\,max}_x f(x)",
        r"\dbinom{n}{k}\tbinom{n}{k}\cfrac{1}{1+x}\pmod{3}",
        r"\lim\limits_{x\to 0}\!\left\langle x,y\right\rangle",
        r"\begin{pmatrix}1&2\\3&4\end{pmatrix}\begin{bmatrix}x\\y\end{bmatrix}",
        r"\begin{vmatrix}a&b\\c&d\end{vmatrix}\begin{Vmatrix}a&b\\c&d\end{Vmatrix}",
        r"\begin{array}{cc}a&b\\c&d\end{array}",
        r"\sum_{\substack{1\le i\le n\\i\ne j}}a_i",
        r"\mathscr{F}\otimes\mathbf{v}\oplus\bm{\alpha}\in\bigcap_{i=1}^n A_i",
        r"\overset{a}{=}\underset{b}{=}\xrightarrow[b]{a}\stackrel{!}{=}",
        r"\wideparen{AB}+\overleftrightarrow{CD}+\underbracket{a+b}",
        r"\text{[1, 2]}+\textbf{한글}+\textcircled{ㄱ}+\textcircled{A}",
        r"x\hspace{0.5em}y\raisebox{2pt}{z}",
        r"\textcolor{blue}{x}+\colorbox{yellow}{y}",
    ] {
        let math = arbor_native::render::math::convert(tex);
        let shape = math.as_ref().ok().map(|m| {
            Files::default()
                .compile(format!("#set page(width: 200pt, height: auto, margin: 0pt)\n$ {m} $"))
                .map(|d| d.pages()[0].frame.height().to_pt())
        });
        assert!(matches!(shape, Some(Ok(_))), r"{tex} => {math:?} {shape:?}");
    }
    let result=Files::default().compile(format!("#set page(width: 200pt, height: auto, margin: 0pt)\n#set text(font: \"{}\", lang: \"ko\", size: 11pt)\n한글 문서 $sqrt(2)$",font("serif"))).unwrap();
    assert_eq!(result.pages().len(), 1);
}
#[test]
fn braced_legacy_fonts_stop_before_the_next_term() -> anyhow::Result<()> {
    use arbor_native::render::math::convert;
    for (legacy, modern) in [
        (r"~~\angle \rm{BAC}>\dfrac{\pi}{2}", r"~~\angle \mathrm{BAC}>\dfrac{\pi}{2}"),
        (r"\overline{\rm{AB}}:\overline{\rm{AC}}=1:2", r"\overline{\mathrm{AB}}:\overline{\mathrm{AC}}=1:2"),
        (r"\rm {A}_1+\rm{B}_2=x", r"\mathrm{A}_1+\mathrm{B}_2=x"),
        (r"\bf{x}+\it{y}+\cal{Z}", r"\mathbf{x}+\mathit{y}+\mathcal{Z}"),
        (r"\tt{A}+\sf{B}+\frak{C}", r"\mathtt{A}+\mathsf{B}+\mathfrak{C}"),
    ] {
        let code = convert(legacy)?;
        assert_eq!(code, convert(modern)?, "{legacy}");
        Files::default().compile(format!("$ {code} $"))?;
        Files::default().compile(format!("$display({code})$"))?;
    }
    assert!(convert(r"{\rm AB}+x")?.starts_with("mitexupright("));
    Ok(())
}

#[test]
fn unsupported_math_is_local_and_editable() -> anyhow::Result<()> {
    use arbor_native::{
        library::Library,
        render::{Engine, math},
    };
    use typst::layout::{Frame, FrameItem};
    fn collect(frame: &Frame, text: &mut String) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(g) => collect(&g.frame, text),
                FrameItem::Text(t) => text.push_str(&t.text),
                _ => {}
            }
        }
    }
    for source in [r"\def\a{x}\a", r"\newcommand{\a}{x}", r"\usepackage{test}", r"\input{file}"] {
        assert!(math::convert(source).is_err());
    }
    assert_eq!(math::convert(r"\text{(가)}")?, r#""(가)""#);
    assert_eq!(math::convert(r"\textcircled{7}")?, "⑦");
    // Conversion succeeds here, but the second argument is absent at layout time.
    assert!(math::convert(r"\frac{x}").is_ok());
    let tmp = tempfile::tempdir()?;
    let mut d = Library::open(tmp.path())?.startup()?;
    let mut engine = Engine::default();
    let raw = r"앞부분 $\frac{x}$ 중간 $\missingcommand{y}$ 뒷부분 $\sqrt{9}$";
    d.project.regions[0].box_structure = None;
    d.project.regions[0].set_text(raw.into());
    let book = engine.compose(&d.project, &d.assets)?;
    let mut text = String::new();
    collect(&book.doc.pages()[0].frame, &mut text);
    for part in ["앞부분", r"\frac{x}", "중간", r"\missingcommand{y}", "뒷부분"] {
        assert!(text.contains(part), "{text}");
    }
    assert!(!text.contains(r"\sqrt"));
    assert_eq!(book.issues.len(), 2);
    assert!(book.issues.iter().all(|i| i.index == 0));
    assert!(book.pdf(&d.project).is_err());
    assert_eq!(d.project.regions[0].text, raw);
    d.project.regions[0].set_text(r"수정 $\frac{x}{2}+\sqrt{9}$".into());
    engine.compose(&d.project, &d.assets)?.check(&d.project)?;
    Ok(())
}

#[test]
#[ignore = "aggregate local corpus math compatibility, no document output"]
fn math_corpus() {
    use arbor_native::{archive, boxes::equations, render::math};
    use std::{
        collections::{BTreeMap, BTreeSet},
        path::Path,
    };
    fn visit(dir: &Path, all: &mut BTreeSet<String>) {
        for f in std::fs::read_dir(dir).unwrap() {
            let f = f.unwrap();
            if f.file_type().unwrap().is_dir() {
                visit(&f.path(), all);
            } else if f.path().extension().is_some_and(|s| s.eq_ignore_ascii_case("arbor")) {
                let mut z = archive::open_zip(&f.path()).unwrap();
                let p: serde_json::Value = serde_json::from_slice(
                    &archive::member(&mut z, "project.json", 64 * archive::MIB).unwrap(),
                )
                .unwrap();
                for r in p["regions"].as_array().unwrap() {
                    let s = r["text"].as_str().unwrap();
                    for m in equations(s) {
                        all.insert(s[m.inner].to_owned());
                    }
                }
            }
        }
    }
    let mut all = BTreeSet::new();
    visit(Path::new(&std::env::var("ARBOR_CORPUS").unwrap()), &mut all);
    let mut errors = BTreeMap::<String, usize>::new();
    for (i, t) in all.iter().enumerate() {
        if let Err(e) = math::convert(t).and_then(|code| {
            Files::default().compile(format!("#set page(width: 300pt,height:auto,margin:0pt)\n$ {code} $"))
        }) {
            let s = e.to_string();
            let s =
                if s.starts_with("unknown variable:") || s.len() < 58 { s } else { "conversion".to_owned() };
            *errors.entry(s).or_default() += 1;
        }
        if i % 200 == 0 {
            typst::comemo::evict(1);
        }
    }
    println!("Math errors {}/{} {:?}", errors.values().sum::<usize>(), all.len(), errors);
    assert!(errors.is_empty());
}
#[test]
fn render_and_export() -> anyhow::Result<()> {
    use arbor_native::{archive, library::Library, render::Engine};
    let dir = tempfile::tempdir()?;
    let lib = Library::open(dir.path())?;
    let d = lib.startup()?;
    let mut engine = Engine::default();
    let now = std::time::Instant::now();
    let book = engine.compose(&d.project, &d.assets)?;
    println!(
        "{} pages in {:?}, issues: {:?}, heights: {:?}",
        book.sheets.len(),
        now.elapsed(),
        book.issues,
        book.heights
    );
    let folder = std::path::PathBuf::from(
        std::env::var_os("ARBOR_QA").unwrap_or_else(|| dir.path().to_owned().into()),
    );
    std::fs::create_dir_all(&folder)?;
    for i in 0..book.sheets.len().min(3) {
        book.raster(i, 1050)?.save(folder.join(format!("sample-{}.png", i + 1)))?;
    }
    book.check(&d.project)?;
    assert_eq!(book.sheets.len(), 3);
    let pdf = book.pdf(&d.project)?;
    std::fs::write(folder.join("sample.pdf"), &pdf)?;
    let snap = lib.snapshot(&d.id, d.project.revision)?;
    snap.publish_zip(&folder.join("sample.arbor"), None)?;
    snap.publish_container(&pdf, &folder.join("sample-v2.arbor"), None)?;
    let checked = archive::read_path(&folder.join("sample-v2.arbor"))?;
    assert_eq!(checked.project.regions.len(), 12);
    Ok(())
}

#[test]
fn all_templates_lay_out_and_print() -> anyhow::Result<()> {
    use arbor_native::{library::Library, model::Region, render::Engine, templates};
    let temp = tempfile::tempdir()?;
    let lib = Library::open(temp.path())?;
    let d = lib.startup()?;
    let mut engine = Engine::default();
    let output = std::env::var_os("ARBOR_QA").map(std::path::PathBuf::from);
    for (key, preset) in templates::builtin()
        .into_iter()
        .map(|p| (p.id.clone(), Some(p)))
        .chain(templates::IDS.into_iter().map(|k| (k.into(), None)))
    {
        let mut p = d.project.clone();
        p.set_title("수학 연습");
        let n = templates::find(&key).and_then(templates::count).unwrap_or(12);
        if n > p.regions.len() {
            for index in p.regions.len()..n {
                p.regions.push(Region::new(
                    &p.pages[0].id,
                    index,
                    format!("다음 식의 값을 구하시오. $x^2+{index}$"),
                ));
            }
        }
        if preset.is_none() {
            // Keep each input shorter than the smallest fixed exam slot.
            for (i, q) in p.regions.iter_mut().enumerate() {
                q.set_text(format!("다음 식의 값을 구하시오. $2^2+{}$", i + 1));
                q.box_structure = None;
            }
        }
        templates::apply(&mut p, &key, preset)?;
        if matches!(key.as_str(), "anchor" | "anchor2") {
            p.options.anchor_sections = Some(
                [("green".into(), p.regions[4].id.clone()), ("red".into(), p.regions[8].id.clone())].into(),
            );
        }
        if key == "modern" {
            p.options.watermark = Some(true);
        }
        let book = engine.compose(&p, &d.assets)?;
        let placed = book.sheets.iter().flat_map(|pg| pg.slots.iter()).count();
        assert_eq!(placed, n, "{key}");
        for pg in &book.sheets {
            for s in &pg.slots {
                assert!(
                    s.x >= 0.
                        && s.y >= 0.
                        && s.w > 0.
                        && s.h > 0.
                        && s.x + s.w <= 2481.
                        && s.y + s.h <= 3509.,
                    "{key}: {s:?}"
                );
            }
        }
        println!("{key}: {} pages, {placed} regions, {} issues", book.sheets.len(), book.issues.len());
        if let Some(folder) = &output {
            std::fs::create_dir_all(folder)?;
            book.raster(0, 950)?.save(folder.join(format!("master-{key}.png")))?;
            if let Some(n) = book.sheets.iter().position(|page| !page.slots.is_empty())
                && n > 0
            {
                book.raster(n, 950)?.save(folder.join(format!("master-{key}-body.png")))?;
            }
        }
        book.check(&p)?;
        let pdf = book.pdf(&p)?;
        let decoded = lopdf::Document::load_mem(&pdf)?;
        assert_eq!(decoded.get_pages().len(), book.sheets.len());
    }
    Ok(())
}

#[test]
#[ignore = "read-only layout audit on local corpus, only aggregate statistics"]
fn corpus_layout() -> anyhow::Result<()> {
    use arbor_native::{archive, media::Assets, render::Engine};
    use std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    };
    fn visit(dir: &Path, all: &mut Vec<PathBuf>) -> anyhow::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let file = entry?;
            if file.file_type()?.is_dir() {
                visit(&file.path(), all)?;
            } else if file.path().extension().is_some_and(|s| s.eq_ignore_ascii_case("arbor")) {
                all.push(file.path());
            }
        }
        Ok(())
    }
    let mut paths = vec![];
    visit(Path::new(&std::env::var("ARBOR_CORPUS")?), &mut paths)?;
    assert!(!paths.is_empty());
    paths.sort();
    let mut totals = BTreeMap::<String, usize>::new();
    let mut errors = BTreeMap::<String, usize>::new();
    let (mut composed, mut regions, mut pages, mut printable) = (0, 0, 0, 0);
    let mut pdf_pages = 0;
    for (seq, path) in paths.iter().enumerate() {
        let checked = archive::read_path(path)?;
        let p = checked.project;
        let assets = Assets::open(path, vec![])?;
        let category = p.template_id().to_owned();
        *totals.entry(category.clone()).or_default() += 1;
        if let Ok(book) = Engine::default().compose(&p, &assets) {
            composed += 1;
            regions += p.regions.len();
            pages += book.sheets.len();
            if book.check(&p).is_ok() {
                // Verify that passing preflight corresponds to a usable print
                // file. Keep all private corpus output in memory.
                let bytes = book.pdf(&p)?;
                let pdf = lopdf::Document::load_mem(&bytes)?;
                let count = pdf.get_pages().len();
                assert_eq!(count, book.sheets.len(), "PDF page count mismatch for #{seq}");
                if let Ok(names) = pdf.catalog()?.get_deref(b"Names", &pdf) {
                    assert!(!names.as_dict()?.has(b"EmbeddedFiles"));
                }
                pdf_pages += count;
                printable += 1;
            }
            if let Err(e) = p.validate_output() {
                println!("#{seq} {category}: {e} ({} regions)", p.regions.len());
                *errors.entry("document validation".into()).or_default() += 1;
            }
            for issue in &book.issues {
                let label = if issue.message.contains("아래 여백") {
                    "height"
                } else if issue.message.contains("단 너비") {
                    "width"
                } else if issue.message.contains("조건 박스") {
                    "box review"
                } else if issue.message.contains("그림") {
                    "image"
                } else if issue.message.contains("수식") {
                    "math"
                } else {
                    "other"
                };
                let slot = book.locate(issue.index).unwrap().1;
                let q = &p.regions[issue.index];
                println!(
                    "#{seq} {category} q={} flags={} has_source={} chars={} rows={} figures={} eq={} need={:.0} / {:.0} ({:.3})",
                    issue.index + 1,
                    label,
                    q.has_source(),
                    q.text.chars().count(),
                    q.text.lines().count(),
                    q.text.matches("![").count(),
                    q.text.matches('$').count() / 2,
                    book.heights[issue.index],
                    slot.h,
                    slot.h / book.heights[issue.index]
                );
                *errors.entry(format!("{category} {label}")).or_default() += 1;
            }
        } else {
            *errors.entry(format!("{category} failed")).or_default() += 1;
        }
        if seq % 20 == 19 {
            println!("{} processed", seq + 1);
        }
    }
    println!(
        "{composed}/{} composed, {printable} PDFs ({pdf_pages} pages), {regions} questions, {pages} sheets, by template {totals:?}, checks {errors:?}",
        paths.len()
    );
    assert_eq!(composed, paths.len());
    Ok(())
}

#[test]
fn rich_text_print_and_stale_slot_safety() -> anyhow::Result<()> {
    use arbor_native::{library::Library, render::Engine};
    use serde_json::json;
    let temp = tempfile::tempdir()?;
    let d = Library::open(temp.path())?.startup()?;
    let mut p = d.project;
    p.regions[0].set_text(
        "다음 **굵은 글자**와 <u>밑줄</u>, *강조*를 살펴보시오.\n(가) $x>0$이다.\n(나) $x^2=4$이다.".into(),
    );
    p.regions[1].box_structure = None;
    p.regions[1].set_text(
        "표를 보고 답하시오.\n\n| 구분 | A | B |\n| --- | --- | --- |\n| 빈도 | $2$ | $3$ |".into(),
    );
    p.regions[3].set_text(
        "다음 식의 값을 구하시오.\n$$\\frac{\\sqrt{16}+5}{3}$$\n① $1$  ② $2$  ③ $3$  ④ $4$  ⑤ $5$".into(),
    );
    let mut e = Engine::default();
    let first = e.compose(&p, &d.assets)?;
    first.check(&p)?;
    for (i, style) in [
        json!({"italic":true,"underline":true,"bold":true,"align":"justify"}),
        json!({"underline":true,"color":"#137453","align":"center"}),
        json!({"italic":true,"font":"sans","align":"right"}),
        json!({"bold":true,"italic":true,"size":12.1,"line":1.6}),
    ]
    .into_iter()
    .enumerate()
    {
        p.regions[i].info.style = style.as_object().unwrap().clone();
    }
    let styled = e.compose(&p, &d.assets)?;
    if let Some(folder) = std::env::var_os("ARBOR_QA") {
        styled.raster(0, 1200)?.save(std::path::PathBuf::from(folder).join("rich-style.png"))?;
    }
    assert_eq!(styled.sheets.len(), first.sheets.len());
    styled.check(&p)?;
    assert_ne!(styled.hashes[0], first.hashes[0]);
    assert_eq!(styled.hashes[1..], first.hashes[1..]);
    let decoded = lopdf::Document::load_mem(&styled.pdf(&p)?)?;
    assert_eq!(decoded.get_pages().len(), styled.sheets.len());
    let (_, slot) = first.locate_id(&p.regions[0].id).unwrap();
    assert_eq!(first.index_in(&p, slot), Some(0));
    p.regions.swap(0, 6);
    assert_eq!(first.index_in(&p, slot), Some(6));
    p.regions.remove(6);
    assert_eq!(first.index_in(&p, slot), None);
    Ok(())
}

#[test]
fn saved_math_lines_drive_preview_and_pdf() -> anyhow::Result<()> {
    use arbor_native::{boxes::equations, library::Library, render::Engine};
    let temp = tempfile::tempdir()?;
    let lib = Library::open(temp.path())?;
    let mut d = lib.startup()?;
    let mut engine = Engine::default();
    let mut heights = Vec::new();
    for (raw, expected) in [
        ("함수 $x$의 값", vec![false]),
        ("함수 $$x$$의 값", vec![false]),
        (r"함수 \[x\]의 값", vec![false]),
        ("함수\n$x$\n의 값", vec![true]),
        ("함수\n$$x$$\n의 값", vec![true]),
        ("함수\n$x$， $y$；\\(z\\)、$a$\n의 값", vec![true; 4]),
        ("$f(x)$를 $g(x)$", vec![false; 2]),
        ("(가) $$x$$\n(나) $y$", vec![false; 2]),
        ("함수 $f(x)=x^3+ax^2+bx+c+d+e$의 값", vec![false]),
        ("함수\n$x$\n$y$를 $z$\n\\[a\n+b\\]", vec![true, false, false, true]),
    ] {
        assert_eq!(equations(raw).iter().map(|m| m.block).collect::<Vec<_>>(), expected, "{raw}");
        let q = &mut d.project.regions[0];
        q.box_structure = None;
        q.set_text(raw.into());
        let book = engine.compose(&d.project, &d.assets)?;
        book.check(&d.project)?;
        heights.push(book.heights[0]);
        assert_eq!(d.project.regions[0].text, raw);
        assert!(book.pdf(&d.project)?.starts_with(b"%PDF"));
    }
    assert_eq!(heights[0], heights[1]);
    assert_eq!(heights[1], heights[2]);
    assert!(heights[3] > heights[0]);
    assert_eq!(heights[3], heights[4]);
    assert!(heights[5] < heights[3] * 1.2);
    Ok(())
}

#[test]
fn just2_and_anchor2_watermark_only_on_body_pages() -> anyhow::Result<()> {
    use arbor_native::{library::Library, model::Region, render::Engine, templates};
    let dir = tempfile::tempdir()?;
    let doc = Library::open(dir.path())?.create("Watermark", false)?;
    let mut p = doc.project;
    p.regions = vec![Region::new(&p.pages[0].id, 0, "1 + 2".into())];
    let mut engine = Engine::default();
    for id in ["just2", "anchor2"] {
        templates::apply(&mut p, id, None)?;
        let default = engine.compose(&p, &doc.assets)?;
        p.options.watermark = Some(false);
        let off = engine.compose(&p, &doc.assets)?;
        for (i, sheet) in default.sheets.iter().enumerate() {
            let a = default.raster(i, 352)?;
            let b = off.raster(i, 352)?;
            assert_eq!(a == b, sheet.kind.starts_with("divider"), "{id} page {i}");
        }
    }
    Ok(())
}

#[test]
fn just2_legacy_layout_and_chapter_fields_survive_template_changes() -> anyhow::Result<()> {
    use arbor_native::{library::Library, model::Project, render::layout::arrange, templates};
    let dir = tempfile::tempdir()?;
    let lib = Library::open(dir.path())?;
    let mut p = lib.startup()?.project.clone();
    templates::apply(&mut p, "just2", None)?;
    p.fields.remove("per_page");
    p.fields.insert("chapter_number".into(), "07".into());
    p.fields.insert("subject".into(), "미적분".into());
    let mut json = serde_json::to_value(&p)?;
    json["events"] = serde_json::json!([]);
    json["template"] = serde_json::from_slice(templates::asset("just2/versions/1.json").unwrap())?;
    let (mut restored, _) = Project::read(json)?;
    assert_eq!(restored.field("per_page"), "2문항");
    restored.fields.insert("per_page".into(), " 2문항 ".into());
    restored.validate()?;
    assert_eq!(arrange(&restored, &[])[1].slots.len(), 2);
    for id in ["anchor2", "just2", "anchor"] {
        templates::apply(&mut restored, id, None)?;
        assert_eq!(restored.field("chapter_number"), "07");
        assert_eq!(restored.field("subject"), "미적분");
    }
    Ok(())
}

#[test]
fn just2_cover_fields_and_odd_last_page() -> anyhow::Result<()> {
    use arbor_native::{library::Library, model::Region, render::Engine, templates};
    let dir = tempfile::tempdir()?;
    let lib = Library::open(dir.path())?;
    let doc = lib.create("극한, 그 시작과 끝", false)?;
    let mut p = doc.project;
    p.regions = (0..3).map(|i| Region::new(&p.pages[0].id, i, "값을 구하시오.".into())).collect();
    templates::apply(&mut p, "just2", None)?;
    assert_eq!(p.field("subject"), "수학2");
    assert_eq!(p.field("chapter_number"), "01");
    assert_eq!(p.field("per_page"), "1문항");
    assert_eq!(p.settings.style.font, "serif");
    let mut engine = Engine::default();
    let single = engine.compose(&p, &doc.assets)?;
    single.check(&p)?;
    assert_eq!(single.sheets.len(), 4);
    for (i, sheet) in single.sheets.iter().enumerate().skip(1) {
        assert_eq!(sheet.body, i);
        assert_eq!(sheet.slots.len(), 1);
        assert_eq!(sheet.slots[0].number, i);
        assert!(sheet.slots[0].w > 1500.);
    }
    let short = single.raster(1, 705)?;
    p.regions[0].set_text(vec!["충분한 풀이 공간을 확보합니다."; 21].join("\n"));
    let long = engine.compose(&p, &doc.assets)?;
    long.check(&p)?;
    let band = |image: &image::RgbaImage| image::imageops::crop_imm(image, 62, 397, 68, 16).to_image();
    assert_ne!(band(&short), band(&long.raster(1, 705)?));
    p.regions[0].set_text("값을 구하시오.".into());
    p.fields.insert("per_page".into(), "2문항".into());
    let book = engine.compose(&p, &doc.assets)?;
    book.check(&p)?;
    let shape: Vec<_> = book.sheets.iter().map(|s| (s.kind.as_str(), s.body, s.slots.len())).collect();
    assert_eq!(shape, [("divider", 0, 0), ("body", 1, 2), ("body", 2, 1)]);
    let positions: Vec<_> =
        book.sheets.iter().flat_map(|s| s.slots.iter().map(|q| (q.number, q.col))).collect();
    assert_eq!(positions, [(1, 0), (2, 1), (3, 0)]);
    assert_eq!(book.sheets[2].slots[0].w, book.sheets[1].slots[0].w);
    p.fields.insert("per_page".into(), "1문항".into());
    assert_eq!(engine.compose(&p, &doc.assets)?.raster(1, 705)?, short);
    for (key, value) in
        [("subject", "미적분"), ("chapter_number", "7"), ("unit", "미분법"), ("subtitle", "심화 연습")]
    {
        p.fields.insert(key.into(), value.into());
    }
    p.set_title("함수의 극한과 연속");
    let revised = engine.compose(&p, &doc.assets)?;
    revised.check(&p)?;
    for (i, hits) in revised.fields.iter().enumerate() {
        let has = |key: &str, val: &str| hits.iter().any(|h| h.field == key && h.displayed == val);
        assert!(has("chapter_number", "07") && has("subject", "미적분"));
        if i == 0 {
            assert!(has("title", p.title()));
        } else {
            assert!(has("subtitle", "심화 연습") && has("unit", "미분법"));
        }
    }
    Ok(())
}

#[test]
fn anchor_single_column_choices_use_equal_tracks() -> anyhow::Result<()> {
    use arbor_native::{
        library::Library,
        model::Region,
        render::{Engine, layout::X},
        templates,
    };
    use typst::layout::{Frame, FrameItem};

    fn marks(frame: &Frame, left: f64, out: &mut Vec<f64>) {
        for (pos, item) in frame.items() {
            let x = left + pos.x.to_pt();
            match item {
                FrameItem::Group(g) => marks(&g.frame, x + g.transform.tx.to_pt(), out),
                FrameItem::Text(t) if t.text.starts_with(['①', '②', '③', '④', '⑤']) => out.push(x),
                _ => {}
            }
        }
    }
    let dir = tempfile::tempdir()?;
    let lib = Library::open(dir.path())?;
    let doc = lib.create("선택지 간격", false)?;
    let mut p = doc.project;
    let choices = [
        "① 1 ② 2 ③ 3 ④ 4 ⑤ 5",
        r"① $\frac14$ ② $\frac12$ ③ $\frac34$ ④ $1$ ⑤ $\frac54$",
        r"① $-3-2\sqrt2$ ② $-2-2\sqrt2$ ③ $-3-\sqrt2$ ④ $-2-\sqrt2$ ⑤ $-1-\sqrt2$",
        "① ㄱ ② ㄴ ③ ㄱ, ㄷ ④ ㄴ, ㄷ ⑤ ㄱ, ㄴ, ㄷ",
    ];
    p.regions = (0..1 + 2 * choices.len())
        .map(|i| {
            Region::new(
                &p.pages[0].id,
                i,
                format!("값을 구하시오.\n{}", choices[i.saturating_sub(1) % choices.len()]),
            )
        })
        .collect();
    p.options.anchor_sections = Some(
        [("green".into(), p.regions[1].id.clone()), ("red".into(), p.regions[1 + choices.len()].id.clone())]
            .into(),
    );
    let mut engine = Engine::default();
    for id in ["anchor", "anchor2"] {
        templates::apply(&mut p, id, None)?;
        let book = engine.compose(&p, &doc.assets)?;
        book.check(&p)?;
        for (idx, page) in
            book.sheets.iter().enumerate().filter(|(_, s)| matches!(s.kind.as_str(), "green" | "red"))
        {
            let slot = &page.slots[0];
            let mut xs = vec![];
            marks(&book.doc.pages()[idx].frame, 0., &mut xs);
            assert_eq!(xs.len(), 5);
            let pitch = (slot.w * X + 0.65 * p.settings.style.size) / 5.;
            for (i, x) in xs.iter().enumerate() {
                let expected = slot.x * X + i as f64 * pitch;
                assert!(
                    (x - expected).abs() < 0.05,
                    "{id} {} {}: {xs:?}, expected pitch {pitch}",
                    page.kind,
                    slot.number
                );
            }
        }
    }
    Ok(())
}

#[test]
fn anchor2_preserves_chapter_and_stage_boundaries() -> anyhow::Result<()> {
    use arbor_native::{library::Library, model::Region, render::Engine, templates};
    let dir = tempfile::tempdir()?;
    let lib = Library::open(dir.path())?;
    let doc = lib.create("극한, 그 시작과 끝", false)?;
    let mut p = doc.project;
    p.regions = (0..5).map(|i| Region::new(&p.pages[0].id, i, "값을 구하시오.".into())).collect();
    templates::apply(&mut p, "anchor", None)?;
    p.fields.insert("chapter_number".into(), "02".into());
    p.fields.insert("subject".into(), "수학2".into());
    let fields = p.fields.clone();
    p.options.anchor_sections =
        Some([("green".into(), p.regions[3].id.clone()), ("red".into(), p.regions[4].id.clone())].into());
    templates::apply(&mut p, "anchor2", None)?;
    assert_eq!(p.fields, fields);
    assert_eq!(p.settings.style.font, "serif");
    let mut engine = Engine::default();
    let book = engine.compose(&p, &doc.assets)?;
    book.check(&p)?;
    let shape: Vec<_> = book.sheets.iter().map(|s| (s.kind.as_str(), s.body, s.slots.len())).collect();
    assert_eq!(
        shape,
        [
            ("divider_blue", 0, 0),
            ("blue", 1, 2),
            ("blue", 2, 1),
            ("divider_green", 0, 0),
            ("green", 3, 1),
            ("divider_red", 0, 0),
            ("red", 4, 1),
        ]
    );
    assert_eq!(book.sheets[2].slots[0].number, 3);
    for i in [4, 6] {
        assert_eq!(book.sheets[i].slots[0].number, 1);
    }
    for hits in &book.fields {
        for key in ["subject", "title", "chapter_number"] {
            assert!(hits.iter().any(|h| h.field == key));
        }
    }
    // Long questions must move the note, even when the sheet count doesn't change.
    let before = book.raster(4, 705)?;
    p.regions[3].set_text(vec!["값을 구하시오."; 20].join("\n"));
    let long = engine.compose(&p, &doc.assets)?;
    long.check(&p)?;
    let after = long.raster(4, 705)?;
    let band = |image: &image::RgbaImage| image::imageops::crop_imm(image, 100, 542, 450, 12).to_image();
    assert_ne!(band(&before), band(&after));
    templates::apply(&mut p, "anchor", None)?;
    assert_eq!(p.fields, fields);
    Ok(())
}

#[test]
fn full_column_layouts() -> anyhow::Result<()> {
    use arbor_native::{library::Library, model::Region, render::layout::arrange, templates};
    let temp = tempfile::tempdir()?;
    let lib = Library::open(temp.path())?;
    let doc = lib.startup()?;
    for key in ["classic", "prop_axis", "node_bridge_test", "survival_factum", "survival_just_core_final"] {
        let mut p = doc.project.clone();
        // Leave four normal-flow questions before the mandatory AXIS tail.
        p.settings.manual_order = key == "prop_axis";
        let n = templates::find(key).and_then(templates::count).unwrap_or(if key == "prop_axis" {
            10
        } else {
            4
        });
        p.regions = (0..n).map(|i| Region::new(&p.pages[0].id, i, "x".into())).collect();
        templates::apply(&mut p, key, (key == "classic").then(Default::default))?;
        for (flags, expected) in [
            (&[][..], vec![0, 0, 1, 1]),
            (&[0][..], vec![0, 1, 1]),
            (&[2][..], vec![0, 0, 1]),
            (&[0, 1][..], vec![0, 1]),
            (&[1][..], vec![0, 1]),
        ] {
            for (i, q) in p.regions.iter_mut().enumerate() {
                q.set_full_column(flags.contains(&i));
            }
            let saved = serde_json::to_vec(&p)?;
            let restored = serde_json::from_slice(&saved)?;
            let pages = arrange(&restored, &vec![250.; n]);
            let first = &pages[0].slots;
            assert_eq!(first.iter().map(|s| s.col).collect::<Vec<_>>(), expected, "{key} {flags:?}");
            let slots: Vec<_> = pages.iter().flat_map(|s| &s.slots).collect();
            assert_eq!(slots.iter().map(|s| s.index).collect::<Vec<_>>(), (0..n).collect::<Vec<_>>());
            for &i in flags {
                assert!(slots[i].h > 2300., "{key} {i}");
            }
        }
    }
    Ok(())
}

#[test]
fn full_column_uses_vacant_slots_in_partial_exams() -> anyhow::Result<()> {
    use arbor_native::{library::Library, model::Region, render::layout::arrange, templates};
    let temp = tempfile::tempdir()?;
    let lib = Library::open(temp.path())?;
    for id in ["survival_factum", "survival_just_core_final"] {
        let mut p = lib.startup()?.project.clone();
        let n = templates::count(templates::find(id).unwrap()).unwrap();
        p.regions = (0..n).map(|i| Region::new(&p.pages[0].id, i, "x".into())).collect();
        templates::apply(&mut p, id, None)?;
        let normal = arrange(&p, &[]);
        let bottom = &normal[0].slots[1];
        p.regions.truncate(1);
        p.regions[0].set_full_column(true);
        let pages = arrange(&p, &[]);
        let full = &pages[0].slots[0];
        assert_eq!(full.y + full.h, bottom.y + bottom.h);
        assert_eq!(pages.iter().flat_map(|s| &s.slots).count(), 1);
    }
    Ok(())
}

#[test]
fn full_column_continues_across_originals() -> anyhow::Result<()> {
    use arbor_native::{library::Library, model::Region, render::layout::arrange, templates};
    let temp = tempfile::tempdir()?;
    let lib = Library::open(temp.path())?;
    let mut p = lib.startup()?.project.clone();
    let source = p.pages[0].clone();
    p.pages = (0..6)
        .map(|i| {
            let mut page = source.clone();
            page.id = format!("source-{i}");
            page
        })
        .collect::<Vec<_>>()
        .into();
    p.regions = (0..21).map(|i| Region::new(&p.pages[i / 4].id, i, "x".into())).collect();
    templates::apply(&mut p, "prop_axis", None)?;
    p.regions[9].set_full_column(true);
    p.regions[18].set_full_column(true);
    let pages = arrange(&p, &[350.; 21]);
    assert_eq!(pages.len(), 8);
    assert_eq!(
        pages.iter().flat_map(|page| &page.slots).map(|s| s.number).collect::<Vec<_>>(),
        (1..=21).collect::<Vec<_>>()
    );
    assert_eq!(
        pages[3].slots.iter().map(|s| (s.number, s.col)).collect::<Vec<_>>(),
        [(11, 0), (12, 0), (13, 1), (14, 1)]
    );
    assert_eq!(
        pages[4..].iter().flat_map(|page| &page.slots).map(|s| (s.number, s.col)).collect::<Vec<_>>(),
        [(15, 0), (16, 1), (17, 0), (18, 1), (19, 0), (20, 1), (21, 0)]
    );
    assert_eq!(pages[4].slots.len(), 2);
    assert_eq!(pages[7].slots[0].x, pages[4].slots[0].x);
    use arbor_native::render::layout::full_column_default;
    assert!(!full_column_default(&p, 14));
    assert!(full_column_default(&p, 15));
    p.regions[15].set_full_column_override(Some(false));
    let restored = serde_json::from_slice(&serde_json::to_vec(&p)?)?;
    let changed = arrange(&restored, &[350.; 21]);
    assert_eq!(
        changed[4].slots.iter().map(|s| (s.number, s.col)).collect::<Vec<_>>(),
        [(15, 0), (16, 0), (17, 1)]
    );
    Ok(())
}

#[test]
fn axis_essay_breaks_and_tail() -> anyhow::Result<()> {
    use arbor_native::{library::Library, model::Region, render::layout::arrange, templates};
    let temp = tempfile::tempdir()?;
    let lib = Library::open(temp.path())?;
    let mut doc = lib.startup()?;
    let p = &mut doc.project;
    p.settings.manual_order = true;
    p.regions = (0..14).map(|i| Region::new(&p.pages[0].id, i, "x".into())).collect();
    templates::apply(p, "prop_axis", None)?;
    p.regions[11].text = "12. [서술형 1] 풀이를 쓰시오.".into();
    for (start, counts, first) in
        [("0", vec![4, 4, 2, 1, 2, 1], 4), ("7", vec![4, 2, 2, 2, 2, 2], 2), ("1", vec![2; 7], 0)]
    {
        p.fields.insert("essay_start".into(), start.into());
        let pages = arrange(p, &[350.; 14]);
        assert_eq!(pages.iter().map(|s| s.slots.len()).collect::<Vec<_>>(), counts);
        assert_eq!(pages[first].section, "서술형 문항");
        if start == "7" {
            assert!(arbor_native::render::layout::full_column_default(p, 6));
            for q in &mut p.regions[6..8] {
                q.set_full_column_override(Some(false));
            }
            let changed = arrange(p, &[350.; 14]);
            assert_eq!(changed[first].section, "서술형 문항");
            assert_eq!(
                changed[first].slots.iter().map(|s| (s.number, s.col)).collect::<Vec<_>>(),
                [(7, 0), (8, 0), (9, 1)]
            );
            for q in &mut p.regions[6..8] {
                q.set_full_column_override(None);
            }
        }
        assert_eq!(pages.iter().filter(|s| !s.section.is_empty()).count(), 1);
        assert_eq!(
            pages.iter().flat_map(|s| &s.slots).map(|s| s.index).collect::<Vec<_>>(),
            (0..14).collect::<Vec<_>>()
        );
    }
    Ok(())
}

#[test]
fn full_column_archive_round_trip() -> anyhow::Result<()> {
    use arbor_native::{archive, library::Library, render::Engine, templates};
    let temp = tempfile::tempdir()?;
    let lib = Library::open(temp.path())?;
    let mut doc = lib.startup()?;
    templates::apply(&mut doc.project, "classic", Some(Default::default()))?;
    doc.project.regions[0].set_full_column(true);
    doc.project.regions[1].set_full_column(true);
    let saved = lib.save_input(&doc.id, &doc.project, None)?;
    let mut engine = Engine::default();
    let book = engine.compose(&saved, &doc.assets)?;
    let path = temp.path().join("long.arbor");
    lib.snapshot(&doc.id, saved.revision)?.publish_container(&book.pdf(&saved)?, &path, None)?;
    let mut reopened = archive::read_path(&path)?.project;
    assert!(reopened.regions[0].full_column() && reopened.regions[1].full_column());
    assert_eq!(engine.compose(&reopened, &doc.assets)?.sheets[0].slots.len(), 2);
    for q in &mut reopened.regions {
        q.set_full_column(false);
        assert!(!q.extra.contains_key("arbor_full_column"));
    }
    assert_eq!(engine.compose(&reopened, &doc.assets)?.sheets[0].slots.len(), 4);
    Ok(())
}

#[test]
fn axis_choices_keep_fraction_labels_on_the_same_line() -> anyhow::Result<()> {
    use arbor_native::{library::Library, model::Region, render::Engine, templates};
    use typst::layout::{Frame, FrameItem};
    fn marks(frame: &Frame, top: f64, rows: &mut Vec<f64>) {
        for (pos, item) in frame.items() {
            let y = top + pos.y.to_pt();
            match item {
                FrameItem::Group(g) => marks(&g.frame, y + g.transform.ty.to_pt(), rows),
                FrameItem::Text(t) if t.text.starts_with(['①', '②', '③', '④', '⑤']) => rows.push(y),
                _ => {}
            }
        }
    }
    let dir = tempfile::tempdir()?;
    let lib = Library::open(dir.path())?;
    let doc = lib.create("2027학년도 S2_H2", false)?;
    let mut p = doc.project;
    let fractions = r"① $\dfrac{3\sqrt{6}}{2}$ ② $\dfrac{13\sqrt{6}}{8}$ ③ $\dfrac{7\sqrt{6}}{4}$

④ $\dfrac{15\sqrt{6}}{8}$ ⑤ $2\sqrt{6}$";
    p.regions = (0..19).map(|i| Region::new(&p.pages[0].id, i, "문항".into())).collect();
    templates::apply(&mut p, "prop_axis", None)?;
    let mut engine = Engine::default();
    let mixed = fractions.replace("\n\n", " ");
    let long = format!("① ${}$ ② 1 ③ 2 ④ 3 ⑤ 4", "x+".repeat(24) + "1");
    for (choices, columns) in [
        (fractions, 3),
        (mixed.as_str(), 3),
        ("① 1 ② 2 ③ 3\n\n④ 4 ⑤ 5", 5),
        ("①1②2③3④4⑤5", 5),
        ("①\n1\n②\n2\n③\n3\n④\n4\n⑤\n5", 5),
        (
            "① 가나다\n라마바사아 ② 가나다 라마바사아 ③ 가나다 라마바사아 ④ 가나다 라마바사아 ⑤ 가나다 라마바사아",
            2,
        ),
        ("① 가나다라마바 사아자차카타 ② 2 ③ 3 ④ 4 ⑤ 5", 1),
        (long.as_str(), 1),
    ] {
        let source = format!("길이는?\n\n{choices}");
        p.regions[18].text = source.clone();
        let book = engine.compose(&p, &doc.assets)?;
        book.check(&p)?;
        assert_eq!(p.regions[18].text, source);
        let mut rows = Vec::new();
        let page = book.sheets.iter().position(|sheet| sheet.slots.iter().any(|s| s.index == 18)).unwrap();
        marks(&book.doc.pages()[page].frame, 0., &mut rows);
        assert_eq!(rows.len(), 5, "{choices}");
        for i in 1..5 {
            let delta = rows[i] - rows[i - 1];
            assert!(
                if i % columns == 0 { delta > 10. } else { delta.abs() < 0.1 },
                "{choices} expected {columns} columns, got {rows:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn axis_fields_survive_template_switch() -> anyhow::Result<()> {
    use arbor_native::{library::Library, templates};
    let temp = tempfile::tempdir()?;
    let mut p = Library::open(temp.path())?.startup()?.project;
    p.regions = vec![arbor_native::model::Region::new(&p.pages[0].id, 0, "x".into())];
    templates::apply(&mut p, "prop_axis", None)?;
    p.fields.insert("code".into(), "SS-02".into());
    p.fields.insert("series".into(), "Series B".into());
    templates::apply(&mut p, "classic", Some(Default::default()))?;
    p = serde_json::from_slice(&serde_json::to_vec(&p)?)?;
    templates::apply(&mut p, "prop_axis", None)?;
    assert_eq!(p.field("code"), "SS-02");
    assert_eq!(p.field("series"), "Series B");
    let pages = arbor_native::render::layout::arrange(&p, &vec![350.; p.regions.len()]);
    assert!(pages[0].slots[0].y >= 809.);
    Ok(())
}
