# ARBOR 네이티브 편집기용 프로젝트 스키마 v2 적용 가이드

2026-12-14 기준 · Windows 네이티브 편집기 구현 전 검토 문서

**핵심 변경은 원본으로 복원할 수 있는 고해상도 페이지 PNG만 저장 대상에서 제외하는 것이다.** 문항 좌표, OCR 결과, 썸네일, 업로드 원본과 편집 이력은 유지한다. 파일을 열 때 모든 페이지를 렌더링할 필요는 없다. 원본 문항을 표시할 때 유효한 OCR 크롭이 없으면 해당 페이지만 복원한다.

아래의 파일 규칙은 현재 웹앱 구현을 기준으로 한다. Rust 모듈 구성과 캐시 방식은 네이티브 앱에 대한 제안이다.

## 1. 버전과 파일 구조

작업 저장본은 ZIP이며 최종 저장본은 PDF 안에 프로젝트 ZIP을 첨부한다. 두 형식 모두 확장자가 `.ARBOR`일 수 있으므로 파일 내용으로 판별한다. **외부 PDF의 `container_version`은 계속 2다.** 기존 PDF형 파일에도 이 값이 2이므로 이 필드만으로 내부 스키마를 판단하면 안 된다.

| 항목 | 기존 프로젝트 | 경량 프로젝트 |
|---|---|---|
| project.json 및 manifest.json의 schema_version | 1 | 2 |
| PDF 첨부 arbor-container.json의 payload.schema_version | 1 | 2 |
| PDF 프로필 | `pdf-zip-v1-compat` | `pdf-zip-v2` |
| PDF 프로젝트 첨부명 | `arbor-project-v1.zip` | `arbor-project-v2.zip` |
| pages[].image | 실제 ZIP 항목 경로 | 복원 대상이면 논리 경로, 그 외는 실제 ZIP 항목 경로 |
| pages[].thumbnail | 필수 | 필수 |

PDF 첨부 메타데이터에서 버전과 관련된 필드만 발췌한 예시다. 실제 파일에는 기존의 크기, 해시, 미리보기 정보도 필요하다.

```json
{
  "format": "ARBOR",
  "container_version": 2,
  "profile": "pdf-zip-v2",
  "payload": {
    "attachment": "arbor-project-v2.zip",
    "media_type": "application/zip",
    "schema_version": 2
  }
}
```

- 작업 저장 시 `exports`는 null로 두고 `final.pdf`는 제외한다. 최종 저장 시 동일한 스냅샷으로 생성한 `final.pdf`를 ZIP에도 보관한다.
- `originals/`의 업로드 파일 전체, `thumb.png`, OCR 입력 및 결과, 그림과 박스 자산, 편집기 삽입 이미지와 이력을 보존한다. 업로드 원본이 PNG여도 유지한다.
- 최대 압축이나 화질 변경은 필요 없다. 기존 ZIP 항목을 그대로 복사할 수 있다.

## 2. 어떤 page.png를 생략하는가

[웹앱 판정 코드](../../../workspace/app/page_source.py)의 `sources()`와 동일한 함수를 읽기와 쓰기에 공용으로 둔다. 반환값은 **생략할 정확한 경로 → 원본 정보**의 맵이다. 파일 존재 여부로 복원 대상을 추측하지 않는다. 별도 생략 플래그도 없다.

1. `originals[].id`가 누락되거나 중복되면 전체 맵을 비운다. 각 페이지의 `original_id`를 원본 ID에 연결한다.
2. 페이지 ID는 소문자 16진수 32자리다. `image`가 정확히 `pages/<id>/page.png`여야 한다.
3. 원본 경로는 `originals/` 바로 아래의 단일 파일이다. 확장자는 대소문자 구분 없이 PDF, PNG, JPG, JPEG, WEBP, BMP, TIF, TIFF를 허용한다. 기존 안전 경로 검사를 유지한다.
4. `source_page`는 **1부터 시작하는 정수**이며 1~300 범위다. 원본에 `page_count`가 있으면 이를 넘지 않아야 하며 `selected_pages`가 있으면 그 목록에 있어야 한다. 선택 목록의 순번으로 해석하지 않는다.
5. `transform.mode`는 생략됐거나 `contain_white_padding`이어야 한다. `transform.preprocessing.applied`가 참이면 기울기·조명 보정 결과를 보존하기 위해 PNG를 남긴다.

한 파일에 복원 가능한 페이지와 보정 사진이 섞일 수 있다. 예를 들어 10쪽 중 8쪽만 조건을 만족하면 스키마 2에 썸네일 10개와 보정 페이지 PNG 2개를 저장한다. **생략할 페이지가 0개면 스키마 1로 저장한다.** 원본이 없는 `pages/blank/page.png`도 그대로 남긴다.

## 3. Rust 코드 변경 지점

| 파일과 함수 | 구현할 내용 |
|---|---|
| [src/model.rs](../src/model.rs) · Project::validate, Page | 정수 1과 2만 허용한다. Page.extra에 평탄화된 original_id, source_page, transform과 Project.originals를 읽는다. 알 수 없는 필드도 재저장 시 유지한다. |
| [src/archive.rs](../src/archive.rs) · verify | manifest와 project의 형식과 버전을 대조한다. v1은 모든 페이지 이미지를 요구한다. v2만 아래 예외를 적용한다. |
| [src/container.rs](../src/container.rs) · attachments, decode | 두 ZIP 첨부명을 인식하고 메타데이터와 일치하는 하나만 허용한다. 고정 키 인덱싱 대신 검사 후 조회한다. 기존 prototype 입력은 v1 규칙으로 분리한다. |
| [src/media.rs](../src/media.rs) · source | 유효한 OCR 크롭을 우선 사용한다. 그 외에는 저장된 이미지 또는 복원한 캔버스에서 문항을 자른다. |
| [src/archive.rs](../src/archive.rs) · write_zip, finish, blank | 직렬화 전에 출력 스키마를 정한다. raw_copy_file 반복문에서 생략 경로를 건너뛰고 finish에 같은 버전을 전달한다. 빈 문서 생성 경로도 확인한다. |
| [src/container.rs](../src/container.rs) · build | 검증한 내부 프로젝트 버전에 맞춰 프로필, 첨부명, payload.schema_version을 한 묶음으로 선택한다. |
| [Cargo.toml](../Cargo.toml) | 현재 image 기능은 PNG·JPEG·WebP에 한정된다. BMP·다중 프레임 TIFF 지원과 원본 PDF 페이지를 픽셀로 렌더링할 엔진을 검토한다. lopdf의 첨부 추출만으로는 페이지 렌더링이 불가능하다. |

### 읽기와 무결성 검사

- 기존 ZIP 경로·중복·용량·SHA-256 검사를 유지한다. `manifest.sha256`의 키 집합은 manifest 자체를 제외한 실제 파일 목록과 정확히 일치해야 한다.
- v2의 복원 맵은 비어 있으면 안 된다. 맵에 있는 경로는 ZIP과 해시 목록에 모두 없어야 한다. 대소문자만 다른 경로도 거부한다. 원본 항목과 해시가 필수이며 `originals[].sha256`이 있으면 같은 값이어야 한다.
- 맵에 없는 페이지의 이미지와 모든 썸네일은 필수다. 원본·OCR·박스·벡터 자산의 기존 검증을 유지한다. 손상된 v1 파일을 자동으로 v2로 해석하지 않는다.
- 일반 PDF형 ARBOR는 메타데이터와 ZIP 첨부를 각각 하나씩 요구한다. 첨부 크기와 해시, 프로젝트 스냅샷 해시 및 revision, 내부 final.pdf 해시, 미리보기 페이지 수와 기하 검사를 유지한다. 버전 조합이 다르면 오류를 반환한다.

### 저장 순서

```text
출력용 프로젝트 복사 → 생략 맵 계산 → 비어 있으면 1, 아니면 2
→ project.json에 버전 반영 후 직렬화 및 SHA-256 계산
→ 기존 자산 복사 중 생략 맵의 정확한 경로만 제외
→ 편집 자산과 필요한 final.pdf 추가 → 같은 버전으로 manifest 작성
→ 최종본이면 검증한 ZIP을 PDF에 첨부 → 다시 열어 검증 → 원자적으로 교체
```

저장 중 원본이 바뀌거나 필수 자산이 없으면 기존 파일을 유지하고 실패를 알린다. 캐시 생성 여부가 저장 결과에 영향을 주면 안 된다. v2를 v1으로 변환하는 기능을 별도로 제공한다면 생략한 PNG를 모두 복원하고 해시 목록까지 다시 작성해야 한다.

## 4. 문항 원본 복원

[이미지 정규화 기준](../../../workspace/app/image_input.py)과 [캐시 참고 코드](../../../workspace/app/page_cache.py)를 따른다. 2480×3508 RGB 흰색 캔버스의 좌상단이 좌표 원점이다. 원본은 업로드한 파일이며 출력용 `final.pdf`나 썸네일을 확대해 사용하지 않는다.

1. 직접 작성해 원본이 없는 문항은 기존 안내를 유지한다. `ocr_stale != true`이고 `ocr.crop`이 있으면 그 파일을 사용한다.
2. 그 외에는 해당 페이지를 찾는다. 복원 맵에 없으면 ZIP의 `page.image`를 읽고, 맵에 있으면 원본에서 해당 쪽만 렌더링한다.
3. PDF는 암호와 페이지 범위를 검사한다. 회전이 반영된 페이지 사각형 기준으로 `min(2480 / width, 3508 / height)`를 적용한다. 웹은 PyMuPDF의 RGB·불투명 픽스맵을 사용한다. 회전을 두 번 적용하지 않는다.
4. 이미지는 `source_page - 1` 프레임을 선택하고 6천만 픽셀 제한을 확인한다. EXIF 방향을 반영하고 흰 배경에 알파 합성한다. 종횡비를 유지해 각 변을 최소 1픽셀로 반올림하고 Lanczos로 조절한다. Python의 round는 정확히 절반이면 짝수 쪽으로 반올림한다. 자동 사진 보정은 끈다.
5. **초기 v1 작은 이미지 예외**가 있다. transform의 content_width와 content_height가 original_size와 같고 두 변 모두 캔버스보다 작으면 확대하지 않는다. EXIF 반영 크기와 기록된 중앙 여백을 대조한다. 불일치하면 오류로 처리한다.
6. 실제 렌더링 너비와 높이를 기준으로 `floor((캔버스 크기 - 콘텐츠 크기) / 2)`만큼 이동해 중앙에 배치한다. 문항 xyxy의 좌상단은 floor, 우하단은 ceil로 변환하고 범위를 검사해 자른다.

문서 원본 해시와 페이지 ID를 키로 제한된 캐시를 두는 방식을 권장한다. 페이지당 RGB 버퍼만 약 24.9 MiB이므로 전체 문서를 미리 복원하지 않는다. 같은 페이지의 동시 요청은 합치고, 복원 실패 시 원본과 쪽수를 알려준다. 탐지나 OCR을 다시 실행할 필요는 없다.

## 5. 인수 테스트

아래 파일은 기존 v1에서 변환해 웹앱으로 재개방하고 214쪽 전체를 기존 PNG와 픽셀 비교한 자료다. **네이티브 앱의 검증은 구현 후 별도로 수행한다.**

| 로컬 테스트 파일 | 페이지 | v2 파일 크기 |
|---|---:|---:|
| [다항함수 구조 해부하기](../../../ARBOR-v2/다항함수%20구조%20해부하기%20%28v2%29.ARBOR) | 90 | 66,081,260 B |
| [미분계수 정의로 바라보는 극한](../../../ARBOR-v2/미분계수%20정의로%20바라보는%20극한%20%28v2%29.ARBOR) | 64 | 49,420,784 B |
| [극한, 그 시작과 끝](../../../ARBOR-v2/극한,%20그%20시작과%20끝%20%28v2%29.ARBOR) | 60 | 38,399,088 B |

- [ ] v1 ZIP, 기존 PDF형 v1 첨부, 시제품, v2 ZIP과 위 PDF형 v2 세 파일을 모두 연다.
- [ ] 유효한 OCR 크롭이 있는 문항과 없는 문항을 각각 확인한다. 테스트 사본에서 ocr_stale을 true로 바꿔 복원 경로를 강제로 실행한다. 첫 파일의 180도 회전 페이지도 확인한다.
- [ ] 비연속 선택 페이지, 투명 PNG, EXIF 회전 JPEG, 다중 프레임 TIFF, 초기 작은 이미지, 보정 사진 혼합, 빈 문서를 확인한다. 웹 기준과 크롭 좌표·픽셀을 비교하고 렌더러 차이가 있으면 기록한다.
- [ ] 네이티브에서 수정한 뒤 작업 ZIP과 최종 PDF형으로 각각 저장한다. 웹앱과 네이티브에서 다시 열어 문항·이력·원본·썸네일·OCR 자산을 확인한다. 캐시 사용 전후에 생략 목록이 같아야 한다.
- [ ] 버전 불일치, 원본 해시 오류, 잘못된 쪽수, 필수 썸네일 누락, v1 이미지 누락, v2 생략 대상 중복 삽입, 이중 ZIP 첨부를 거부한다. 실패 시 기존 문서를 덮어쓰지 않는다.

웹 기준 테스트는 [경량 저장 및 복원](../../../workspace/tests/test_compact_archive.py), [PDF 컨테이너](../../../workspace/tests/test_pdf_container.py), [편집기 왕복 저장](../../tests/test_archives.py)을 참조한다.
