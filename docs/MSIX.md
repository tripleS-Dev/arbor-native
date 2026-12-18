# ARBOR의 Windows 11 x64 패키지

네이티브 프로젝트 루트에서 PowerShell로 실행한다. 기존 Rust MSVC 빌드 환경과 Python 3.10 이상, Windows 11 SDK의 MakeAppx와 MakePRI가 필요하다. Cargo 의존성이 로컬에 있으면 `-Offline`을 추가할 수 있다. 기본 빌드는 계속 ZIP을 만든다.

## 패키지 생성

```powershell
.\scripts\Build.ps1 -Msix
```

`dist\msix\ARBOR-Preview-1.0.0.0-x64.msix`와 SHA-256 파일이 생성된다. Preview는 임시 ID를 사용한 서명 없는 검증용 파일이다. 일반 더블클릭 설치 및 스토어 제출에 사용할 수 없다. 빌드는 시스템에 인증서를 등록하거나 앱을 설치하지 않는다.

## 스토어 제출본

Partner Center에서 앱 이름을 예약한다. `packaging\store.example.json`을 `packaging\store.json`으로 복사하고 제품 ID 페이지의 값을 그대로 입력한다.

| JSON 키 | 입력값 |
|---|---|
| Name | Package/Identity/Name |
| Publisher | Package/Identity/Publisher 전체 값(CN= 포함) |
| PublisherDisplayName | Package/Properties/PublisherDisplayName |
| DisplayName | 예약한 앱 표시 이름 |

```powershell
.\scripts\Build.ps1 -Msix -StoreIdentity .\packaging\store.json -MsixVersion 1.0.0.0
```

생성된 `dist\msix\ARBOR-Store-1.0.0.0-x64.msix`를 Partner Center에 제출한다. 스토어에서 서명을 처리한다. 업데이트 시 앞 세 자리 중 하나를 올리고 마지막 자리는 0으로 둔다. 패키지 버전은 Cargo 버전과 독립적이다.

## 심사 전 확인

- 설치 시험용 복사본은 격리된 Windows 11 테스트 환경에서 Publisher와 주체가 일치하는 신뢰된 코드 서명 인증서로 서명한다. 스토어 제출본과 구분한다.
- 시작 메뉴에서 실행하고 한글과 공백이 있는 경로의 `.arbor` 파일을 ‘연결 프로그램’으로 연다. 편집, 저장, 재실행, PDF 내보내기와 인쇄를 확인한다.
- [MCP 연결](MCP.md)에서 설정을 복사해 Codex와 Claude Desktop에서 예제 문서를 읽는다. 읽기 전용 모드와 편집 모드를 각각 확인한다. 버전을 올려 설치한 뒤 설정 변경 없이 다시 연결하고 문서가 유지되는지 확인한다. Preview와 Store가 같은 별칭을 사용하므로 따로 시험한다.
- MSIX는 AppData 쓰기를 가상화할 수 있다. ZIP 문서함의 자동 이전을 가정하지 않는다. 전환 또는 제거 전에는 필요한 문서를 앱 외부에 내보내고 복원 여부를 확인한다.
- Windows App Certification Kit를 실행하고, 포함한 글꼴·양식·예제의 재배포 권한과 개인정보 처리 안내를 확인한다. [외부 구성 요소](외부%20구성%20요소.md) 참고.

### runFullTrust 심사 설명 초안

ARBOR는 Windows 데스크톱용 Rust 편집기입니다. 사용자가 선택한 학습지 파일을 열고 로컬 SQLite 문서함에 편집 내역을 저장하며 Windows 인쇄 API를 사용합니다. 사용자가 별도로 연결한 MCP 클라이언트는 포함된 arbor-cli.exe를 실행해 표준 입출력으로 문서함을 조회하거나 편집합니다. MCP 연결은 선택 사항이며 읽기 전용 모드를 지원합니다.
