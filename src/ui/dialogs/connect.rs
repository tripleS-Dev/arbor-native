use super::*;
use std::path::Path;

const CLI: &str = if cfg!(windows) { "arbor-cli.exe" } else { "arbor-cli" };

fn packaged() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{
            Foundation::ERROR_INSUFFICIENT_BUFFER, Storage::Packaging::Appx::GetCurrentPackageFullName,
        };
        let mut len = 0;
        // SAFETY: documented size query, no output buffer is supplied.
        unsafe { GetCurrentPackageFullName(&mut len, std::ptr::null_mut()) == ERROR_INSUFFICIENT_BUFFER }
    }
    #[cfg(not(windows))]
    false
}

fn cli_command(exe: &Path, packaged: bool, local: Option<&Path>) -> std::path::PathBuf {
    if packaged {
        // Windows changes the package directory on each Store update.
        return local
            .map(|dir| dir.join("Microsoft").join("WindowsApps").join("arbor-cli.exe"))
            .unwrap_or_else(|| "arbor-cli.exe".into());
    }
    exe.with_file_name(CLI)
}

fn settings(exe: &Path, root: &Path, client: usize, readonly: bool) -> String {
    let mut args = vec!["mcp"];
    if readonly {
        args.push("--read-only");
    }
    let cmd = exe.to_string_lossy();
    let root = root.to_string_lossy();
    if client == 0 {
        // JSON strings are also valid TOML basic strings for these Windows
        // paths. This preserves spaces, non-ASCII names and backslashes.
        format!(
            "[mcp_servers.arbor]\ncommand = {}\nargs = {}\nenv = {{ ARBOR_NATIVE_DATA = {} }}",
            json!(cmd),
            json!(args),
            json!(root)
        )
    } else {
        let data =
            json!({"mcpServers":{"arbor":{"command":cmd,"args":args,"env":{"ARBOR_NATIVE_DATA":root}}}});
        serde_json::to_string_pretty(&data).unwrap()
    }
}
fn step(ui: &mut Ui, n: usize, s: &str) {
    ui.horizontal_top(|ui| {
        ui.label(RichText::new(format!("{n}.")).font(bold(13.6)).color(colors().green));
        ui.add(Label::new(RichText::new(s).font(normal(13.7)).color(colors().strong)).wrap());
    });
}
impl Editor {
    pub(super) fn mcp_view(&mut self, ui: &mut Ui) {
        let c = colors();
        ui.label(muted(
            "AI가 현재 문항과 선택 범위를 확인하고, SVG를 편집하거나 출력 결과를 미리 볼 수 있습니다.",
        ));
        ui.add_space(11.);
        ui.horizontal(|ui| {
            ui.allocate_ui(vec2(268., 34.), |ui| {
                segmented(ui, "client", &mut self.client, &["Codex", "Claude Desktop"]);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.allocate_ui_with_layout(vec2(105., 31.), Layout::top_down(Align::Min), |ui| {
                    toggle(ui, "읽기 전용", &mut self.readonly);
                });
            });
        });
        let current = std::env::current_exe().unwrap_or_default();
        let local = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from);
        let packaged = packaged();
        let exe = cli_command(&current, packaged, local.as_deref());
        let available = current.with_file_name(CLI).is_file();
        let config = settings(&exe, &self.lib.root, self.client, self.readonly);
        ui.add_space(9.);
        step(
            ui,
            1,
            if self.client == 0 {
                "Codex의 config.toml에 다음 항목을 추가하세요."
            } else {
                "Claude Desktop의 claude_desktop_config.json에 arbor 항목을 추가하세요."
            },
        );
        ui.add_space(2.);
        Frame::new().fill(c.soft).inner_margin(13).corner_radius(7).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical()
                .id_salt(("config", self.client))
                .max_height((ui.ctx().content_rect().height() - 528.).clamp(65., 245.))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add(
                        Label::new(RichText::new(&config).font(FontId::monospace(12.5)).color(c.ink))
                            .wrap()
                            .selectable(true),
                    );
                });
        });
        if !available {
            ui.colored_label(c.danger, format!("편집기 실행 파일과 같은 폴더에 {CLI}가 필요합니다."));
        } else if packaged {
            ui.label("Windows 설정에서 앱 실행 별칭 arbor-cli.exe를 켜세요.");
        }
        ui.add_space(7.);
        step(ui, 2, "기존에 arbor가 있다면 해당 항목만 교체하고 AI 앱을 다시 시작하세요.");
        step(ui, 3, "아래 문장을 복사해 요청하면 지금 보고 있는 문서를 정확히 지정할 수 있습니다.");
        ui.add_space(3.);
        let target = self.question().map_or_else(|| "첫 문항".to_owned(), |q| format!("문항 ID {}", q.id));
        let prompt =
            format!("ARBOR에서 문서 ID가 {}인 문서를 열고 {target}의 변경 기록을 검토해 줘.", self.doc.id);
        Frame::new().fill(c.sidebar).stroke((1., c.line)).corner_radius(8).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let w = ui.available_width() - 125.;
                ui.allocate_ui_with_layout(vec2(w, 34.), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w);
                    ui.add(
                        Label::new(RichText::new(&prompt).font(normal(13.5)).color(c.ink))
                            .wrap()
                            .selectable(true),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, ph::COPY, "요청문 복사", 109., 34., Kind::Border).clicked() {
                        self.ctx.copy_text(prompt);
                        self.notify("요청문을 복사했습니다.");
                    }
                });
            });
        });
        ui.add_space(7.);
        let permission = if self.readonly {
            "연결한 앱은 로컬 문서함 전체의 본문, 원본 그림과 변경 기록을 읽을 수 있습니다."
        } else {
            "연결한 앱은 로컬 문서함 전체를 읽고 수정할 수 있습니다. AI 앱에 전달할 자료를 확인한 후 연결하세요."
        };
        ui.add(Label::new(muted(permission)).wrap());
        ui.add_space(3.);
        bottom(ui, |ui| {
            if ui
                .add_enabled_ui(available, |ui| button(ui, ph::COPY, "설정 복사", 98., 37., Kind::Accent))
                .inner
                .clicked()
            {
                self.ctx.copy_text(config);
                self.notify("연결 설정을 복사했습니다.");
            }
            if button(ui, "", "닫기", 53., 37., Kind::Border).clicked() {
                self.close_dialog();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if link(ui, "문서 ID 복사", 12.5, c.muted).clicked() {
                    self.ctx.copy_text(self.doc.id.clone());
                    self.notify("문서 ID를 복사했습니다.");
                }
                if let Some(id) = self.question().map(|q| q.id.clone())
                    && link(ui, "문항 ID 복사", 12.5, c.muted).clicked()
                {
                    self.ctx.copy_text(id);
                    self.notify("문항 ID를 복사했습니다.");
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn store_command_is_stable_across_updates() {
        let local = Path::new(r"C:\Users\테스트\AppData\Local");
        for version in ["1.0.0.0", "1.1.0.0"] {
            let app = Path::new(version).join("ARBOR.exe");
            assert_eq!(
                cli_command(&app, true, Some(local)),
                local.join("Microsoft/WindowsApps/arbor-cli.exe")
            );
            assert_eq!(cli_command(&app, false, Some(local)), app.with_file_name(CLI));
        }
    }
    #[test]
    #[cfg(target_os = "macos")]
    fn bundled_cli_is_next_to_editor() {
        let app = Path::new("/Applications/ARBOR.app/Contents/MacOS/ARBOR");
        assert_eq!(cli_command(app, false, None), app.with_file_name("arbor-cli"));
    }
    #[test]
    fn paths_survive_both_settings_formats() {
        let exe = Path::new(r"S:\한글 공백\ARBOR\arbor-cli.exe");
        let root = Path::new(r"C:\내 문서\ARBOR");
        let toml = settings(exe, root, 0, true);
        assert!(toml.contains(r#"command = "S:\\한글 공백\\ARBOR\\arbor-cli.exe""#));
        assert!(toml.contains(r#"args = ["mcp","--read-only"]"#));
        let data: Value = serde_json::from_str(&settings(exe, root, 1, false)).unwrap();
        let server = &data["mcpServers"]["arbor"];
        assert_eq!(server["command"], exe.to_string_lossy().as_ref());
        assert_eq!(server["env"]["ARBOR_NATIVE_DATA"], root.to_string_lossy().as_ref());
        assert_eq!(server["args"], json!(["mcp"]));
    }
}
