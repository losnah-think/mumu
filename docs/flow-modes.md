# Flow에서 데이터 흐름, 상태, 트리와 시간 그리기

2026-12-15 기준. [기본 문법](easy-flow.md)에 5개 유형을 더했다. 전체 17종이며 `workflow`는 `flow`와 같은 유형이다. [Archify 3.3.5의 도표 스키마](https://github.com/tt-a1i/archify/tree/3383334ae2d443457af080e4f611e94c26cf12a6/archify/schemas)와 설치된 3.2.0 예제를 참고했다. 아래 문법은 Rust 엔진과 브라우저 WASM이 공통으로 읽는다.

| Archify 유형 | Flow에서 쓸 이름 | 작성할 때 확인할 내용 |
|---|---|---|
| architecture | [architecture](../examples/easy/architecture.flow) | 구성 요소와 연결 방식, 시스템 경계 |
| workflow | [flow](../examples/easy/purchase.flow) 또는 workflow | 단계, 분기, 합류, 종료. 레인을 명시할 때는 [swimlane](../examples/presets/swimlane.flow) 사용 |
| sequence | [sequence](../examples/easy/messages.flow) | 송수신자와 메시지 순서 |
| dataflow | [dataflow](../examples/easy/dataflow.flow) | 처리 단계와 전달하는 데이터 |
| lifecycle | [lifecycle](../examples/easy/lifecycle.flow) | 상태, 전이 조건, 재시도와 종료 경로 |
| erd | [erd](../examples/presets/erd.flow) | 테이블, 필드와 관계 수 |
| class | [class](../examples/presets/class.flow) | 타입, 메서드와 상속 관계 |
| tree | [tree](../examples/easy/tree.flow) | 각 하위 항목은 하나의 부모에 소속 |
| timeline | [timeline](../examples/easy/timeline.flow) | 시각과 기록 주체별 사건 |
| waterfall | [waterfall](../examples/easy/waterfall.flow) | 시작·종료, 소요 시간, 중첩과 병행 처리 |

## 데이터 흐름

```text
dataflow 문서 처리:
    stage 수집:
        접수 = input 신청서
    stage 검토:
        가림 = security 민감정보 가림
    stage 저장:
        보관 = database 문서함
    접수 -> 가림: 신청 내역
    가림 -> 보관 "공개 항목" as security
```

한 줄에 `이름 = 종류 표시 문구`를 쓴다. 기존 `input 접수 "신청서"` 형식도 쓸 수 있다. 연결에는 데이터 이름을 적는다. `stage`를 쓰면 모든 노드를 해당 열에 한 단계 들여쓴다. 연결과 `field`, `owner`, `source` 등의 설정은 첫 깊이에 적는다. 열은 선언 순서대로 왼쪽부터 그린다. `stage`를 생략하면 관계를 따라 자동 배치한다.

- 노드 종류는 `input output ingest transform stream consumer process storage frontend backend database cloud security messagebus external`이다.
- 연결 끝에 `as batch`, `as stream`, `as async`, `as security`, `as emphasis` 또는 `as dashed`를 붙일 수 있다. 연결이 없는 항목에는 경고가 나타난다.
- 보안 표시는 관계의 의미를 그린다. 실제 반출 차단과 접근 권한은 연계 시스템에서 별도로 확인한다.

## 상태와 전이

```text
lifecycle 결재 상태:
    접수 = start 신청 접수
    검토 = active 담당자 검토
    보완 = waiting 보완 대기
    승인 = success 승인 완료
    반려 = failure 반려 완료
    접수 -> 검토: 제출
    검토 -> 승인: 승인
    검토 -> 보완: 자료 부족
    보완 -> 검토 "다시 제출" as retry
    보완 -> 반려 "기한 경과" as timeout
```

- 종류는 `start state active waiting decision success failure neutral external end`이다. `decision`의 각 분기에 서로 다른 조건을 쓴다. 연결에는 `retry timeout security emphasis dashed`를 지정할 수 있다.
- `end`는 명시적인 종료점이다. `success failure neutral external`은 이후 전이가 없을 때 종료점으로 판단한다. 재시도 자체는 정상 경로로 보고, 시작점에서 도달하지 못하거나 종료점으로 나갈 수 없는 상태를 검사한다.

## 단일 부모 트리

```text
tree 구매 업무:
    준비:
        자료 수집
        견적 요청
    계약:
        검토 = 법무 검토
        서명
    source 검토 12
```

제목이 루트 `n0`이다. 부모 뒤에 콜론을 쓰고 자식만 들여쓴다. 이름을 지정하지 않은 항목은 위에서부터 `n1`, `n2` 순으로 번호가 붙는다. 여러 곳에서 참조하거나 변경 이력을 비교할 항목에는 `검토 = 법무 검토`처럼 이름을 붙인다. 기본 방향은 아래쪽이며 `direction right`로 바꿀 수 있다.

## 타임라인

```text
timeline 서비스 복구:
    evidence illustrative
    lane 운영:
        배포 = 09:00 change 배포 시작
        09:15 action 이전 버전 복원
    lane 관제:
        09:04 alert 오류 감지
        09:20 recovery 정상 확인
```

- `시각 종류 문구`로 쓴다. 종류는 `default change alert action recovery` 중에서 고르거나 생략한다. `lane`을 쓰면 기록 주체별로 행을 나눈다. 같은 시각에는 같은 가로 좌표를 쓰고, 가까운 사건은 위아래로 배치한다.
- 하루 안에서는 `09:04`, `09:04:03`, `09:04:03.250`을 쓸 수 있다. 여러 날짜에 걸치면 모든 시각을 `2026-12-14T23:59:59+09:00` 또는 `2026-12-14T14:59:59Z`처럼 오프셋을 포함해 입력한다. 축은 시차를 반영한 경과 시간에 비례한다. 카드에는 입력 시각을 유지한다. 지역 이름으로 일광절약시간을 자동 추정하지 않는다.
- 직접 대조한 관측값은 `evidence observed`로 표시한다. 기본값 `illustrative`는 예시다.

## 워터폴

```text
waterfall 주문 처리:
    evidence illustrative
    unit ms
    요청 = 0..500 주문 처리:
        0..80 사용자 인증
        80+250 재고 조회
        80+100 할인 계산
        330..500 ok 주문 저장
```

- `80..330`과 `80+250`은 같은 구간이다. 각 시작값은 전체 요청의 기준 시각부터 계산한다. 기본 단위는 `ms`이며 `unit us`, `unit s`도 쓴다. 값은 0 이상, 정수부 12자리와 소수부 3자리 이내다.
- 상위 구간에 콜론을 붙이고 하위 구간을 들여쓴다. 자식은 부모 구간을 벗어날 수 없다. 형제끼리는 겹칠 수 있다. 전체 소요 시간은 가장 늦은 종료값으로 정한다. 위 예시에서는 재고 조회와 할인 계산이 병행되어 전체가 500ms다.
- 구간 뒤에 `ok error cancelled incomplete`를 선택적으로 넣는다. 측정 근거를 직접 확인한 경우 `evidence measured`를 쓴다.

## 수정과 검증

오른쪽 화면에서 이름을 수정하면 해당 행의 문구만 바뀐다. 시간 도표는 드래그를 막아 위치와 수치가 어긋나지 않게 했다. 시간과 단위는 왼쪽 원문에서 고친다. `style`, `source`, `field`, `owner`는 본문 첫 단계에 추가한다. 이름이 예약어로 시작하거나 기호를 포함하면 큰따옴표로 묶는다.

```sh
cargo test --locked --test modes
cargo run --locked -- check examples/easy/lifecycle.flow
cargo run --locked -- inspect examples/easy/dataflow.flow
cargo run --locked -- render examples/easy/timeline.flow -o 사건.svg
cargo run --locked -- ir examples/easy/waterfall.flow -o 주문.ir.json
cargo run --locked -- drawio examples/easy/tree.flow -o 구매.drawio
```

시간 도표의 SVG는 축과 관측·측정·예시 구분을 표시한다. draw.io에서는 시간과 항목이 편집 가능한 셀로 보이며 SVG의 축 장식과 배치가 일부 다르다. IR의 각 노드에 원문 시간 `flow.at`, 근거 유형 `flow.evidence`와 시간 수치를 보관한다. 타임라인의 `flow.start`는 하루 시작 또는 날짜가 있으면 서기 1년 1월 1일 UTC부터의 밀리초 수다. 워터폴의 `flow.start`, `flow.end`, `flow.duration`은 지정한 단위 기준이다.
