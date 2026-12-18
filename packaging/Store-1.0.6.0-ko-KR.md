# ARBOR Editor 1.0.6.0

## 이 버전의 새로운 기능

- Ctrl+N으로 현재 학습지를 열어 둔 채 새 창에서 빈 학습지를 만들 수 있습니다.
- Ctrl+클릭으로 여러 문항을 고르거나 Shift+클릭으로 범위를 선택하세요. Ctrl+C로 복사한 뒤 다른 학습지에 Ctrl+V로 붙여넣고, Ctrl+Z로 한 번에 되돌릴 수 있습니다.
- 일부 Intel 그래픽 환경에서 앱을 시작할 때 발생하던 Vulkan 드라이버 충돌을 피하도록 DirectX 12로 전환했습니다.
- 그래픽 장치를 열 수 없으면 다른 GPU와 Windows 소프트웨어 렌더러를 차례로 시도합니다.
- 문서함 폴더를 만들 수 없을 때 문제가 발생한 경로를 표시합니다.

## 심사자용 확인 방법

Launch ARBOR Editor from Start and open the sample worksheet. Edit a question, save a copy and open it again from File Explorer. Press Ctrl+N to open a second window. The editor uses DirectX 12 and can use Windows software rendering if hardware device creation fails. No account, external runtime installation or new package capability is required.

## 제출용 기록

- Windows 11 x64 · HyoungJin.ARBOREditor · 실행 파일 0.4.2
- 제출 파일은 `dist/msix/ARBOR-Store-1.0.6.0-x64.msix`입니다. 서명과 게시 전 상태입니다.
- SHA-256 `47f07ef9e82947f138d64582ad9ba98c805ee967646d64391b53cea8f95e3bf0`
- Rust 검사 52개와 패키지에서 추출한 실행 파일의 Windows 화면 검사 18개가 통과했습니다. NVIDIA GeForce RTX 5090과 Microsoft Basic Render Driver에서 모두 편집 화면을 확인했습니다.
- 제보된 Intel UHD 27.20.100.9664 PC와 Store 설치 후 업데이트는 미검증입니다. 별도 보고된 Windows 오류 183의 원인은 확인되지 않았습니다.
- 구형 웹 편집기의 v1·v2 판독기는 기존 1.0.5.0과 이번 버전이 저장하는 v3 문서를 지원하지 않습니다.
