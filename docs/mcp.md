# 에이전트와 캔버스 연결하기 (MCP)

`mumu mcp`를 에이전트에 등록하면 에이전트가 코드를 고치는 동안 같은 폴더의 `.flow` 파일을 함께 고치고, 열어 둔 MUMU 편집기가 그 변경을 바로 다시 그립니다. 편집기에서 단계 이름을 고치면 파일이 저장되고, 에이전트는 다음 차례에 무엇이 바뀌었는지 읽습니다.

- **MCP(Model Context Protocol)** 는 에이전트가 외부 도구를 호출하는 표준 규약입니다.
- **작업 폴더의 파일이 원본**입니다. 에이전트와 편집기는 같은 파일을 읽고 씁니다. MUMU 서버에는 문서를 보내지 않습니다.

## 연결하기

CLI를 한 번 설치합니다. macOS·Linux는 `~/.local/bin`에 설치합니다.

```sh
curl -fsSL https://github.com/losnah-think/mumu/releases/latest/download/install.sh | sh
```

Windows는 [최신 릴리스](https://github.com/losnah-think/mumu/releases/latest)에서 `mumu-x86_64-pc-windows-msvc.zip`을 받아 `mumu.exe`를 PATH 폴더에 넣습니다. Rust가 있으면 `cargo install --locked --git https://github.com/losnah-think/mumu --bin mumu`로 설치해도 됩니다.

프로젝트 폴더에서 사용하는 에이전트에 등록합니다.

```sh
claude mcp add mumu -- mumu mcp
```

```sh
codex mcp add mumu -- mumu mcp
```

설정 파일을 직접 쓰는 에이전트(Cursor, VS Code 등)는 아래 항목을 추가합니다.

```json
{ "mcpServers": { "mumu": { "command": "mumu", "args": ["mcp"] } } }
```

에이전트에게 "결제 흐름을 구현하면서 MUMU에 그려 줘"처럼 요청하세요. 에이전트가 `open_canvas`를 호출하면 기본 브라우저에 편집기가 열리고, 이후 변경은 열어 둔 화면에 바로 반영됩니다.

```text
mumu mcp [폴더] [--port 포트] [--editor 편집기 주소]
```

| 인자 | 기본값 | 설명 |
| --- | --- | --- |
| `폴더` | 현재 폴더 | 다이어그램 파일을 찾고 저장할 작업 폴더 |
| `--port` | 빈 포트 자동 선택 | 편집기가 접속할 이 기기 전용 포트 |
| `--editor` | `https://losnah-think.github.io/mumu/` | 열어 줄 편집기 주소. HTTPS이거나 `http://127.0.0.1`, `http://localhost`, `http://[::1]`이어야 합니다. |

## 에이전트가 쓰는 도구

| 도구 | 종류 | 하는 일 |
| --- | --- | --- |
| `get_canvas` | 읽기 | 작업 폴더의 다이어그램 목록, 편집기 연결 여부, 사용자가 보고 있는 파일과 선택한 단계 |
| `read_flow` | 읽기 | 원문, 단계와 연결, 검토 경고, 마지막으로 읽은 뒤 바뀐 내용 |
| `audit_flow` | 읽기 | 품질 검사(`standard`, `showcase`) 결과 |
| `write_flow` | 쓰기 | 문법을 검사한 뒤 파일을 저장하고 편집기에 표시 |
| `open_canvas` | 실행 | 기본 브라우저에서 편집기 열기 |

`write_flow`는 다음 경우 저장하지 않고 이유를 돌려줍니다.

- 문법 오류: 오류 행과 내용을 알려 줍니다.
- 읽지 않은 변경: 이미 있는 파일은 `read_flow`로 최신 내용을 읽은 뒤에만 덮어쓸 수 있습니다. 편집기에서 고친 내용이 지워지지 않게 하기 위한 규칙입니다.

## 편집기에서 일어나는 일

- 에이전트가 파일을 바꾸면 그림이 다시 그려지고 **변경 사항**에 추가·삭제·변경된 단계가 표시됩니다.
- 편집기에서 고친 내용은 문법이 올바를 때만 파일에 저장됩니다. 문법 오류가 있는 동안에는 저장을 미룹니다.
- 편집 중에 에이전트가 같은 파일을 바꾸면 덮어쓰지 않고 **내 편집 유지**와 **최신본 받기** 중에서 선택하게 합니다.
- 단계를 선택하면 에이전트가 `get_canvas`로 선택한 단계를 확인할 수 있습니다. "선택한 단계 앞에 재고 확인을 넣어 줘"처럼 요청할 수 있습니다.

## 보안

`mumu mcp`는 이 기기에서만 접속할 수 있는 주소(`127.0.0.1`)에 편집기용 통로를 엽니다.

- 실행할 때마다 새 접속 토큰을 만듭니다. 토큰은 편집기 주소의 `#` 뒤에 붙어 전달되며 서버 기록에 남지 않습니다. 편집기는 토큰을 주소 표시줄에서 지우고 이 탭에만 보관합니다.
- 통로는 `--editor`로 지정한 편집기 출처의 요청만 받습니다. 토큰이 없거나 출처가 다르면 거절합니다.
- 편집기는 작업 폴더 안에 이미 있는 다이어그램 파일(`.flow`, `.mmd`, `.mermaid`, `.puml`, `.plantuml`, `.pu`)만 읽고 고칠 수 있습니다. 새 파일은 에이전트만 만듭니다. 폴더 밖 경로, 숨김 폴더, 바로가기(심볼릭 링크)는 거절합니다.
- 파일은 256 KiB 이하의 UTF-8 문서만 다룹니다.
- 에이전트를 종료하면 통로도 닫힙니다.
- 배포된 편집기(`https://losnah-think.github.io/mumu/`)에서 처음 연결하면 Chrome이 이 컴퓨터의 앱에 연결해도 되는지 한 번 묻습니다. 허용해야 연결되고, 편집기는 대기 중인 권한 요청을 화면에 알립니다.
- 토큰은 `canvasUrl`에 담겨 에이전트에도 전달됩니다. 에이전트는 이미 같은 파일을 읽고 쓰므로 권한이 늘지 않습니다.
- 여러 계정이 함께 쓰는 Linux 서버에서는 브라우저를 여는 동안 실행 인자에 담긴 주소가 다른 계정에 보일 수 있습니다. 토큰으로 할 수 있는 일은 작업 폴더의 다이어그램 파일을 읽고 고치는 것까지입니다.

공식 편집기(HTTPS)에서 연결할 때 브라우저가 로컬 네트워크 접근을 물으면 이 사이트에서 허용하세요. Safari는 HTTPS 페이지에서 이 기기 주소로 연결하는 것을 막습니다. Chrome, Edge, Firefox를 쓰거나 [직접 빌드한 편집기](../README.md#web)를 `--editor http://127.0.0.1:4310/`으로 지정하세요.

## 편집기 통로 규격

편집기와 `mumu mcp` 사이의 HTTP 규격입니다. 주소는 `http://127.0.0.1:<포트>`입니다.

모든 요청에 적용되는 규칙입니다.

- `Host`는 `127.0.0.1:<포트>` 또는 `localhost:<포트>`여야 합니다.
- `Origin`이 있으면 편집기 출처와 같아야 합니다. `OPTIONS`는 `Origin`이 없으면 거절합니다.
- `OPTIONS`를 뺀 요청은 `Authorization: Bearer <토큰>`이 필요합니다.
- `Host`, `Origin`, `Authorization` 헤더가 두 번 이상 오면 거절합니다.
- 응답은 JSON(`application/json; charset=utf-8`)이며 `Cache-Control: no-store`, `Access-Control-Allow-Origin: <편집기 출처>`, `Vary: Origin`을 포함합니다.
- 거절 응답은 `{"error": "이유"}`입니다. 상태 코드는 401(토큰), 403(출처·Host), 404(없는 파일·없는 주소), 409(충돌), 413(크기), 422(문법·경로·본문 형식)입니다.

편집기 주소는 `<편집기 주소>?live=<포트>#<토큰>`입니다. 토큰은 16진수 64자입니다.

### `GET /v1/changes?since=<seq>`

작업 폴더에 바뀐 것이 생길 때까지 최대 25초 기다립니다. `since`가 없거나 현재 값과 다르면 바로 응답합니다. 바뀐 것이 없으면 204입니다.

```json
{
  "seq": 7,
  "workspace": "shop",
  "files": [{ "path": "docs/checkout.flow", "rev": "9f2c11aa03b4d7e1", "title": "결제", "kind": "flow" }],
  "focus": { "path": "docs/checkout.flow", "seq": 7 }
}
```

- `seq`는 변경이 감지될 때마다 1씩 늘어납니다.
- `rev`는 파일 내용에서 계산한 16진수 16자입니다. 내용이 같으면 값도 같습니다.
- `kind`는 다이어그램 종류입니다. 문법 오류가 있는 파일은 `title`이 파일 이름이고 `kind`가 `null`입니다.
- `focus`는 에이전트가 마지막으로 표시를 요청한 파일과 그 시점의 `seq`입니다. 없으면 `null`입니다.

### `GET /v1/file?path=<경로>`

```json
{ "path": "docs/checkout.flow", "rev": "9f2c11aa03b4d7e1", "source": "flow 결제:\n    start 주문\n" }
```

### `PUT /v1/file?path=<경로>`

요청 본문은 `{"source": "...", "base": "<편집을 시작한 rev>"}`입니다.

- 200 `{"rev": "..."}`: 저장했습니다.
- 409 `{"error": "...", "rev": "...", "source": "..."}`: 파일이 `base` 이후에 바뀌었습니다. 현재 내용을 함께 돌려줍니다.
- 422 `{"error": "...", "line": 3}`: 문법 오류입니다. `line`은 알 수 있을 때만 포함합니다.
- 404: 작업 폴더에 없는 파일입니다. 편집기는 파일을 새로 만들 수 없습니다.

### `POST /v1/view`

편집기가 보고 있는 파일과 선택한 단계를 알립니다. 요청 본문은 `{"path": "docs/checkout.flow", "selection": {"id": "pay", "label": "결제 승인", "line": 6}}`이고 선택이 없으면 `"selection": null`입니다. 성공하면 204입니다.

### 경로 규칙

- 작업 폴더 기준 상대 경로이며 구분자는 `/`입니다.
- 각 마디는 비어 있지 않고 `.`으로 시작하지 않으며 `\`, `:`과 제어 문자를 포함하지 않습니다. 전체 길이는 1024바이트 이하입니다.
- 확장자는 `flow`, `mmd`, `mermaid`, `puml`, `plantuml`, `pu` 중 하나입니다.
- 실제 위치가 작업 폴더 안이어야 하고 심볼릭 링크는 거절합니다.
- 폴더는 8단계까지 찾으며 이름이 `.`으로 시작하는 폴더와 `node_modules`, `target`, `dist`, `build`, `vendor`는 건너뜁니다. 다이어그램 파일은 경로순으로 200개까지 다루고, 폴더 항목은 한 번에 20,000개까지만 살핍니다.

## MCP 도구 규격

전송은 표준 입출력(stdio)의 줄 단위 JSON-RPC 2.0입니다. 도구 결과는 `content[0].text`에 JSON 문자열로 담깁니다. 실패하면 `isError`가 `true`이고 본문은 `{"error": "이유"}`입니다.

| 도구 | 입력 | 결과 |
| --- | --- | --- |
| `get_canvas` | 없음 | `workspace`, `canvasUrl`, `connected`, `viewing`(`path`, `selection`) 또는 `null`, `files`(`path`, `title`, `kind`, `rev`, `edited`) |
| `read_flow` | `path` | `path`, `rev`, `format`, `source`, `title`, `kind`, `nodes`(`id`, `label`, `kind`, `line`), `edges`(`from`, `to`, `label`, `line`), `warnings`(`code`, `line`, `message`), `changes` |
| `audit_flow` | `path`, `profile`(`standard` 기본, `showcase`) | 품질 검사 결과 |
| `write_flow` | `path`, `source`, `show`(기본 `true`) | `path`, `rev`, `created`, `title`, `nodes`, `edges`, `warnings`, `changes`, `canvasUrl`, `connected` |
| `open_canvas` | `path`(선택) | `canvasUrl`, `opened` |

- `connected`는 편집기가 최근 40초 안에 `GET /v1/changes`를 요청했으면 `true`입니다.
- `files[].edited`는 에이전트가 마지막으로 읽거나 쓴 뒤 파일 내용이 바뀌었으면 `true`입니다. 한 번도 읽지 않은 파일도 `true`입니다.
- `read_flow`의 `changes`는 에이전트가 마지막으로 읽거나 쓴 내용과 현재 내용의 차이입니다. 처음 읽으면 빈 목록입니다. 문법 오류가 있는 파일은 `source`와 `error`만 돌려줍니다.
- `write_flow`의 `nodes`와 `edges`는 개수이고, `changes`는 저장 전 파일과의 차이입니다.
- `audit_flow`는 Flow 문법 파일만 검사합니다.
