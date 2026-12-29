# .flow 문법과 업무 검토

기준일 2026-12-15 · [파서](../src/parser.rs) · [검토 규칙](../src/review.rs) · [유형별 검증](../tests/presets.rs)

## 들여쓰기로 시작하기

[쉬운 문법과 편집 방법](easy-flow.md) · [구매 승인](../examples/easy/first.flow) · [재요청](../examples/easy/purchase.flow) · [반복](../examples/easy/loop.flow) · [마인드맵](../examples/easy/topics.flow) · [시퀀스](../examples/easy/messages.flow)

~~~flow
flow 구매 승인:
    start 구매 요청
    구매팀 검토
    if 승인 여부:
        발주서 생성
    else:
        반려 사유 안내
    end 처리 완료
~~~

업무를 한 줄씩 적으면 Rust가 순서대로 연결한다. 두 경로는 마지막 단계에서 합류한다. 분기 안에서 `end`로 끝난 경로는 합류하지 않는다. 기존 중괄호 문법과 새 들여쓰기 문법 모두 .flow 파일로 저장한다.

## 중괄호로 연결을 직접 지정하기

한 파일에 다이어그램 하나를 넣는다. 다음 예에서 `반려`를 받은 신청자는 사유를 확인하고 처음으로 돌아간다. 실제 규정이 재신청을 허용할 때만 이 연결을 유지한다.

```flow
flow "구매 승인" {
    direction down
    theme corporate
    start 요청 "구매 요청"
    task 검토 "견적 검토"
    decision 결재 "승인 여부"
    end 발주 "발주서 생성"
    task 반려 "사유 확인 후 재요청"
    owner 검토 "구매팀"
    source 검토 2

    요청 -> 검토 -> 결재
    결재 -> 발주 when "승인"
    결재 -> 반려 when "반려"
    반려 -> 요청
}
```

아래 명령은 저장소 루트에서 실행한다. `check` 결과의 `cycle`은 순환 검토 요청이다. 위처럼 종료 경로가 열려 있는지, 반환할 단계가 원문과 일치하는지 본다. 종료에 닿을 수 없는 단계에는 `no_exit` 경고가 추가된다. 종료점 자체가 없으면 `missing_end`가 발생한다.

```sh
cargo run --locked -- check examples/purchase.flow
cargo run --locked -- render examples/presets/erd.flow -o 구매.svg
cargo run --locked -- drawio examples/presets/erd.flow -o 구매.drawio
cargo run --locked -- ir examples/presets/architecture.flow -o 기관.ir.json
```

`render`는 SVG, `drawio`는 편집 가능한 mxGraph XML, `ir`은 구조와 속성을 담은 JSON을 만든다. 출력 대상이 존재하면 다른 경로를 지정한다.

## 공통 표기법

- 중괄호형은 첫 줄에 `유형 "제목" {`를 적고 마지막 줄에 `}`를 둔다. 한 줄에 한 명령을 적는다. 들여쓰기와 빈 줄은 자유다. 따옴표 밖의 샵 기호나 `//`로 시작한 주석은 무시한다.
- 제목, 표시명과 설명은 큰따옴표로 감싼다. JSON 문자열 규칙으로 `\"`와 `\\`를 사용할 수 있다. 빈 문자열, 줄바꿈, 제어문자는 허용하지 않는다. 한 항목은 최대 200자다.
- 노드 선언은 `종류 ID "표시명"`이다. ID는 한글·영문 등 문자 또는 밑줄로 시작하고, 이후 숫자도 쓸 수 있다. 최대 64자이며 대소문자를 구분한다. 노드와 그룹의 ID는 파일 안에서 고유해야 한다.
- `A -> B`가 기본 연결이다. `A -> B -> C`는 두 연결로 풀린다. `A -> B "설명" as 관계`에서 관계가 없으면 `normal`이다. 연결된 노드는 파일 안에 선언해야 한다. 체인 끝의 `as`는 체인 전체에 적용한다.
- 업무 흐름, BPMN, 스윔레인은 `A -> B when "조건"`도 받는다. 분기별로 서로 다른 조건을 붙인다. 시퀀스에는 매번 메시지가 필요하다. 마인드맵은 중첩으로 연결을 만든다.
- `direction down`, `up`, `right`, `left`로 아래·위·오른쪽·왼쪽을 선택한다. 자동 배치에서 이웃 단계의 연결 순서를 비교해 교차가 줄어드는 순서를 채택한다. BPMN과 스윔레인은 오른쪽, 나머지 일반 그래프는 아래쪽이 기본값이다. 마인드맵은 오른쪽으로 고정되고 시퀀스는 시간 순서가 위에서 아래로 흐른다.
- 기본 세로 순서도에서는 `승인`·`approved`·`예`처럼 다음 단계로 이어지는 조건을 아래로 배치한다. 양쪽의 의미가 불분명하면 첫 번째 경로를 우선한다. 반려는 옆으로 분리하고, 복귀 경로가 서로 엇갈리면 왼쪽도 사용한다. 표시할 때만 조건에 대괄호를 보충하며 직접 지정한 좌표는 유지한다. [지출 결재 네 단계](../examples/advanced/review.flow)와 [구매부터 정산까지](../examples/advanced/procurement.flow)에서 비교할 수 있다.
- 그룹이나 사용자 지정 도형이 없는 세로 `flow`에서 결재 경로를 자동 배치할 때 마름모의 네 꼭짓점을 연결점으로 쓴다. 승인은 아래, 반려는 옆으로 나간다. 승인·반려·보류가 함께 있으면 보류는 왼쪽으로 분리한다. 이전 결재로 돌아가는 선은 비어 있는 옆 꼭짓점으로 들어가거나 도형 위에서 기존 진입선과 합쳐진 뒤 위 꼭짓점에 닿는다.
- [증설 심사](../examples/advanced/capital.flow)처럼 서로 다른 곳으로 돌아가는 선은 좌우로 나눠 배치한다. 서로 가로지르는 곳은 아치로 구분한다. [협력사 정산](../examples/advanced/settlement.flow)처럼 목적지가 같은 경로는 합류 지점을 점으로 표시하고 마지막 구간을 공유한다. 각 선은 원문과 draw.io에서 실제 업무 단계의 ID를 가리킨다.
- `theme`으로 `default`, `corporate`, `handdrawn`, `colorblind-safe`, `dark` 중 하나를 선택한다. 배치 방향과 테마는 각각 한 번 지정할 수 있다.

## 2.5D 보기와 일러스트 아이콘

[온라인 주문과 배송](../examples/easy/delivery.flow)에서 두 명령을 함께 볼 수 있다. 노드를 선언한 다음 최상위 본문에 적는다.

```flow
dimension 2.5d
icon 배송 "truck"
```

- `dimension 2.5d`는 같은 배치를 비스듬히 내려다본 그림으로 바꾼다. 줄을 지우거나 `dimension 2d`로 적으면 평면으로 돌아온다. 노드 좌표, 연결 경로와 품질 검사 결과는 두 보기에서 같다. 편집기에서는 그림 오른쪽 위의 **2D**와 **2.5D** 단추가 이 줄을 추가하거나 지운다.
- `icon ID "이름"`은 노드를 입체 일러스트나 브랜드 로고로 바꾼다. 2D에서는 카드 위쪽에, 2.5D에서는 판 위에 세워 그린다. 편집기에서는 노드를 선택하고 **아이콘**에서 고른 뒤 **적용**을 누른다. 노드마다 한 번 지정한다.
- 조건 마름모와 BPMN 이벤트는 모양이 뜻을 나타내므로 아이콘을 받지 않는다. `timeline`과 `waterfall`은 2D로만 그린다. Mermaid와 PlantUML은 Flow로 변환한 뒤 사용한다.
- SVG, PNG와 탐색형 뷰어에는 두 설정이 모두 반영된다. draw.io에는 아이콘 그림만 옮기고 배치는 2D로 저장한다.

| 분야 | 이름 |
|---|---|
| 사람과 문서 | `person` 사용자, `team` 팀, `document` 문서, `checklist` 검토, `stamp` 결재, `mail` 메일, `calendar` 일정, `chart` 보고서 |
| 거래와 물류 | `card` 결제 카드, `coins` 정산, `package` 상자, `truck` 배송, `store` 매장, `building` 회사 |
| 기기와 시스템 | `laptop` 노트북, `phone` 휴대폰, `browser` 웹 화면, `server` 서버, `database` 데이터베이스, `cloud` 클라우드, `chip` 자동 처리, `queue` 대기열 |
| 처리와 보안 | `gear` 처리, `lock` 잠금, `shield` 보안, `bell` 알림 |
| 로고 · 개발과 운영 | `github` `gitlab` `docker` `kubernetes` `googlecloud` `cloudflare` `firebase` `supabase` `nginx` |
| 로고 · 데이터 | `postgresql` `mysql` `mongodb` `redis` `kafka` `elasticsearch` |
| 로고 · 언어와 프레임워크 | `react` `nodejs` `python` `typescript` `springboot` |
| 로고 · 협업과 문서 | `jira` `confluence` `notion` `figma` `discord` `gmail` `googlesheets` `googledrive` `n8n` |
| 로고 · 결제와 메신저 | `stripe` `paypal` `shopify` `kakaotalk` 카카오톡, `naver` 네이버, `line` 라인 |

로고는 입체 타일에 단색으로 그린다. 이름과 로고의 상표권은 각 회사에 있다. 색이나 기울기를 바꾸지 못하게 하는 브랜드 지침도 있으므로 외부에 게시하기 전에 확인한다. [로고 출처와 사용 조건](../src/icons/LOGO-LICENSE)

## 색상과 필수 선행 단계

[구매 승인 통제](../examples/advanced/approval.flow)처럼 노드 선언 후 아래 명령을 쓴다.

```flow
style 검토 "#E4F3FF" "#185BA3" "#10284D"
require 발주 after 검토
```

- `style`은 노드 하나에 한 번 사용한다. 배경, 테두리와 글자색을 순서대로 적는다. 색은 `#RRGGBB` 형식이다. 우측 노드 편집기에서 **색상**을 펼치고 **적용**하면 해당 행을 갱신한다. 기본 색상으로 초기화하면 개별 설정을 제거한다. SVG·draw.io·IR에 반영되며 복합 도형의 아이콘과 보조 장식은 자체 색상을 유지할 수 있다.
- `require 대상 after 선행`은 flow, bpmn, swimlane에서 허용한다. 시작점부터 대상으로 가는 경로 중 선행 단계를 거치지 않는 경로가 있으면 `bypassed_prerequisite` 경고를 낸다. 대상까지 경로가 없으면 `unverified_prerequisite`로 표시한다. 여러 선행 조건은 줄마다 하나씩 적는다. BPMN의 메시지·연관선은 절차 경로에서 제외한다. 병렬 합류나 조건의 논리적 실행 가능성은 담당자가 확인한다.

[Mermaid와 PlantUML 원문 편집 및 파일 교환](../skills/mumu/references/exchange.md)을 참고한다.

## 유형별 어휘

첫 열의 링크로 실제 입력 파일을 열 수 있다. `workflow`는 `flow`와 같다. [데이터 흐름, 상태, 트리와 시간의 상세 규칙](flow-modes.md)을 함께 확인한다. 관계 열은 `normal` 이외의 값을 표시한다.

| 헤더 | 노드 종류 | `as` 뒤의 관계 |
|---|---|---|
| [flow](../examples/purchase.flow) | `start task decision end process io subprocess document database` | `conditional default` |
| [mindmap](../examples/system.flow) | 제목이 루트다. 하위 항목은 큰따옴표로 적는다. | 자동 연결 |
| [sequence](../examples/sequence.flow) | `actor object` | `sync async return` |
| [erd](../examples/presets/erd.flow) | `table entity` | `one_to_one one_to_many many_to_one many_to_many` |
| [class](../examples/presets/class.flow) | `class interface abstract enum` | `inherits implements composition aggregation association dependency` |
| [c4](../examples/presets/c4.flow) | `person system external container component database` | `uses` |
| [architecture](../examples/presets/architecture.flow) | `client service database queue gateway external server cache storage function` | `sync async return dependency` |
| [ml](../examples/presets/ml.flow) | `input output layer conv pooling attention transformer rnn lstm gru linear loss activation` | `skip` |
| [sysml](../examples/presets/sysml.flow) | `block part port requirement constraint value testcase` | `composition aggregation inherits connector contains derive satisfy verify refine trace binding` |
| [bpmn](../examples/presets/bpmn.flow) | `start end task user service script manual send receive rule event timer message gateway parallel inclusive complex data annotation` | `conditional default message association` |
| [network](../examples/presets/network.flow) | `router switch firewall loadbalancer server storage nas pc laptop ap cloud` | `physical logical vpn` |
| [swimlane](../examples/presets/swimlane.flow) | `start task decision end process io subprocess document database` | `conditional default` |
| [dataflow](../examples/easy/dataflow.flow) | `input output ingest transform stream consumer process storage frontend backend database cloud security messagebus external` | `batch stream async security emphasis dashed` |
| [lifecycle](../examples/easy/lifecycle.flow) | `start state active waiting decision success failure neutral external end` | `retry timeout security emphasis dashed` |
| [tree](../examples/easy/tree.flow) | 제목이 루트이며 자식을 한 단계씩 들여쓴다. | 부모 한 개 |
| [timeline](../examples/easy/timeline.flow) | 시각과 `default change alert action recovery` | 시간과 레인에 따라 배치 |
| [waterfall](../examples/easy/waterfall.flow) | 구간과 `ok error cancelled incomplete` | 중첩·병행 |

`주문 -> 품목 as one_to_many`는 주문 한 건과 여러 품목의 관계다. 상속은 `하위 -> 상위 as inherits`, 구현은 `구현체 -> 인터페이스 as implements`로 적는다. 합성과 집합은 `전체 -> 부분 as composition` 또는 `as aggregation` 방향을 사용한다. 요구사항 검증은 `시험 -> 요구사항 as verify`다.

## 그룹·레인·상세 속성

```flow
architecture "기관 업무 서비스" {
    group 내부 "기관 내부"
    group 전용 "전용 분석 환경"
    client 사용자 "검토자" in 내부
    service 분석 "분석 API" in 전용
    field 분석 "Rust"
    owner 분석 "분석 운영팀"
    property 분석 environment "staging"
    shape 분석 "mxgraph.networks.server"
    사용자 -> 분석 "규정 검토" as sync
}
```

그룹은 소속 노드보다 먼저 선언한다. `group`은 논리 영역, `lane`은 책임 주체를 나타낸다. `in ID`로 소속을 하나 지정한다. 마인드맵은 중첩 자체로 계층을 표현한다.

| 지시문 | 용도와 제한 |
|---|---|
| `field ID "내용"` | 테이블의 열, 클래스의 속성·메서드, 텐서 차원 등을 쓴 순서대로 표시한다. 노드당 최대 24개다. |
| `owner ID "담당자"` | 업무 담당자나 운영팀을 기록한다. 노드당 한 번 지정한다. |
| `property ID 키 "값"` | 환경·자료 등급 등 IR 속성이다. 키는 ID 규칙을 따르고 노드당 24개까지 고유해야 한다. `owner fields source_line __proto__ constructor prototype`은 예약어다. |
| `shape ID "mxgraph.networks.router"` | draw.io에서 사용할 도형을 지정한다. `mxgraph.`로 시작하는 영문·숫자·점·밑줄·하이픈 조합만 받는다. 최대 128자다. 실제 도형 이름은 도형 목록에서 확인한다. SVG의 기본 도형은 draw.io 스텐실과 다를 수 있다. |
| `position ID 420 180` | 노드 중심의 x, y 좌표를 정수로 지정한다. 각 좌표 범위는 −50000부터 50000까지다. |
| `source ID 3` | 추출 결과의 세 번째 비어 있지 않은 행을 가리킨다. 1부터 1000000까지 정수다. 원본 문서의 페이지나 Excel 행 번호와 다를 수 있다. |

속성 지시문은 노드 선언 후 최상위 본문에 적는다. 들여쓰기형은 첫 본문 단계에 맞춘다. 마인드맵은 제목이 `n0`이고 하위 항목에 파일에서 등장한 순서로 `n1`, `n2` 등이 부여된다. 항목을 삽입하거나 순서를 바꾸면 `source`와 `position`이 여전히 맞는지 확인한다.

```flow
mindmap "기관 서비스" {
    "기획" {
        "정책 검토"
    }
    "개발"
    source n2 3
}
```

```flow
sequence "검토 의뢰" {
    actor 직원 "신청자"
    object 분석 "분석 서비스"
    직원 -> 분석 "의뢰" as async
    분석 -> 직원 "검토 결과" as return
}
```

## 검토 범위와 입력 한도

- 파일 크기는 UTF-8 기준 256 KiB, 노드 256개, 연결 512개, 그룹·레인 합계 64개까지다. 마인드맵은 루트를 포함해 중괄호를 32단계까지 열 수 있다.
- `check`는 업무 흐름·스윔레인·BPMN의 누락, 도달할 수 없는 단계, 분기와 순환을 찾는다. BPMN의 메시지·연관선은 절차 흐름에서 제외한다. 개별 유형의 표준 적합성이나 실제 업무의 타당성은 담당자가 확인한다.
- `diff 이전.flow 현재.flow`는 같은 ID를 기준으로 노드·속성·소속·위치·근거·관계와 시퀀스 메시지 순서 변경을 비교한다. ID가 달라지면 삭제와 추가로 본다.
- 자체 문법은 [drawio-skill의 유형별 지침](https://github.com/agents365-ai/drawio-skill/blob/29d31383a52a0b0093455e20690a77fb15d77bcb/skills/drawio-skill/references/diagram-types.md)과 [Diagram IR](https://github.com/agents365-ai/drawio-skill/blob/29d31383a52a0b0093455e20690a77fb15d77bcb/skills/drawio-skill/references/diagram-ir.md)을 참고했다. 외부 도구의 명령, XML 원문과 임의 스타일 속성을 `.flow` 본문에서 실행하지 않는다.

## 우측 그림에서 편집하기

들여쓰기형은 Rust가 원문 행과 UTF-16 기준 시작·끝 위치를 반환한다. 한 행의 조건과 선 이름을 함께 바꿀 수 있다. 기본 '예'와 명시된 else의 '아니오'는 수정 시 해당 콜론 앞에 이름을 추가한다. 자동 생성된 참여자 이름과 else 없는 거짓 경로는 읽기 전용이다.

1. 노드를 클릭하거나 키보드로 선택한 뒤 Enter를 누른다. 이름과 단일 연결의 조건·메시지를 바꾸고 **적용**을 누르면 입력한 문자열만 원래 행에서 변경된다. 한 줄에 여러 연결이 있는 체인은 왼쪽에서 나누어 편집한다.
2. 끌기와 방향키는 자동 배치 중심 기준 10px 단위다. 가로 ±80px, 세로 ±50px 이내에서만 옮긴다. 시퀀스의 참여자는 가로축만 허용한다. 레인·그룹 경계를 넘지 않고 다른 노드와 8px 이상 간격을 유지한다. 충돌하면 원래 문법을 유지한다.
3. 옮긴 좌표는 `position`에 반영된다. 기준점으로 돌아가거나 **이 노드 위치 복원**을 누르면 해당 지시문만 지운다. **자동 배치**는 전체 수동 위치를 해제한다. 이동 제한은 우측 조작에 적용한다. 왼쪽에서 직접 쓴 유효 좌표는 보존하므로 의도적으로 겹친 위치는 직접 확인한다.
4. 이름을 고치면 기존 `source` 번호를 보존한다. 추출문에 수정한 이름이 없으면 별도 경고가 뜬다. 노드 이름과 설명에 원문이 남을 수 있으니 공유 전 확인한다.

## 가져오기용 구조 문법 `view`

[실행 예제](../examples/compat/budget.flow) · [Rust 구현](../src/foreign/view.rs)

~~~flow
view mermaid pie:
    title "pie title " label "운영 비용"
    slice "    \"" name "개발" "\" : " number "40"
    slice "    \"" name "유지" "\" : " number "60"
~~~

| 문법 | 기능 |
|---|---|
| `view mermaid pie:` | 원문 언어·도표 유형 선언, 본문과의 일치 여부 검사 |
| `title`, `slice` | 원문 한 행의 역할 |
| `label`, `name`, `number` | JSON 문자열로 기록한 편집 대상과 자료형 |
| 이름이 없는 문자열 | 원문 구분 기호·공백·표시 기호 |
| 헤더의 `bom` | 맨 앞 UTF-8 BOM 복원 |
| 행 끝의 `crlf`, `eof` | CRLF 줄바꿈, 마지막 줄바꿈 없음, 기본값 LF |
| `space` | 원문 공백 행 |

~~~sh
target/debug/mumu inspect examples/compat/budget.flow
target/debug/mumu render examples/compat/budget.flow -o budget.svg
target/debug/mumu view-source examples/compat/budget.flow -o budget.mmd
target/debug/mumu to-flow budget.mmd -o budget-copy.flow
~~~

- 재구성 순서 · 각 행의 문자열 결합 → 줄바꿈 복원 → Rust 문법 검사 및 렌더링
- 우측 편집 기준 · 현재 문법의 개정값과 위치에 연결된 필드 ID, 수정 후 편집 ID 갱신
- `view-source` 적용 대상 · `view` 헤더가 있는 구조 문법 전용, 일반 그래프의 최초 원문은 프로젝트에서 별도 저장
