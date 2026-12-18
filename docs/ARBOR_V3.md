# ARBOR 프로젝트 v3 저장 규격과 OCR 연동 안내

2026-12-15 · ARBOR Native 및 OCR 프로그램 개발자용

v3에서 수식 배치는 편집용 본문 `region.text`의 줄 구성을 따른다. 원본 이미지에서 복원할 수 있는 페이지의 수가 0개여도 새로 저장하는 문서는 v3이다. ZIP과 PDF형 모두 같은 프로젝트를 사용한다. 기존 v1·v2 문서의 읽기 경로와 검증은 유지한다.

## 1. 버전과 파일 구성

| 위치 | 저장값 |
|---|---|
| ZIP의 `project.json` | `format` = `"ARBOR"`, `schema_version` = 정수 `3` |
| ZIP의 `manifest.json` | `format` = `"ARBOR"`, `schema_version` = 정수 `3`, `project` = `"project.json"` |
| PDF의 `arbor-container.json` | `format` = `"ARBOR"`, `container_version` = `2`, `profile` = `"pdf-zip-v3"` |
| PDF 메타데이터의 `payload` | `schema_version` = `3`, `attachment` = `"arbor-project-v3.zip"`, `media_type` = `"application/zip"` |

`revision`은 문서 수정 이력 번호로 유지한다. 파일명, 생성 일시, OCR 실행 시각으로 버전을 추정하지 않는다. `math_breaks_version`은 필요 없다. 형식 번호는 정수로 기록한다. 문자열 `"3"`과 실수 `3.0`은 허용하지 않는다.

## 2. 수식 처리 순서

1. 새 OCR 결과는 기존 `OCR_MATH_BREAKS.md`의 최초 분리 절차를 적용한다. OCR 원문과 원본 자산은 보존하고 편집용 `region.text`만 갱신한다. 최초 처리가 끝나면 분리할 수식이 없는 문항까지 `ocr.math_breaks_pending`을 제거한다. 사람이 직접 편집한 문항도 대기를 해제한다.
2. 처리가 완료된 프로젝트 스냅샷에서 박스 범위와 맞춤법 정보를 갱신한다. 박스 범위는 유니코드 코드 포인트 기준이며 시작 포함, 끝 제외다. `box_structure.text`는 본문과 정확히 일치해야 한다. 기존 PDF를 무효화하고 동일한 스냅샷으로 미리보기와 최종 PDF를 생성한다.
3. 한 줄에서 수식을 제외한 나머지가 공백 또는 `,，;；、`뿐이면 수식 전체를 한 독립행으로 표시한다. 수식 내부 개행은 본문 행 경계에서 제외한다. 여유 폭이 충분하면 본문 폭의 40% 지점에 중심을 맞춘다.
4. 문장 안의 `$…$`, `$$…$$`, `\(…\)`, `\[…\]`는 모두 본문 흐름을 따른다. 재개봉, 서체·크기 변경, 내보내기 과정에서 자동 분리를 다시 실행하지 않는다. 지면 폭에 따른 자연 줄바꿈은 본문에 기록하지 않는다.

아래는 `project.json`의 `regions`에 들어가는 본문 값 예시다. 실제 파일은 기존 ID, 페이지 참조, 위치 등 필수 필드를 유지한다.

```json
[
  {"text":"함수 $$f(x)=x^2$$의 값"},
  {"text":"함수\n$f(x)=x^2$\n의 값"},
  {"text":"두 함수\n$f(x)$, $g(x)$\n의 교점"},
  {"text":"$f(x)$를 $g(x)$로 바꾼다."}
]
```

첫째와 넷째는 문장, 둘째와 셋째는 중간에 독립행이 하나씩 있다. JSON의 `\n`은 역직렬화하면 실제 줄바꿈 한 문자다.

## 3. v1·v2에서 v3로 변환

원본을 먼저 해당 버전의 규칙으로 검증한다. 기존 파일은 보존하고 별도 작업 사본에서 다음 처리를 한 번 수행한다.

- 이미 독립행인 수식과 `ocr_math_breaks` 처리 이력이 있는 문항은 유지한다. 이전 시험판의 `math_breaks_version` 표시도 존중한다.
- 기존 문장 안의 `$$…$$`와 `\[…\]`는 독립행으로 복원한다. OCR 문항은 공백·쉼표·세미콜론 등으로 이어진 수식을 묶어 측정한다. 확대율을 제외한 실제 폭이 `min(본문 가용 폭 × 0.62, 본문 글자 크기 × 12)`를 초과하면 분리한다. 손으로 작성한 일반 수식에는 폭 기준을 적용하지 않는다.
- 조건 라벨 뒤 문장, 선지, 표, 코드 영역은 제외한다. 기존 줄바꿈을 중복 삽입하지 않는다. 수식 묶음 앞뒤에 다른 글자가 있는 쪽에만 개행을 삽입하고 기존 글자와 공백은 그대로 둔다. 여러 곳에 삽입할 때는 원래 위치를 기준으로 뒤에서부터 처리하거나 한 번에 새 문자열을 만든다.
- 편집기는 Typst로 수식 폭을 측정한다. OCR 프로그램은 기존 KaTeX 측정기를 사용할 수 있다. 경계 폭에서는 결과가 다를 수 있으므로 변환이 완료된 v3의 본문을 다시 측정해 수정하지 않는다.
- 변환본에 `schema_version = 3`을 기록한다. 편집기는 문서함에 변환 이력을 추가한다. v3를 다시 열 때 변환 이력을 추가하거나 줄바꿈을 복구하지 않는다.

## 4. ZIP 저장과 원본 이미지

기존 `app/page_source.py`의 `sources(project)`로 복원 가능한 페이지 목록을 구한다. v3의 이미지 생략 규칙은 v2와 같으며 **빈 목록도 허용한다**. 복원 가능한 페이지의 `pages/<id>/page.png`만 ZIP과 해시 목록에서 생략한다. 해당 `page.image` 경로는 JSON에 남긴다. 복원에 필요한 원본과 모든 썸네일, 전처리한 페이지 및 복원 불가능한 페이지 이미지를 포함한다. 원본 해시와 선택한 페이지 번호도 검증한다.

JSON은 UTF-8로 직렬화한다. `manifest.json`의 `sha256`에는 자신을 제외한 모든 ZIP 항목의 경로와 압축 전 실제 바이트의 SHA-256 소문자 16진수를 기록한다. `project.json`, OCR 자산, 존재하는 편집 이력 파일과 `final.pdf`도 포함한다. 일반 작업 ZIP에는 `final.pdf`가 없어도 된다.

## 5. PDF형 저장

최종 PDF의 EmbeddedFiles에 `arbor-container.json`과 `arbor-project-v3.zip` 두 개를 기존 방식으로 첨부한다. 첨부 스트림을 추가 압축하지 않는다. ZIP 안의 `final.pdf`는 첨부하기 전 PDF와 동일해야 한다. 아래 해시 문자열과 숫자는 실제 산출값으로 교체한다.

```json
{
  "format": "ARBOR",
  "container_version": 2,
  "profile": "pdf-zip-v3",
  "payload": {
    "attachment": "arbor-project-v3.zip",
    "media_type": "application/zip",
    "schema_version": 3,
    "bytes": 12345,
    "sha256": "<ZIP 전체 바이트 SHA-256>"
  },
  "preview": {
    "state": "final",
    "source_entry": "final.pdf",
    "page_count": 1,
    "project_revision": 7,
    "project_snapshot_sha256": "<project.json SHA-256>",
    "source_pdf_sha256": "<final.pdf SHA-256>"
  }
}
```

`preview.project_revision`은 ZIP 안의 `project.json`과 일치해야 한다. 외부 PDF와 `final.pdf`의 페이지 수와 크기도 일치해야 한다. 기존 `created_at` 및 `generator` 기록은 유지한다.

## 6. OCR 프로그램 변경 위치

| 파일 | 변경 내용 |
|---|---|
| `app/storage.py` | 새 프로젝트의 `schema_version`을 3으로 초기화 |
| `app/page_source.py` | `prepare_snapshot`에서 항상 3을 기록하고 `sources` 결과를 반환. `check_sources`의 빈 목록 오류는 v2에만 적용 |
| `app/archive.py` | 프로젝트와 매니페스트의 허용 버전을 1·2·3으로 확장. 복원 목록은 v2·v3에 적용 |
| `app/page_cache.py` | 누락된 페이지의 원본 복원을 v2·v3에 적용 |
| `app/pdf_container.py` | `PAYLOADS[3] = "arbor-project-v3.zip"`, `PROFILES[3] = "pdf-zip-v3"` 추가. 기본 첨부명과 검증 경로도 확인 |
| `app/pipeline.py` 및 프런트엔드 | 최초 분리·기존 문서 변환을 완료한 스냅샷으로 PDF와 ZIP 생성. v3 재개봉 시 기존 본문 보존 |

## 7. 상호 운용 검사

[작업 ZIP](../examples/math-v3.arbor)과 [PDF형](../examples/math-v3.arbor.pdf)은 같은 네 문항을 담는다. 문장 안의 이중 달러와 대괄호 수식, 단일 독립행, 수식 묶음을 차례로 확인할 수 있다.

```powershell
.\arbor-cli.exe check .\math-v3.arbor .\math-v3.arbor.pdf
```

- OCR 프로그램에서 예제 두 개를 열고 저장한 뒤 편집기에서 다시 연다. 각 문항의 `text`가 동일하고 PDF도 같은 행 구성을 유지해야 한다.
- v1 전체 이미지와 v2 경량 이미지를 각각 변환한다. 복원 가능한 페이지가 0개인 경우와 일부만 있는 경우 모두 v3로 저장해야 한다.
- 변환한 문항의 줄바꿈을 지운 후 저장·재개봉한다. 이모지가 있는 문장 뒤의 박스 범위와 OCR 원문이 보존되는지 확인한다.
- 서로 다른 버전 번호, 잘못된 첨부 이름, 해시 불일치, 복원 불가능한 이미지 누락은 거부한다. v3를 지원하기 전의 OCR 프로그램은 v3를 열지 못하므로 읽기 지원을 먼저 배포한다.
