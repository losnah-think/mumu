<img align="right" width="80" src="web/public/mumu-avatar.png" alt="MUMU">

# MUMU

**[다단계 구매 결재 열기](https://losnah-think.github.io/mumu/?example=procurement)** · [주문 흐름도](https://losnah-think.github.io/mumu/?example=rules) · [60초 영상 보기](https://losnah-think.github.io/mumu/demo/) · [English guide](README.en.md) · [에이전트와 함께 그리기](#mcp) · [AI로 그리기](#model-api) · [GitHub 저장](#github-save) · [Codex와 Claude Code](#agent-skill) · [CLI로 재현하기](#cli) · [다이어그램 17종](docs/language.md)

MUMU는 업무 절차를 그리는 오픈소스 편집기이자 [에이전트 스킬](skills/mumu/SKILL.md)입니다. 절차를 한 줄씩 적으면 그림이 바뀌고, 그림에서 단계 이름을 바꾸면 원문도 바뀝니다. 브라우저와 CLI가 같은 Rust 엔진으로 분기와 종료 경로를 검사합니다.

<a id="mcp"></a>

## 코드를 짜는 동안 흐름이 그려집니다

[![에이전트가 write_flow로 단계를 넣을 때마다 흐름도가 자라고, 사람이 캔버스에서 고친 이름이 같은 파일에 저장되는 과정](docs/mcp-demo.gif)](https://losnah-think.github.io/mumu/)

코딩 에이전트에 MUMU를 MCP 서버로 등록하세요. 에이전트가 코드에 단계를 넣을 때마다 프로젝트 폴더의 `.flow` 파일을 고치고, 열어 둔 편집기가 바뀐 단계를 바로 다시 그립니다. 편집기에서 단계 이름을 고치면 같은 파일에 저장되고, 에이전트는 다음 작업에서 그 변경을 읽습니다.

```sh
curl -fsSL https://github.com/losnah-think/mumu/releases/latest/download/install.sh | sh
```

macOS·Linux는 `~/.local/bin`에 설치합니다. Windows는 [최신 릴리스](https://github.com/losnah-think/mumu/releases/latest)에서 `mumu-x86_64-pc-windows-msvc.zip`을 받아 `mumu.exe`를 PATH 폴더에 넣으세요. Rust가 있으면 `cargo install --locked --git https://github.com/losnah-think/mumu --bin mumu`로 설치해도 됩니다.

```sh
claude mcp add mumu -- mumu mcp
```

```sh
codex mcp add mumu -- mumu mcp
```

등록한 뒤 에이전트에 이렇게 요청해 보세요.

> 결제 흐름을 구현하면서 MUMU에 그려 줘.

- 에이전트가 `open_canvas`를 호출하면 기본 브라우저에 편집기가 열립니다. 문서는 MUMU 서버로 전송되지 않고, 편집기는 이 기기의 `127.0.0.1` 주소로만 연결합니다.
- 연결된 편집기에서 고친 내용은 문법이 올바를 때 작업 폴더의 파일에 바로 저장됩니다. 에이전트는 그 변경을 `read_flow`로 읽기 전에는 파일을 덮어쓸 수 없습니다.
- 에이전트가 쓰는 도구는 `get_canvas`, `read_flow`, `audit_flow`, `write_flow`, `open_canvas` 다섯 개입니다. 도구 규격과 보안 규칙은 [MCP 연결 문서](docs/mcp.md)에 있습니다.

## 같은 그림을 2D와 2.5D로 바꿔 보기

[![고객 주문부터 결제, 포장, 배송과 도착 알림까지 입체 일러스트로 표시한 2.5D 구성도](docs/delivery.svg)](https://losnah-think.github.io/mumu/?example=delivery)

[주문과 배송 예제 열기](https://losnah-think.github.io/mumu/?example=delivery) · [편집 원본](examples/easy/delivery.flow) · [아이콘과 로고 이름](docs/language.md#25d-보기와-일러스트-아이콘)

그림 오른쪽 위에서 **2D**와 **2.5D**를 누르면 배치와 연결은 그대로 두고 보기만 바뀝니다. 노드를 선택하고 **아이콘**에서 그림을 고른 뒤 **적용**을 누르면 상자가 입체 일러스트나 브랜드 로고로 바뀝니다. 두 설정은 원문에 `dimension 2.5d`와 `icon 배송 "truck"`으로 남습니다.

## 처음에는 한 줄에 업무 하나만 쓰세요

[문법 가이드에서 직접 해 보기](https://losnah-think.github.io/mumu/?guide=formula) · [한글 문법과 함수 목록](docs/formulas.md) · [예제 원문](examples/formulas/simple.mumu) · [JavaScript 객체로 그리기](https://losnah-think.github.io/mumu/?guide=js) · [작성법](docs/javascript.md)

편집기의 **문법 가이드 → 승인과 반려**에서 아래 예제를 열어 보세요. 승인되면 발주로, 반려되면 사유를 확인한 뒤 구매팀 검토로 돌아갑니다.

```text
흐름 구매 결재
시작 구매 신청
검토 = 구매팀 검토
승인 여부? 승인 -> 발주 | 반려 -> 보완
보완 = 사유 확인 -> 검토
종료 발주 = 발주 처리
```

**수식으로 만들기**에서 금액을 `80000`으로 바꾸면 팀장 검토가 담당자 검토로 바뀝니다. `=입력`으로 바꿀 값을 정하고 `IF`로 문구를 선택합니다. `=분기`는 두 경로를 모두 그립니다. 원문은 **.mumu 저장**으로 보관하고, 결과는 **새 페이지에 적용**으로 편집하세요.

```sh
mumu compile examples/formulas/purchase.mumu --vars examples/formulas/inputs.json -o purchase.flow
mumu render purchase.flow -o purchase.svg
```

## n8n에서 내보낸 JSON을 바로 열기

[편집기](https://losnah-think.github.io/mumu/?edit)에서 **열기**를 누르고 [예제 JSON](examples/advanced/output-ports.json)을 선택하세요. `02 if`의 `T ×2 · F ×0`은 참일 때 두 업무가 실행되고 거짓일 때 연결된 업무가 없다는 뜻입니다. **품질 검사 → 분기별 연결 확인**에서 출력별 목적지를 볼 수 있습니다.

```sh
mumu audit examples/advanced/output-ports.json showcase
mumu render examples/advanced/output-ports.json -o outputs.svg
```

[지원 범위와 Flow 변환 방법](docs/quality.md#n8n-파일에서-분기-확인하기)

## 네 번의 결재에서 반려되면 어디로 돌아갈까요?

[지출 결재 예제 열기](https://losnah-think.github.io/mumu/?example=review) · [편집 원본](examples/advanced/review.flow)

재무팀이 영수증 누락으로 반려했다면, 영수증을 붙인 뒤 누구에게 다시 올릴까요? 이 예제에서는 **팀장**에게 돌아갑니다. 본부장이 예산 항목을 반려하면 **재무팀**부터 다시 검토합니다.

승인은 마름모의 아래 꼭짓점에서 다음 단계로 내려갑니다. 반려는 옆 꼭짓점에서 나가 보완 작업으로 이어집니다. 복귀선은 비어 있는 옆 꼭짓점으로 들어갑니다. 옆에 이미 조건선이 있으면 마름모 위에서 진입선에 합류해 위 꼭짓점에 닿습니다.

[![네 단계 승인과 네 가지 보완 경로](docs/review.svg)](https://losnah-think.github.io/mumu/?example=review)

**직접 바꿔 보기** · 원문에서 `증빙 -> 팀장`을 `증빙 -> 기안`으로 바꿔 보세요. 영수증을 다시 붙인 뒤 결의서 작성으로 돌아가는 선을 편집기가 다시 그립니다.

## 반려 16건이 한곳으로 돌아가면 어떻게 읽을까요?

[협력사 월 정산 16단계](https://losnah-think.github.io/mumu/?example=settlement)에서 세금계산서가 잘못되면 **수정 세금계산서 발행**을 거쳐 **정산서 작성**으로 돌아갑니다. 16개 보완 작업에서 나온 선은 오른쪽에서 한 줄로 모입니다. [정산 원본](examples/advanced/settlement.flow)

[데이터센터 증설 심사 14단계](https://losnah-think.github.io/mumu/?example=capital)에서는 복귀 지점이 10곳입니다. 전력 용량 심사에서 반려되면 서버 수량을 조정한 뒤 **사업팀장 결재**부터, 냉각 설비 심사에서 반려되면 서버실 배치를 수정한 뒤 **시설 설계 심사**부터 다시 진행합니다. [심사 원본](examples/advanced/capital.flow)

**점은 합류, 아치는 교차**를 뜻합니다. 반려선에 마우스를 올리거나 선을 눌러 보세요. 반려된 단계부터 보완 작업과 복귀 지점까지 한 경로가 강조됩니다. 키보드로는 Tab으로 선을 선택한 뒤 Enter 또는 스페이스를 누릅니다. 빈 곳을 누르거나 Esc를 누르면 강조가 해제됩니다.

## CLI로 그리는 주문 처리 과정

[![재고량과 카드 승인 여부에 따라 주문 한 건이 네 가지 결과로 갈리는 모습](docs/branches.gif)](https://losnah-think.github.io/mumu/demo/)

**다운로드** · [전체 60초 MP4](https://github.com/losnah-think/mumu/releases/download/v0.1.0/MUMU-CLI-Branches-60s.mp4) · [조건 분기 18초 MP4](https://github.com/losnah-think/mumu/releases/download/v0.1.0/MUMU-Flowchart-18s.mp4) · [예제 원본과 결과물 ZIP](https://github.com/losnah-think/mumu/releases/download/v0.1.0/MUMU-Branches-demo.zip)

## 980만 원과 1,200만 원짜리 발주는 누가 승인할까요?

[구매부터 정산까지 24단계 열기](https://losnah-think.github.io/mumu/?example=procurement) · [편집 원본](examples/advanced/procurement.flow) · [전체 그림](docs/procurement.svg)

예산이 충분하면 두 건 모두 팀장 결재를 받습니다. **980만 원**은 팀장 승인 후 바로 발주하고, **1,200만 원**은 본부장 승인까지 받아야 합니다. 팀장이 반려하면 오른쪽 경로를 따라 견적을 고치고 예산부터 다시 확인합니다.

[스킬을 설치](#agent-skill)한 뒤 Codex에서는 `$mumu`, Claude Code에서는 `/mumu` 뒤에 아래처럼 요청해 보세요.

> 구매 요청부터 대금 지급까지 그려 줘. 예산이 부족하면 보류하고 팀장 반려 시 견적을 고쳐 재상신해. 천만 원 이상이면 본부장 결재도 받고, 본부장 반려 시 취소해. 검수에 실패하면 교환 후 다시 검사해. 발주서, 입고 내역, 청구서의 수량과 단가가 일치해야 지급해. 다르면 정정 요청 후 다시 대조해. 입고 확정이나 대조를 건너뛰고 지급할 수 있는지 검사해 줘.

<details>
<summary>6개 판단과 3개 반복 경로 보기</summary>

[![팀장과 본부장 결재, 불량품 교환, 청구서 정정이 포함된 구매 절차](docs/procurement.svg)](https://losnah-think.github.io/mumu/?example=procurement)

`cycle` 세 건은 견적 수정, 교환품 재검수, 청구서 정정 후 각각 어느 단계로 돌아가는지 확인하는 안내입니다.

</details>

## 주문 한 건이 네 가지 결과로 갈리는 이유

고객이 상품 두 개를 주문했습니다. 재고를 확보한 뒤 카드 승인이 거절되면, 잡아 둔 두 개는 어떻게 될까요? [순서도에서 직접 확인해 보세요.](https://losnah-think.github.io/mumu/?example=rules) **Payment?**에서 `[declined]`를 따라가면 **Release stock**을 거친 뒤 주문이 취소됩니다.

| 재고 | 다음 조건 | 처리 결과 |
| --- | --- | --- |
| 2개 미만 | 예약 주문 불가 | 구매자에게 주문 불가 안내 |
| 2개 미만 | 예약 주문 허용 | 입고 대기열에 등록 |
| 2개 이상 | 결제 거절 | 재고 2개를 풀고 주문 취소 |
| 2개 이상 | 결제 승인 | 주문 생성 후 출고 |

영상에서는 가상의 쇼핑몰을 네 장의 다이어그램으로 나눴습니다. 실제 CLI 명령과 결과를 바탕으로 화면 전환과 경로 강조를 연출했습니다. 대괄호 안의 조건은 화살표에 표시되는 문구입니다. MUMU는 실제 재고 조회나 결제 처리를 수행하지 않습니다.

| 영상 구간 | 브라우저에서 열기 | 확인할 내용 | 편집 원본 |
| --- | --- | --- | --- |
| 00–14초 | [시스템 구성도](https://losnah-think.github.io/mumu/?example=atlas) | 노드 96개와 연결 132개로 구성한 서비스 지도 | [atlas.flow](examples/commerce/atlas.flow) |
| 14–32초 | [주문 순서도](https://losnah-think.github.io/mumu/?example=rules) | 판단 3개, 조건 6개, 결과 4개 | [rules.flow](examples/commerce/rules.flow) |
| 32–36초 | [시퀀스 다이어그램](https://losnah-think.github.io/mumu/?example=checkout) | 결제 승인 경로의 참여자 8개와 메시지 13개 | [checkout.flow](examples/commerce/checkout.flow) |
| 36–40초 | [주문 ERD](https://losnah-think.github.io/mumu/?example=orders) | 테이블 20개, 필드 80개와 주문 ID의 연결 | [orders.flow](examples/commerce/orders.flow) |

40초부터는 순서도의 품질을 검사하고 네 장을 편집 가능한 `system.drawio` 파일 하나로 내보냅니다.

### 한 줄 바꿔서 필수 절차 검사하기

1. [주문 순서도](https://losnah-think.github.io/mumu/?example=rules) 왼쪽 28행의 `pay -> create when "[approved]"`를 `pay -> ship when "[approved]"`로 바꿔 보세요.
2. **검토 결과**에서 **필수 절차 우회**를 확인하세요. `require ship after create`는 주문 생성이 출고보다 먼저 이뤄져야 한다는 규칙입니다. 방금 바꾼 경로는 결제 승인 후 주문 생성 없이 바로 출고됩니다.
3. `ship`을 다시 `create`로 돌리면 세 가지 진단이 사라집니다. 아래 [CLI 예제](#cli)로 같은 규칙을 자동 검사할 수 있습니다.

## 첫 번째 흐름도

[구매 승인 예제](examples/easy/first.flow)입니다. 승인하면 발주서를 만들고, 반려하면 사유를 안내합니다. 두 경로 모두 마지막 줄의 **처리 완료**로 이어집니다.

```text
flow 구매 승인:
    start 구매 요청
    구매팀 검토
    if 승인 여부:
        발주서 생성
    else:
        반려 사유 안내
    end 처리 완료
```

반려한 뒤 어떻게 처리할까요? [바로 종료](https://losnah-think.github.io/mumu/?example=first)와 [보완 후 재요청](https://losnah-think.github.io/mumu/?example=purchase)을 비교해 보세요. 재요청 예제에는 `goto 요청`이 있어 반복 경로가 표시됩니다. 승인하면 발주서를 만들고 정상적으로 끝납니다.

[![그림에서 Review budget을 바꾸면 원문 3행이 함께 바뀌는 모습](docs/demo.gif)](https://losnah-think.github.io/mumu/?example=approval)

[들여쓰기 문법](docs/easy-flow.md)으로 마인드맵과 시퀀스 다이어그램도 그릴 수 있습니다.

<a id="model-api"></a>

## AI로 흐름도 초안 만들기

[편집기](https://losnah-think.github.io/mumu/?edit)에서 **AI로 그리기 → 로컬**을 선택하세요. 브라우저가 이 기기의 OpenAI 호환 API에 직접 연결합니다. 기본 편집과 렌더링에는 모델이나 API 키가 필요하지 않습니다.

**[로컬 모델이 생성한 주문 예제 열기](https://losnah-think.github.io/mumu/?example=local-order)** · [Flow 원문](examples/commerce/local-order.flow)

`qwen2.5:3b`에 한국어 **주문 예제**를 입력해 얻은 결과입니다. 재고가 부족하면 품절을 안내합니다. 재고를 확보한 뒤 결제가 승인되면 출고하고, 실패하면 재고를 반환하고 주문을 취소합니다. 두 조건과 세 종료 경로를 따라가 보세요. 모델에 따라 생성 결과가 달라질 수 있습니다.

<details>
<summary>생성된 초안을 새 페이지에 추가한 화면 보기</summary>

[![한국어 원문 옆에 재고와 카드 승인 조건이 있는 흐름도가 열리고 검토 항목이 0개로 표시됩니다.](docs/local-order.png)](https://losnah-think.github.io/mumu/?example=local-order)

</details>

**MUMU 전용 로컬 모델로 시작하려면** [Ollama](https://ollama.com/download)를 설치한 후 복제한 저장소 루트에서 아래 스크립트를 실행하세요.

```sh
bash scripts/mumu-local.command
```

처음에만 `qwen2.5:3b` 대화 모델(약 1.9 GB)을 `~/.ollama/mumu-models`에 받습니다. **MUMU ready**가 보이면 터미널을 열어 둔 채 **AI로 그리기 → 로컬 → MUMU → 모델 조회 → 주문 예제 → 초안 생성**을 누르세요. 브라우저가 로컬 네트워크 접근을 물으면 이 사이트에서 허용하세요. 전용 서버는 `127.0.0.1:11435`에서만 수신하고 Ollama의 클라우드 기능을 끕니다. Ctrl+C로 종료합니다. 기존 Ollama 설정과 모델은 그대로 유지됩니다.

| 실행 중인 API | 편집기의 API 주소 | 연결 설정 |
| --- | --- | --- |
| MUMU 전용 실행 파일 | `http://127.0.0.1:11435/v1` | [시작 스크립트](scripts/mumu-local.command)에서 공식 사이트 출처를 허용합니다. |
| [Ollama](https://docs.ollama.com/faq) | `http://127.0.0.1:11434/v1` | 공식 편집기를 쓸 때는 서버를 시작하기 전에 `OLLAMA_ORIGINS=https://losnah-think.github.io`를 설정하세요. |
| [LM Studio](https://lmstudio.ai/docs/cli/serve/server-start) | `http://127.0.0.1:1234/v1` | 로컬 서버에서 CORS를 켜고 인증을 사용하는 경우 API 키를 입력하세요. |

1. 로컬 서버에서 **대화형 모델**을 실행하세요. **모델 조회** 후 모델 ID를 고르거나 직접 입력하세요. 임베딩 전용 모델은 흐름도를 생성할 수 없습니다.
2. **주문 예제**를 누르거나 업무 단계와 조건을 적고 **초안 생성**을 누르세요.
3. 생성된 Flow 원문에서 조건, 종료 경로와 검토 항목을 확인하세요. 문법 오류는 이 창에서 직접 수정할 수 있습니다. **새 페이지로 추가**를 누르면 기존 페이지를 유지한 채 초안이 열립니다.

연결에 실패하면 로컬 네트워크 접근 권한과 **모델 조회** 옆에 표시된 CORS 허용 출처를 확인하세요. 직접 빌드했다면 `http://127.0.0.1:4310` 등 실제 편집기 출처를 사용하세요. 서버는 이 기기에서만 접근하도록 두고 신뢰하는 출처만 허용하세요. 출처를 제한하기 어렵다면 인증을 켜세요. 로컬 서버의 기록·외부 전송 설정도 확인하세요.

### 외부 모델을 선택할 때

**AI로 그리기 → OpenAI** 또는 **Claude**에서 본인 API 키와 대화형 모델 ID를 입력하세요. **모델 조회**와 **초안 생성**은 각각 전송 전에 확인을 받습니다. 조회 시 키를, 생성 시 키와 모델 ID, 입력한 요청과 문법 안내를 제공사에 직접 보냅니다. 현재 편집 중인 문서는 자동으로 첨부하지 않습니다. 처리·보관은 제공사 정책에 따르며 비용이 발생할 수 있습니다.

브라우저 확장 프로그램 등에 [API 키가 노출될 위험](https://help.openai.com/en/articles/5112595-best-practices-for-api-key-safety)이 있습니다. 민감한 작업에는 로컬 모델을 권장합니다. 외부 API를 사용한다면 사용 한도를 둔 별도 키를 쓰세요. API를 바꾸거나 창을 닫으면 편집기가 입력한 키를 지웁니다. [API 요청 코드](web/src/localApi.ts)

<a id="github-save"></a>

## GitHub에서 열고 저장하기

1. [공식 편집기](https://losnah-think.github.io/mumu/?edit) 상단에서 **GitHub → GitHub 로그인**을 누르고 팝업에서 승인하세요. 로컬 빌드에서는 **내보내기**로 기기에 저장할 수 있습니다.
2. **앱 설치 · 저장소 선택**에서 [MUMU Diagram](https://github.com/apps/mumu-diagram)의 **Only select repositories**를 선택하세요. 앱에는 지정한 저장소의 콘텐츠 읽기·쓰기와 메타데이터 읽기 권한이 필요합니다. 편집기로 돌아와 **저장소 새로고침**을 누르세요.
3. 저장소와 파일 경로를 지정하세요. **현재 페이지**는 주석이 포함된 문법 파일(`diagrams/checkout.flow` 등, 최대 256 KiB), **전체 프로젝트**는 원본·전체 페이지·근거 행이 포함된 `.flowproj`(최대 1 MiB)입니다.
4. **GitHub에 저장**을 누르고 공개 범위, 기본 브랜치와 경로를 확인한 뒤 승인하면 커밋됩니다. 공개 저장소에서는 파일과 변경 이력을 누구나 볼 수 있습니다. 기존 파일은 먼저 같은 경로에서 **열기**로 불러오세요. 이후 GitHub 쪽 파일이 바뀌면 덮어쓰기를 중단합니다.

**GitHub에는 자동으로 저장하지 않습니다.** MUMU 서버에는 문서와 모델 키를 저장하지 않습니다. 서울 리전의 [로그인 함수](auth/api/exchange.mjs)는 일회용 인증 코드와 PKCE 검증값으로 토큰을 교환해 브라우저에 전달하고 보관하지 않습니다. 문서와 모델 키는 이 함수를 거치지 않습니다. 파일은 브라우저가 [GitHub API와 직접 교환](web/src/github.ts)합니다. 접근 토큰은 이 탭의 메모리에만 유지됩니다. **연결 해제**나 새로고침으로 탭의 연결을 끝낼 수 있으며, [앱 권한은 GitHub에서 관리](https://docs.github.com/en/apps/using-github-apps/reviewing-and-modifying-installed-github-apps)하세요.

<a id="agent-skill"></a>
<a id="codex"></a>
<a id="claude-code"></a>

## Codex와 Claude Code에 스킬 설치하기

프로젝트 폴더에서 Node.js로 사용할 에이전트의 스킬을 설치하세요.

**Codex**

```sh
npx skills add losnah-think/mumu --skill mumu --agent codex
```

**Claude Code**

```sh
npx skills add losnah-think/mumu --skill mumu --agent claude-code
```

두 에이전트 모두 렌더링과 검증에 같은 CLI를 사용합니다. 한 번만 설치하세요. Windows와 Rust 설치 방법은 [위 안내](#mcp)와 같습니다.

```sh
curl -fsSL https://github.com/losnah-think/mumu/releases/latest/download/install.sh | sh
```

새 대화를 열고 **Codex에서는 `$mumu`**, **Claude Code에서는 `/mumu`** 뒤에 다음 요청을 붙여 보세요.

> 구매 요청을 검토한 뒤 승인하면 발주하고, 반려하면 사유를 알려 주고 보완 후 다시 요청하게 해 줘. 반복 경로에서 빠져나올 수 있는지 확인하고 purchase.flow와 purchase.svg를 저장해 줘.

영상의 [예제 ZIP](https://github.com/losnah-think/mumu/releases/download/v0.1.0/MUMU-Branches-demo.zip)을 풀었다면 `demo/source` 폴더에서 다음 요청도 시도해 보세요.

> rules.flow와 checkout.flow를 읽고 카드 승인이 거절되는 경우의 시퀀스 다이어그램을 그려 줘. 재고를 풀고 구매자에게 안내한 뒤 종료해. 주문 생성과 출고는 생략해. 원본은 유지하고 declined.flow와 declined.svg로 저장한 뒤 showcase 검사 결과를 알려 줘.

<a id="cli"></a>

## 영상 속 다이어그램을 CLI로 재현하기

위에서 CLI를 설치했다면 저장소를 복제해 예제 폴더로 이동합니다. ZIP을 사용한다면 압축을 푼 `demo/source` 폴더에서 바로 다음 명령 묶음을 실행하세요.

```sh
git clone https://github.com/losnah-think/mumu.git
cd mumu/examples/commerce
```

```sh
mumu render atlas.flow -o atlas.svg
mumu render rules.flow -o rules.svg
mumu render checkout.flow -o checkout.svg
mumu render orders.flow -o orders.svg
mumu check rules.flow
mumu audit rules.flow showcase
mumu book atlas.flow rules.flow checkout.flow orders.flow -o system.drawio
mumu pages system.drawio
```

- 원본 `rules.flow`의 `check` 결과는 `[]`입니다. `showcase` 검사에서는 노드 14개, 연결 13개, 오류와 경고 각각 0건을 확인할 수 있습니다.
- `mumu pages`로 네 페이지가 있는지 확인하세요. `mumu from-drawio system.drawio 2 -o restored.flow`로 두 번째 페이지의 주문 순서도를 다시 꺼낼 수 있습니다.
- 한 장만 내보낼 때는 `mumu drawio rules.flow -o rules.drawio`, 오프라인에서 탐색할 때는 `mumu viewer rules.flow -o rules.html`을 사용하세요.
- `-o`는 새 파일만 만듭니다. 같은 이름의 파일이 있으면 출력 이름을 바꾸세요. 전체 명령은 `mumu --help`로 확인하세요.
- `mumu mcp [폴더]`는 에이전트가 실행하는 MCP 서버입니다. [에이전트와 함께 그리기](#mcp)를 참고하세요.

<a id="web"></a>

## 웹 편집기 실행

[GitHub Pages에서 열기](https://losnah-think.github.io/mumu/?edit)를 누르면 설치나 로그인 없이 예제로 시작합니다. 주소에 `?edit`나 `?example=`이 없으면 소개 페이지가 열립니다. 직접 빌드할 때는 아래 순서를 따르세요.

복제한 저장소에서 rustup과 Node.js 24를 사용합니다. 웹만 쓴다면 위의 CLI 설치는 생략해도 됩니다.

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli --version '=0.2.130'
npm --prefix web ci
sh scripts/build-web.sh
(cd web && ./node_modules/.bin/vite preview --host 127.0.0.1 --port 4310 --strictPort)
```

[로컬 편집기 열기](http://127.0.0.1:4310/?edit) → **승인 여부** 선택 → 노드 이름 변경 → **적용** 순서로 왼쪽 원문이 바뀌는지 확인하세요. 렌더링은 브라우저에서 WebAssembly로 처리합니다. 로컬 모델 연동은 [AI로 그리기](#model-api)를 참고하세요.

- 작업을 이어가려면 **내보내기**에서 현재 페이지를 문법 파일로, 전체 페이지와 원본을 프로젝트(`.flowproj`)로 저장하세요. 자동 저장은 [에이전트와 연결](#mcp)했을 때만 작업 폴더의 파일에 적용됩니다.
- Mermaid와 PlantUML은 일부 문법과 배치가 원본과 다를 수 있습니다. draw.io로 변환할 때도 도형과 서식이 달라질 수 있어 원본을 함께 보관하세요. [파일 교환 안내](skills/mumu/references/exchange.md)
- 프로젝트, 편집용 파일과 HTML에는 원문과 속성이 포함될 수 있습니다. 공유 전에 내용을 확인하세요.

## 검증

저장소 루트에서 `mumu audit examples/easy/first.flow showcase`로 연결과 배치를 검사합니다. 자동화에서는 명령 종료 코드와 JSON의 `passed`를 함께 확인하세요. [품질 검사 기준](docs/quality.md)

소스를 수정했다면 아래 명령으로 Rust와 웹 코드를 검사합니다. Rust 엔진을 바꾼 경우 웹 빌드도 다시 실행하세요.

```sh
cargo test --locked
npm --prefix web test
npm --prefix web run check
```

## 디자인과 라이선스

웹 편집기는 [DX Design System](https://dx-uiux-masterbook.vercel.app/design-system/)의 색상, 서체, 간격과 포커스 기준을 [CSS 토큰](web/src/dx.css)에 반영했습니다. [가로형 로고](web/public/mumu.svg)와 [정사각형 아이콘](web/public/mumu-icon.svg)은 SVG로 제공합니다.

MUMU 코드와 스킬은 [MIT 라이선스](LICENSE)로 배포합니다. 포함된 아이콘에는 다음 고지가 적용됩니다.

- Simple Icons 16.42.0에서 고른 브랜드 로고 35종 · [CC0 1.0과 상표 안내](src/icons/LOGO-LICENSE)
- Open Iconic 1.1.1 · Copyright (c) 2014 Waybury · [MIT](src/standalone/assets/ICON-LICENSE)
- Open Security Architecture 2.6 아이콘과 변형본 · [CC BY-SA 4.0 및 변경 내역](src/standalone/assets/OSA-LICENSE)
