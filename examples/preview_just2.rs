use arbor_native::{library::Library, model::Region, render::Engine, templates};
fn main() -> anyhow::Result<()> {
    let folder = std::path::Path::new("qa-output/just2");
    std::fs::create_dir_all(folder)?;
    let dir = tempfile::tempdir()?;
    let lib = Library::open(dir.path())?;
    let d = lib.create("극한, 그 시작과 끝", false)?;
    let mut p = d.project;
    let qs = [
        r"두 상수 $a$, $b$에 대하여 함수
$f(x)=\begin{cases}2x+a & \quad (x\le 1)\\ \dfrac{x-b}{\sqrt{3x+1}-2} & \quad (x>1)\end{cases}$
이 실수 전체의 집합에서 연속일 때, $b-3a$의 값은?
① $\frac{1}{3}$ ② $\frac{2}{3}$ ③ $1$ ④ $\frac{4}{3}$ ⑤ $\frac{5}{3}$",
        r"일차함수 $f(x)$와 상수 $a$에 대하여 함수
$g(x)=\begin{cases}\dfrac{(x-a)f(x)}{x-1} & \quad (x<1)\\ f(x-1) & \quad (x\ge 1)\end{cases}$
이 실수 전체의 집합에서 연속이다. $g(4)=4$일 때, $f(a+1)$의 값은?
① $3$ ② $\frac{7}{2}$ ③ $4$ ④ $\frac{9}{2}$ ⑤ $5$",
    ];
    p.regions = qs.iter().enumerate().map(|(i, q)| Region::new(&p.pages[0].id, i, q.to_string())).collect();
    templates::apply(&mut p, "just2", None)?;
    let mut engine = Engine::default();
    for (mode, label, count) in [("1문항", "just2", 3), ("2문항", "just2-2", 2)] {
        p.fields.insert("per_page".into(), mode.into());
        p = lib.save(&d.id, &p, "ui", None)?;
        let b = engine.compose(&p, &d.assets)?;
        b.check(&p)?;
        println!("{mode}: {:?} heights {:?}", b.issues, b.heights);
        for i in 0..count {
            b.raster(i, 705)?.save(folder.join(format!("{label}-p{i}.png")))?;
        }
        b.raster(0, 300)?.save(folder.join("thumbnail.png"))?;
        std::fs::write(folder.join(format!("{label}.pdf")), b.pdf(&p)?)?;
        let bytes =
            lib.snapshot(&d.id, p.revision)?.write_zip(std::io::Cursor::new(Vec::new()), None)?.into_inner();
        let out = folder.join(format!("{label}.ARBOR"));
        std::fs::write(&out, bytes)?;
        let reload = lib.import(&out)?;
        let b = engine.compose(&reload.project, &reload.assets)?;
        b.check(&reload.project)?;
        assert_eq!(b.sheets.len(), count);
        assert_eq!(reload.project.field("per_page"), mode);
    }
    Ok(())
}
