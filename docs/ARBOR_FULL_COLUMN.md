# OCR 생성기 연동 가이드 — 긴 문항 한 단 전체 배치

OCR 프로그램에서 긴 문항을 지정하려면 `project.json`의 해당 문항 객체에 **`"arbor_full_column": true`** 를 추가한다. 편집기는 문항을 왼쪽 또는 오른쪽 한 단의 맨 위에서 시작하고 아래칸까지 사용한다. 단 너비는 그대로 유지한다.

## 1. 저장 규칙

| 항목 | 규칙 |
|---|---|
| JSON 경로 | `$.regions[*].arbor_full_column` |
| 위치 | 문항의 `id`, `page_id`, `xyxy`, `text`, `ocr`와 같은 깊이 |
| 활성화 | JSON 불리언 `true`만 활성화한다. 문자열 `"true"`와 숫자 `1`은 동작하지 않는다. |
| 기본값과 해제 | 키를 생략한다. `false`도 비활성으로 읽지만 편집기는 해제 시 키를 제거한다. |
| 적용 단위 | 문항별 설정이다. 문항을 이동해도 설정은 해당 문항에 남는다. |
| 버전 | 기존 확장 필드를 사용한다. 이 기능으로 스키마나 컨테이너 버전을 올리지 않는다. |

아래는 `project.json`의 일부다. 실제 파일에서는 기존 필수 필드와 OCR 자산 정보를 모두 유지한다.

```json
{
  "regions": [
    {
      "id": "q1",
      "page_id": "p1",
      "xyxy": [130, 680, 1210, 3070],
      "text": "1. 다음 조건을 만족하는 자연수의 개수를 구하시오.",
      "arbor_full_column": true
    },
    {
      "id": "q2",
      "page_id": "p1",
      "xyxy": [1268, 555, 2348, 1600],
      "text": "2. 다음 식의 값을 구하시오."
    }
  ]
}
```

**중첩 위치에 주의한다.** Rust 모델의 `Region.extra`는 직렬화할 때 문항 객체에 펼쳐진다. JSON에 `extra` 객체를 새로 만들거나 `ocr` 안에 키를 넣으면 적용되지 않는다. 문항의 `arbor_editor`는 알 수 없는 필드를 거부하므로 그 안에 넣으면 파일을 열지 못할 수 있다.

## 2. OCR 생성기 구현 예시

문항 분리와 ID 할당을 마친 뒤, 최종 JSON을 직렬화하기 전에 적용한다. 아래 Python 예시는 OCR 프로그램의 선택 상태를 문항 ID로 전달받는다.

```python
def apply_full_columns(project: dict, decisions: dict[str, bool]) -> None:
    for region in project["regions"]:
        question_id = region["id"]
        if question_id not in decisions:
            continue  # 재인식 시 명시적으로 변경하지 않은 문항은 유지
        enabled = decisions[question_id]
        if type(enabled) is not bool:
            raise TypeError(f"{question_id}: expected bool")
        if enabled:
            region["arbor_full_column"] = True
        else:
            region.pop("arbor_full_column", None)


apply_full_columns(project, {"q1": True, "q2": False})
```

- 새 문서에서는 사용자가 선택한 문항만 `True`로 넘겨도 된다. 기존 문서에서 선택을 해제한 문항은 `False`로 명시한다.
- 재인식으로 문항 객체를 새로 만드는 경우 기존 문항과 대응시켜 설정을 먼저 복사한다. 표시 번호는 정렬과 과목에 따라 바뀔 수 있다.
- OCR 좌표 `xyxy`와 원본 `page_id`를 유지한다. 빈칸을 표현하기 위한 가짜 문항을 추가하거나 문항 순서를 바꿀 필요가 없다.
- 길이 자동 판정 기준은 파일 규격에 없다. OCR에서 자동 추천을 제공한다면 사용자 선택과 구분하고 확정된 결과만 저장한다.

## 3. 배치 예시

아래 표는 1~4번이 한 페이지에 들어갈 수 있고, 기본 순서가 왼쪽 위 → 왼쪽 아래 → 오른쪽 위 → 오른쪽 아래인 경우다. 각 단은 위에서 아래 순서로 표시했다.

| 활성화한 문항 | 왼쪽 단 | 오른쪽 단 | 다음 페이지 시작 |
|---|---|---|---|
| 없음 | 1, 2 | 3, 4 | 5 |
| 1번 | 1 전체 | 2, 3 | 4 |
| 3번 | 1, 2 | 3 전체 | 4 |
| 1번과 2번 | 1 전체 | 2 전체 | 3 |
| 2번만 | 1 | 2 전체 | 3 |

2번만 선택하면 1번 아래가 비고 2번은 오른쪽 단 맨 위로 이동한다. 뒤 문항을 빈칸으로 앞당기지 않는다. 한 단의 높이를 초과하는 문항은 별도로 확인한다. 이 설정은 문항 분할이나 글자 축소를 지시하지 않는다.

## 4. 템플릿별 적용 범위

| 대상 | 편집기 동작 |
|---|---|
| 사용자 학습지 프리셋 | `columns == 2`이고 `rows == 2`일 때 적용한다. 실제 조판 높이에 따라 일반 문항도 다음 단으로 이동할 수 있다. |
| `node_bridge_test`, `prop_axis` | 원본 쪽 경계에서 끊지 않고 왼쪽 단부터 각 단에 최대 두 문항씩 배치한다. 긴 문항은 단 맨 위에서 시작해 한 단을 사용한다. AXIS는 고정된 아래칸 시작점을 침범하는 문항이나 아래칸에 들어가지 않는 문항에도 한 단을 배정한다. |
| `survival_factum`, `survival_just_core_final` | 기존 시험지의 단별 칸 구성을 따른다. 밀려난 문항은 다음 표지나 문제 유형 표식이 있는 페이지 전에 필요하면 추가 페이지에 배치한다. 템플릿별 문항 수 제한은 유지된다. |
| 그 밖의 템플릿 | 현재 이 설정에 따른 배치 변경이 없다. 예를 들어 `node_bridge`와 `node_bridge_test`는 서로 다른 템플릿이다. |

## 5. 파일 생성과 검증

1. 최종 `project.json`을 UTF-8로 직렬화한다. ZIP에 넣는 **실제 바이트**의 SHA-256을 계산해 `manifest.json`의 `sha256["project.json"]`에 반영한다.
2. PDF형 파일은 같은 프로젝트로 표시용 PDF와 내장 ZIP을 다시 생성하고 기존 컨테이너 생성 절차로 크기와 해시를 갱신한다. OCR 프로그램이 자체적으로 PDF를 그린다면 해당 렌더러에도 배치 규칙을 반영해야 한다. JSON 키만 추가해도 기존 PDF 화면은 바뀌지 않는다.
3. 이 기능이 포함된 ARBOR 편집기로 파일을 열고 해당 문항의 **긴 문항 · 한 단 전체 사용** 체크 상태와 미리보기를 확인한다. 위 표의 다섯 경우에 문항 누락, 중복, 순서 변경이 없는지 확인한다.
4. 저장 후 다시 열어 설정이 유지되는지 확인한다. 체크를 해제하고 저장한 뒤 해당 키가 사라지고 기본 배치가 복원되는지도 확인한다.

## 참고

- [ARBOR v3 저장 규격과 OCR 연동 안내](ARBOR_V3.md)
- [문항 필드 읽기와 쓰기](../src/model.rs) — `Region::full_column`, `Region::set_full_column`
- [템플릿 판정과 배치](../src/render/layout.rs) — `supports_full_column`, `worksheet`, `source_pages`, `exam_columns`
- [회귀 테스트](../tests/engine.rs) — `cargo test --test engine full_column`
