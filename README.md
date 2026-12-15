<img align="right" width="80" src="web/public/mumu-icon.svg" alt="MUMU">

# MUMU

업무 절차를 한 줄씩 적으면 MUMU가 흐름도를 그립니다. 그림에서 조건이나 단계 이름을 고치면 원문도 함께 바뀝니다. 웹 편집기와 명령줄 도구는 같은 Rust 엔진을 사용하며, [Codex 스킬](skills/mumu/SKILL.md)로도 그림을 만들고 검증할 수 있습니다.

**[웹에서 바로 그리기](https://losnah-think.github.io/mumu/)** · [Try an English example](https://losnah-think.github.io/mumu/?example=approval) · [English guide](README.en.md) · [Codex에 연결](#codex) · [CLI 설치](#cli) · [다이어그램 17종](docs/language.md)

[![그림에서 Review budget을 바꾸면 원문 3행이 함께 바뀌는 모습](docs/demo.gif)](https://losnah-think.github.io/mumu/?example=approval)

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

반려한 뒤 어떻게 처리할까요? [바로 종료](https://losnah-think.github.io/mumu/)와 [보완 후 재요청](https://losnah-think.github.io/mumu/?example=purchase)을 비교해 보세요. 재요청 예제에는 `goto 요청`이 있어 반복 경로가 표시됩니다. 승인하면 발주서를 만들고 정상적으로 끝납니다.

[들여쓰기 문법](docs/easy-flow.md)으로 마인드맵과 시퀀스 다이어그램도 그릴 수 있습니다.

<a id="codex"></a>

## Codex에 연결하기

Node.js와 Rust stable이 설치되어 있다면 프로젝트 폴더에서 스킬과 CLI를 설치하세요.

```sh
npx skills add losnah-think/mumu --skill mumu --agent codex
cargo install --locked --git https://github.com/losnah-think/mumu --bin mumu
```

Codex에서 스킬 설치를 요청할 수도 있습니다.

> `$skill-installer`로 [losnah-think/mumu의 skills/mumu](https://github.com/losnah-think/mumu/tree/main/skills/mumu)를 설치해 줘.

스킬은 작성과 검증 방법을 안내합니다. 파일을 렌더링하고 검사하려면 [CLI](#cli)도 설치하세요. 설치 후 새 대화에서 요청해 보세요.

> `$mumu`로 구매 요청 → 구매팀 검토 → 승인 절차를 그려 줘. 승인하면 발주하고 반려하면 보완 후 다시 요청해. 반복 경로를 확인하고 .flow 원본과 SVG를 저장해 줘.

<a id="cli"></a>

## CLI 설치와 사용

Git과 Rust stable을 준비하고 저장소를 복제합니다. 이후 명령은 저장소 루트에서 실행합니다.

```sh
git clone https://github.com/losnah-think/mumu.git
cd mumu
cargo install --locked --path .

mumu check examples/easy/first.flow
mumu render examples/easy/first.flow -o approval.svg
mumu drawio examples/easy/first.flow -o approval.drawio
mumu viewer examples/easy/first.flow -o approval.html
```

`-o`는 새 파일만 만듭니다. 같은 이름의 파일이 있으면 출력 이름을 바꾸세요. `mumu --help`에서 전체 명령을 확인할 수 있습니다.

<a id="web"></a>

## 웹 편집기 실행

[GitHub Pages에서 열기](https://losnah-think.github.io/mumu/)를 누르면 설치나 로그인 없이 구매 승인 예제로 시작합니다. 직접 빌드할 때는 아래 순서를 따르세요.

복제한 저장소에서 rustup과 Node.js 24를 사용합니다. 웹만 쓴다면 위의 CLI 설치는 생략해도 됩니다.

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli --version '=0.2.130'
npm --prefix web ci
sh scripts/build-web.sh
(cd web && ./node_modules/.bin/vite preview --host 127.0.0.1 --port 4310 --strictPort)
```

[로컬 편집기 열기](http://127.0.0.1:4310/) → **승인 여부** 선택 → 노드 이름 변경 → **적용** 순서로 왼쪽 원문이 바뀌는지 확인하세요. 브라우저에서 WebAssembly로 렌더링하며 별도 모델이나 API 키는 필요하지 않습니다.

- 작업을 이어가려면 **내보내기**에서 현재 페이지를 문법 파일로, 전체 페이지와 원본을 프로젝트(`.flowproj`)로 저장하세요. 자동 저장은 지원하지 않습니다.
- Mermaid와 PlantUML은 일부 문법과 배치가 원본과 다를 수 있습니다. draw.io로 변환할 때도 도형과 서식이 달라질 수 있어 원본을 함께 보관하세요. [파일 교환 안내](skills/mumu/references/exchange.md)
- 프로젝트, 편집용 파일과 HTML에는 원문과 속성이 포함될 수 있습니다. 공유 전에 내용을 확인하세요.

## 검증

`mumu audit examples/easy/first.flow showcase`로 연결과 배치를 검사합니다. 자동화에서는 명령 종료 코드와 JSON의 `passed`를 함께 확인하세요. [품질 검사 기준](docs/quality.md)

소스를 수정했다면 아래 명령으로 Rust와 웹 코드를 검사합니다. Rust 엔진을 바꾼 경우 웹 빌드도 다시 실행하세요.

```sh
cargo test --locked
npm --prefix web test
npm --prefix web run check
```

## 디자인과 라이선스

웹 편집기는 [DX Design System](https://dx-uiux-masterbook.vercel.app/design-system/)의 색상, 서체, 간격과 포커스 기준을 [CSS 토큰](web/src/dx.css)에 반영했습니다. [가로형 로고](web/public/mumu.svg)와 [정사각형 아이콘](web/public/mumu-icon.svg)은 SVG로 제공합니다.

MUMU 코드와 스킬은 [MIT 라이선스](LICENSE)로 배포합니다. 포함된 아이콘에는 다음 고지가 적용됩니다.

- Open Iconic 1.1.1 · Copyright (c) 2014 Waybury · [MIT](src/standalone/assets/ICON-LICENSE)
- Open Security Architecture 2.6 아이콘과 변형본 · [CC BY-SA 4.0 및 변경 내역](src/standalone/assets/OSA-LICENSE)
