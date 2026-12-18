use anyhow::{Context, Result, bail, ensure};
use arbor_native::{archive, library::Library, mcp, render::Engine};
use serde_json::json;
use std::{io::Write, path::PathBuf};

fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let command = args.next().unwrap_or_default();
    let tail: Vec<_> = args.collect();
    match command.to_str().unwrap_or("") {
        "mcp" => {
            let ro = tail.len() == 1 && tail[0] == "--read-only";
            ensure!(tail.is_empty() || ro, "mcp [--read-only]");
            mcp::serve(Library::local()?, ro)
        }
        "check" => {
            ensure!(!tail.is_empty(), "검사할 ARBOR 파일을 지정하세요.");
            let mut failed = 0;
            for file in tail {
                let path = PathBuf::from(file);
                match archive::read_path(&path) {
                    Err(e) => {
                        failed += 1;
                        println!("{}", json!({"file":path,"ok":false,"error":format!("{e:#}")}));
                    }
                    Ok(d) => println!(
                        "{}",
                        json!({"file":path,"ok":true,"schema_version":d.project.schema_version,"title":d.project.title(),"revision":d.project.revision,
                        "questions":d.project.regions.len(),"template":d.project.template_name(),"members":d.hashes.len()})
                    ),
                }
            }
            ensure!(failed == 0, "{failed}개 문서의 검증에 실패했습니다.");
            Ok(())
        }
        "import" => {
            ensure!(!tail.is_empty(), "가져올 ARBOR 파일을 지정하세요.");
            let lib = Library::local()?;
            for file in tail {
                let d = lib.import(&PathBuf::from(file))?;
                println!(
                    "{}",
                    json!({"id":d.id,"schema_version":d.project.schema_version,"revision":d.project.revision,"title":d.project.title()})
                );
            }
            Ok(())
        }
        "list" => {
            println!("{}", json!(Library::local()?.list(false)?));
            Ok(())
        }
        "export" | "render" => {
            ensure!(tail.len() == 2, "입력 파일과 새 출력 경로를 지정하세요.");
            let from = PathBuf::from(&tail[0]);
            let to = PathBuf::from(&tail[1]);
            ensure!(!to.try_exists()?, "이미 존재하는 파일입니다. 새 출력 경로를 지정하세요.");
            let name =
                to.file_name().context("출력 파일명을 확인하세요.")?.to_string_lossy().to_ascii_lowercase();
            let temp = tempfile::tempdir()?;
            let lib = Library::open(temp.path())?;
            let d = lib.import(&from)?;
            let rev = d.project.revision;
            if name.ends_with(".arbor") {
                lib.snapshot(&d.id, rev)?.publish_zip(&to, None)?;
            } else if name.ends_with(".pdf") {
                let b = Engine::default().compose(&d.project, &d.assets)?;
                let pdf = b.pdf(&d.project)?;
                if name.ends_with(".arbor.pdf") {
                    lib.snapshot(&d.id, rev)?.publish_container(&pdf, &to, None)?;
                } else {
                    archive::atomic(&to, None, |f| {
                        f.write_all(&pdf)?;
                        Ok(())
                    })?;
                }
            } else {
                bail!("출력 확장자는 .ARBOR, .pdf, .arbor.pdf 중 하나입니다.");
            }
            println!("{}", json!({"path":to,"sha256":archive::sha_file(&to)?}));
            Ok(())
        }
        "version" | "--version" => {
            println!("ARBOR Native {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "help" | "--help" | "" => {
            println!(
                "ARBOR Native  {}\n  ARBOR v1–v3 읽기 · v3 저장\n  mcp [--read-only]\n  check <file.arbor> ...\n  import <file.arbor> ...\n  list\n  export <file.arbor> <new.arbor|new.pdf|new.arbor.pdf>",
                env!("CARGO_PKG_VERSION")
            );
            Ok(())
        }
        _ => bail!("arbor-cli --help"),
    }
}
fn main() -> std::process::ExitCode {
    let result = std::thread::Builder::new()
        .name("arbor-cli".into())
        .stack_size(16 * 1024 * 1024)
        .spawn(run)
        .expect("CLI")
        .join()
        .unwrap_or_else(|_| Err(anyhow::anyhow!("작업을 마치지 못했습니다.")));
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ARBOR · {e:#}");
            std::process::ExitCode::FAILURE
        }
    }
}
