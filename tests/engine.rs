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
        if key == "anchor" {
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
