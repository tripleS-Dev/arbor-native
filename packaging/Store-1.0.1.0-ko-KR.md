# ARBOR Editor 1.0.1.0

## 이 버전의 새로운 기능

- 학습지 제목과 부제목을 클릭한 위치에서 바로 드래그해 글자를 선택할 수 있습니다.
- 제목 편집 중 글자 간격과 너비가 인쇄 미리보기와 더 잘 맞도록 조정했습니다.
- MCP로 문항을 수정할 때 관련 그림과 선택지를 함께 점검하고 수정 후 정답을 안내하도록 AI 클라이언트에 전달하는 지침을 보강했습니다.

## 심사자용 확인 방법

No account, network connection or external client is required. Open the sample worksheet, click and drag across the title on the page, edit the selected text and press Enter. Press F11 to review the layout and Esc to return. Choose 내보내기 → PDF 문서 to export a printable copy. The optional MCP changes update editing instructions for external clients. No new package capabilities are requested.

## 제출용 기록

- [Partner Center](https://partner.microsoft.com/ko-kr/dashboard/products/9N8HCV1HXWQC/overview) · HyoungJin.ARBOREditor · Windows 11 x64
- 업로드 파일은 `dist/msix/ARBOR-Store-1.0.1.0-x64.msix` 한 개입니다. 대한민국 무료 공개 설정을 유지합니다.
- SHA-256 `e825f8e679f030f6da98e6e066de5a9c49256b349554a39851c1329e12c32840`
- 기존 제출과 같은 게시자, .arbor 연결, arbor-cli.exe 실행 별칭 및 runFullTrust 권한을 사용합니다.
- Rust 검사 35개 통과. 기존 111개 문서를 모두 조판했고 출력 전 검사를 통과한 99개 문서에서 PDF를 생성했습니다. 나머지 문서에는 문서 유효성, 조건 박스 검토 또는 문항 높이 관련 경고가 있습니다.
- 패키지에서 추출한 실행 파일로 Windows 통합 검사를 통과했습니다. 스토어 설치본의 덮어쓰기 업데이트와 실물 인쇄는 확인하지 않았습니다.
