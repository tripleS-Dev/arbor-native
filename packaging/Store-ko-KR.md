# ARBOR Editor

대한민국 · 무료 · 한국어 · 교육 · Windows 11 x64 PC

## 짧은 설명

수식과 그래프가 있는 학습지를 만들고, A4 용지에 어떻게 인쇄될지 확인하면서 문항을 편집하세요.

## 제품 설명

ARBOR Editor는 시험지와 학습지를 만드는 Windows용 편집기입니다. 처음 실행하면 12문항으로 구성된 ‘지수와 로그 단원평가’가 열립니다. 예제에서 제목과 배점을 바꿔 보거나 새 문서를 만들어 수업 자료를 준비하세요.

왼쪽 목록에서 문항을 끌어 순서를 바꾸고, 용지에서 문항을 선택해 본문과 수식을 수정하세요. 그래프와 그림은 크기와 정렬을 조절할 수 있습니다. 한 단과 두 단 중 원하는 구성을 고르고 인쇄 전에 전체 페이지를 확인하세요.

검수 메모와 변경 기록은 작업 파일에 남길 수 있습니다. 학생에게 나눠 줄 때는 ‘내보내기 → PDF 문서’를 선택하세요. 배포용 PDF에는 검수 메모와 편집용 작업 파일이 포함되지 않습니다.

계정이나 인터넷 연결 없이 기본 편집 기능을 사용할 수 있습니다. 문서는 이 PC의 문서함에 저장됩니다. 앱을 제거하거나 다른 PC로 옮기기 전에 필요한 문서를 ARBOR 파일로 내보내세요.

선택 사항으로 별도 MCP 클라이언트를 직접 연결할 수 있습니다. 연결한 클라이언트는 문서함 전체를 읽을 수 있고, 편집을 허용하면 수정도 가능합니다. 외부 서비스 이용 조건과 요금은 해당 서비스에 따릅니다.

## 검색어

학습지, 시험지, 수식 편집, 문항 편집, 수학, PDF 내보내기, 수업 자료

## 화면 설명

1. A4 미리보기에서 학습지 제목과 단 구성을 설정합니다.
2. 문항을 선택해 본문을 편집하고 검수합니다.
3. 수식을 선택해 편집합니다.
4. 그림의 크기와 정렬을 바꾸고 결과를 확인합니다.
5. 페이지 전체를 한눈에 확인합니다.
6. 어두운 화면 테마로 편집합니다.

## Notes for certification

ARBOR Editor is a Korean-language worksheet editor for Windows 11 x64 PCs. No account, network connection, paid subscription, external file or AI service is required to test the editor.

1. Launch the app from Start in a clean Windows profile. The sample worksheet “지수와 로그 단원평가” opens with 12 questions. On later launches the last document can reopen.
2. Select question 01 on the white page. Edit its text in the right panel. Click a blank margin to return to document settings.
3. Press F11 to preview the worksheet and F11 again to return. Choose 내보내기 (Export) at the upper right, then PDF 문서 to save a printable PDF to a writable folder. Open it in a PDF viewer.
4. Choose 내보내기 → ARBOR 파일 to save an editable file. Reopen the .arbor file with 파일 열기 (Open file). The working file includes edit history. The printable PDF excludes private review notes.

Optional integration only. The MCP 연결 panel produces configuration text. The user must configure a separate client to start arbor-cli.exe with the mcp argument over standard input/output. The --read-only option disables editing. No credentials or external client are required for steps 1–4.

## runFullTrust

The packaged Win32 editor uses native Windows file dialogs, local SQLite storage, graphics and printing APIs to edit and print worksheets. The included console executable provides an optional local MCP interface over standard input/output using the arbor-cli.exe execution alias. An external client explicitly configured by the user launches the console process. Neither executable requires administrator privileges.
