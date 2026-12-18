//! Deterministic, offline release checks. No document corpus is required.
use anyhow::{Context, Result, ensure};
use arbor_native::render::{Files, font, math};
use std::collections::{BTreeMap, BTreeSet};
use typst::layout::{Frame, FrameItem};
use typst_layout::PagedDocument;

fn print_formula(tex: &str) -> Result<PagedDocument> {
    Files::default().compile(format!(
        "#set page(width:auto, height:auto, margin: 0pt)\n#set text(font: \"{}\", size: 10pt, lang: \"ko\")\n{}",
        font("serif"), math::display(tex)?
    ))
}

fn visible_text(frame: &Frame, text: &mut String) -> Result<()> {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(group) => visible_text(&group.frame, text)?,
            FrameItem::Text(run) => {
                ensure!(run.glyphs.iter().all(|g| g.id != 0), "missing glyph in {}", run.text);
                text.push_str(&run.text);
            }
            _ => {}
        }
    }
    Ok(())
}

fn check_frame(doc: &PagedDocument) -> Result<String> {
    ensure!(doc.pages().len() == 1, "unexpected page count");
    let frame = &doc.pages()[0].frame;
    let (w, h) = (frame.width().to_pt(), frame.height().to_pt());
    ensure!(w > 0. && w < 10000. && h > 0. && h < 5000., "invalid size {w} x {h}");
    let mut text = String::new();
    visible_text(frame, &mut text)?;
    Ok(text)
}

fn check_generated(doc: &PagedDocument) -> Result<()> {
    let text = check_frame(doc)?;
    // Every generated expression has a trailing 9. A successful compile
    // alone can hide a swallowed argument, notably after a font declaration.
    ensure!(text.contains('9'), "trailing term lost: {text}");
    Ok(())
}

fn atoms() -> Vec<String> {
    let mut terms = Vec::new();
    for command in [
        "rm",
        "bf",
        "it",
        "tt",
        "cal",
        "frak",
        "sf",
        "mathrm",
        "mathbf",
        "mathit",
        "mathsf",
        "mathtt",
        "mathbb",
        "mathcal",
        "mathfrak",
        "mathscr",
        "boldsymbol",
        "bm",
        "operatorname",
        "overline",
        "underline",
        "widehat",
        "widetilde",
        "vec",
        "overrightarrow",
        "overleftrightarrow",
        "wideparen",
        "underbrace",
        "overbrace",
        "underbracket",
        "overbracket",
        "boxed",
        "fbox",
        "hat",
        "bar",
        "dot",
        "ddot",
        "tilde",
        "check",
        "breve",
        "cancel",
        "bcancel",
        "xcancel",
    ] {
        terms.push(format!(r"\{command}{{AB}}"));
    }
    for command in ["rm", "bf", "it", "tt", "cal", "frak", "sf"] {
        terms.push(format!(r"{{\{command} AB}}"));
        terms.push(format!(r"{{\{command} A+{{B}}+C}}"));
        terms.push(format!(r"\{command} {{X_1}}"));
    }
    for command in ["frac", "dfrac", "tfrac", "cfrac", "binom", "dbinom", "tbinom", "overset", "underset"] {
        terms.push(format!(r"\{command}{{a+1}}{{b}}"));
    }
    for env in ["matrix", "pmatrix", "bmatrix", "Bmatrix", "vmatrix", "Vmatrix", "smallmatrix"] {
        terms.push(format!(r"\begin{{{env}}}a&b\\c&d\end{{{env}}}"));
    }
    for size in ["big", "Big", "bigg", "Bigg"] {
        for (left, right) in [
            ("(", ")"),
            ("[", "]"),
            (r"\{", r"\}"),
            (r"\langle", r"\rangle"),
            (r"\lfloor", r"\rfloor"),
            (r"\lceil", r"\rceil"),
            (r"\llbracket", r"\rrbracket"),
            (r"\lvert", r"\rvert"),
            (r"\lVert", r"\rVert"),
        ] {
            terms.push(format!(r"\{size}l{left} x \{size}r{right}"));
        }
    }
    for style in ["displaystyle", "textstyle", "scriptstyle", "scriptscriptstyle"] {
        terms.push(format!(r"\{style}{{\frac{{1}}{{2}}}}"));
        terms.push(format!(r"{{\{style} x+{{y}}+z}}"));
    }
    terms.extend(
        [
            r"\text{(가)}",
            r"\text{[1, 2]}",
            r"\textbf{조건}",
            r"\textcircled{7}",
            r"\textcircled{ㄱ}",
            r"\boxed{\text{(나)}}",
            r"\sqrt{2}",
            r"\sqrt[3]{x+1}",
            r"\sqrt{\frac{a}{b}}",
            r"\left. f(x)\right|_0^1",
            r"\left\langle x\right.",
            r"\left. x\right\rangle",
            r"\left\lfloor x\right\rceil",
            r"\left\langle x\middle|y\right\rangle",
            r"\left\{x\middle\vert x>0\right\}",
            r"\left\{x\middle|x>0\right\}",
            r"\left\lVert x\right\rVert",
            r"\left\lfloor x\right\rfloor",
            r"\left\lceil x\right\rceil",
            r"\left|x\right|",
            r"\sum_{i=1}^n a_i",
            r"\prod_{k=1}^m b_k",
            r"\lim_{x\to0}\frac{\sin x}{x}",
            r"\int_a^b f(t)\,dt",
            r"\displaystyle\int_0^1 x\,dx",
            r"\log_2 x",
            r"\ln x",
            r"\sin^2 x",
            r"\cos\theta",
            r"\tan\alpha",
            r"\arcsin t",
            r"\exp x",
            r"\max\{a,b\}",
            r"\triangle ABC",
            r"\angle\rm{BAC}",
            r"\overline{\rm{AB}}",
            r"\vec{a}\cdot\vec{b}",
            r"\mathbb{R}\cap A",
            r"\bigcup_{i=1}^n A_i",
            r"\bigcap_{i=1}^n B_i",
            r"\partial x",
            r"\binom nk",
            r"\frac12",
            r"\pi",
            r"\infty",
            r"\sigma",
            r"\ell",
            r"\varphi",
            r"\Delta",
            r"\begin{cases}x&x>0\\0&x\le0\end{cases}",
            r"\begin{aligned}x&=a\\y&=b\end{aligned}",
            r"\overset{\frown}{AB}",
            r"\xrightarrow[b]{a}",
            r"\textcolor{blue}{x}",
            r"\mathbf{v}_1",
        ]
        .map(str::to_owned),
    );
    terms
}

fn combinations() -> BTreeSet<String> {
    let mut cases = BTreeSet::new();
    for term in atoms() {
        for wrapper in [
            "@",
            r"\sqrt{@}",
            r"\sqrt[3]{@}",
            r"\frac{@}{1+x}",
            r"\dfrac{a}{@}",
            r"\left(@\right)",
            r"\left\{x\middle| x<@\right\}",
            r"\boxed{@}",
            r"\overline{@}",
            r"x^{@}",
            r"a_{@}",
            r"\sum_{i=1}^{n}\bigl(@\bigr)",
            r"\int_0^1\left[@\right]\,dx",
            r"\begin{pmatrix}@&b\\c&1\end{pmatrix}",
            r"\begin{cases}@&x>0\\0&x\leq0\end{cases}",
            r"\frac{\sqrt{1+\left(@\right)^2}}{\sqrt[3]{b+c}}",
            r"\left|\dfrac{\overline{@}}{1+\sqrt{x}}\right|",
            r"\underbrace{@}_{k}",
        ] {
            let body = wrapper.replace('@', &term);
            for tail in [
                "+9",
                "-9",
                "=9",
                r">\dfrac{\pi}{9}",
                r"\leq\sqrt{9}",
                r":\rm{C}=1:9",
                r"\times\frac{9}{2}",
                r"\cdot\vec{v}+9",
                r"\in\{0,9\}",
                r",\quad y=9",
                r"+\boxed{\text{(가)}}-9",
                r"\xrightarrow{n\to\infty}9",
            ] {
                cases.insert(format!("{body}{tail}"));
            }
        }
    }
    cases
}

#[test]
fn generated_combinations() {
    let cases = combinations();
    assert!(cases.len() >= 38_652);
    let mut failures = BTreeMap::new();
    for (i, tex) in cases.iter().enumerate() {
        for (mode, result) in [("preview", math::preview(tex)), ("print", print_formula(tex))] {
            if let Err(e) = result.and_then(|doc| check_generated(&doc)) {
                let group = failures.entry(format!("{mode}: {e}")).or_insert((0, tex));
                group.0 += 1;
            }
        }
        if i % 128 == 127 {
            typst::comemo::evict(1);
        }
    }
    println!("{} unique expressions, {} layouts", cases.len(), cases.len() * 2);
    for (error, (count, example)) in failures.iter().take(20) {
        eprintln!("{error} ({count} cases), example: {example}");
    }
    assert!(failures.is_empty(), "{} failure groups", failures.len());
}

// The expected side is independently written Typst, not another pass through
// the converter. Render both on the same machine to avoid OS-specific PNGs.
fn pixels(doc: &PagedDocument) -> Result<(u32, u32, Vec<u8>)> {
    ensure!(doc.pages().len() == 1, "unexpected page count");
    let pix = typst_render::render(
        &doc.pages()[0],
        &typst_render::RenderOptions { pixel_per_pt: typst::utils::Scalar::new(3.), ..Default::default() },
    );
    let (pixels, _) = pix.data().as_chunks::<4>();
    ensure!(pixels.iter().any(|rgba| rgba[3] > 0 && rgba[0] < 150), "empty rendering");
    Ok((pix.width(), pix.height(), pix.take()))
}

#[test]
fn rendered_formulas_match_reference() -> Result<()> {
    // Include known failures and semantic checks for grouping, scripts, the
    // direction of inequalities, delimiter scaling and the border of a box.
    for (tex, reference) in [
        (r"\angle \rm{BAC}>\dfrac{\pi}{2}", r"angle upright(B A C) > display(frac(pi, 2))"),
        (
            r"\overline{\rm{AB}}:\overline{\rm{AC}}=1:2",
            r"overline(upright(A B)) : overline(upright(A C)) = 1 : 2",
        ),
        (
            r"\left\{x\middle|\int_0^x f(t)\,dt\leq 0\right\}",
            r"lr(\{ x mid(|) integral_(0)^(x) f \(t\) thin d t <= 0 \})",
        ),
        (r"\bigl\langle x\bigr\rangle", r"lr(\⟨, size: #1.2em) x lr(\⟩, size: #1.2em)"),
        (r"\Bigl\lfloor x\Bigr\rfloor", r"lr(\⌊, size: #1.8em) x lr(\⌋, size: #1.8em)"),
        (r"\left\langle x\right.", r"lr(\⟨ x)"),
        (r"\left\langle x\middle|y\right\rangle", r"lr(\⟨ x mid(|) y \⟩)"),
        (r"\text{⟦A⟧}", r#""⟦A⟧""#),
        (r"{\rm A+{B}+C}+x", "upright(A + B + C) + x"),
        (r"\boxed{\text{(가)}}", r#"#box(stroke: 0.045em, inset: (x: 0.28em, y: 0.12em), $"(가)"$)"#),
        (r"\textcircled{7}+\textcircled{ㄱ}", "⑦ + ㉠"),
        (r"\frac{1}{\sqrt[3]{a_i^2+b}}", "frac(1,root(3, a_(i)^(2) + b))"),
        (r"\begin{bmatrix}a&b\\c&d\end{bmatrix}", r#"mat(delim: #"[", a,b;c,d)"#),
        (r"{\scriptstyle x+{y}+z}+9", "script(x + y + z) + 9"),
        (r"\displaystyle{\frac{a}{b}}+9", "display(frac(a,b) + 9)"),
        (r"\rm{AB}_1+x^2", "upright(A B)_(1) + x^(2)"),
    ] {
        let expected = Files::default().compile(format!(
            "#set page(width:auto, height:auto, margin: 0pt)\n#set text(font: \"{}\", size: 10pt, lang: \"ko\")\n$display({reference})$",
            font("serif")
        )).with_context(|| format!("invalid reference for {tex}"))?;
        let want = pixels(&expected)?;
        let got = pixels(&print_formula(tex).with_context(|| tex.to_string())?)?;
        assert!(got == want, "{tex} differs from {reference}: {}x{} vs {}x{}", got.0, got.1, want.0, want.1);
    }
    Ok(())
}

#[test]
fn font_boundaries_preserve_scripts_and_following_terms() -> Result<()> {
    for (short, full) in [
        ("rm", "mathrm"),
        ("bf", "mathbf"),
        ("it", "mathit"),
        ("sf", "mathsf"),
        ("tt", "mathtt"),
        ("cal", "mathcal"),
        ("frak", "mathfrak"),
    ] {
        for body in ["AB", "A_1", r"\overline{AB}", r"\frac{a}{b}"] {
            for suffix in ["_k", "^2", r"_{i+1}^{n-1}", r" > \dfrac{\pi}{2}", r":\rm{C}=1:2"] {
                let tex = format!(r"\{short}{{{body}}}{suffix}");
                let standard = format!(r"\{full}{{{body}}}{suffix}");
                ensure!(math::convert(&tex)? == math::convert(&standard)?, "{tex} != {standard}");
                math::preview(&tex).with_context(|| tex.clone())?;
                print_formula(&tex).with_context(|| tex.clone())?;
            }
        }
    }
    Ok(())
}

#[test]
fn worksheets_open_preview_and_print() -> Result<()> {
    use arbor_native::{boxes::equations, library::Library, render::Engine};
    use std::path::{Path, PathBuf};

    fn collect(path: &Path, inputs: &mut BTreeSet<PathBuf>) -> Result<()> {
        if path.is_dir() {
            for entry in std::fs::read_dir(path)? {
                let entry = entry?;
                if !entry.file_type()?.is_symlink() {
                    collect(&entry.path(), inputs)?;
                }
            }
        } else if path.file_name().and_then(|s| s.to_str()).is_some_and(|s| {
            let lower = s.to_ascii_lowercase();
            lower.ends_with(".arbor") || lower.ends_with(".arbor.pdf")
        }) {
            inputs.insert(path.to_owned());
        }
        Ok(())
    }

    let mut inputs = BTreeSet::new();
    collect(Path::new("examples"), &mut inputs)?;
    for name in ["examples/math-v3.arbor", "examples/math-v3.arbor.pdf"] {
        ensure!(inputs.contains(Path::new(name)), "missing bundled worksheet {name}");
    }
    if let Some(paths) = std::env::var_os("ARBOR_MATH_SAMPLES") {
        for path in std::env::split_paths(&paths) {
            let mut batch = BTreeSet::new();
            collect(&path, &mut batch)?;
            ensure!(!batch.is_empty(), "sample path has no ARBOR files");
            inputs.extend(batch);
        }
    }

    let (mut questions, mut pages, mut formulas) = (0, 0, 0);
    for (i, input) in inputs.iter().enumerate() {
        // Use the editor's real import and v3 migration in an isolated library.
        // Keep private file contents and PDF bytes out of the test output.
        let temp = tempfile::tempdir()?;
        let doc = Library::open(temp.path())?
            .import(input)
            .with_context(|| format!("worksheet {} import", i + 1))?;
        let p = &doc.project;
        let book = Engine::default().compose(p, &doc.assets)?;
        book.check(p).with_context(|| format!("worksheet {} preflight", i + 1))?;
        for (j, q) in p.regions.iter().enumerate() {
            let (page, _) = book.locate(j).context("missing question")?;
            for (k, span) in equations(&q.text).into_iter().enumerate() {
                math::preview(&q.text[span.inner]).and_then(|doc| check_frame(&doc)).with_context(|| {
                    format!("worksheet {}, page {}, question {}, formula {}", i + 1, page + 1, j + 1, k + 1)
                })?;
                formulas += 1;
            }
        }
        for page in 0..book.sheets.len() {
            book.raster(page, 720)?;
        }
        let pdf = lopdf::Document::load_mem(&book.pdf(p)?)?;
        assert_eq!(pdf.get_pages().len(), book.sheets.len());
        questions += p.regions.len();
        pages += book.sheets.len();
        typst::comemo::evict(1);
    }
    println!(
        "{} worksheets, {questions} questions, {formulas} previews, {pages} printed pages",
        inputs.len()
    );
    Ok(())
}
