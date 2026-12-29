//! `mumu mcp`: stdio MCP server plus a loopback HTTP channel for the editor.
//! The diagram files in the workspace folder are the only source of truth.
use flow_intelligence::{parse, quality, source};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    error::Error,
    fs,
    io::{BufRead, Cursor, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant, SystemTime},
};
use tiny_http::{Header, Method, Request, Response, Server};

const MAX_SOURCE: usize = 256 * 1024;
const MAX_BODY: usize = 1024 * 1024;
const MAX_FILES: usize = 200;
const MAX_DEPTH: usize = 8;
const EXTENSIONS: [&str; 6] = ["flow", "mmd", "mermaid", "puml", "plantuml", "pu"];
const SKIP_DIRS: [&str; 5] = ["node_modules", "target", "dist", "build", "vendor"];
const DEFAULT_EDITOR: &str = "https://losnah-think.github.io/mumu/";
const PROTOCOLS: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];
const INSTRUCTIONS: &str = "MUMU draws workflows next to the code. The diagram files in the workspace folder are the source of truth and the user watches them redraw live in the MUMU editor. While you implement or change a workflow in code, keep its .flow file in step: call write_flow after each step you add or change so the user sees the flow drawn as you work. At the start of a turn call get_canvas to see which file and step the user has selected and which files changed. Before overwriting an existing file call read_flow; its `changes` list what the user edited on the canvas, and those edits are requirements to carry into the code. Call open_canvas once if `connected` is false. Flow syntax: first line `flow <title>:`, one step per line indented by four spaces, `start <label>`, `end <label>`, `if <question> | <yes label>:` with `else <no label>:`, `<id> = <label>` to name a step, `goto <id>` to return to it. Presentation lines are optional and go after the steps: `dimension 2.5d` shows the drawing in 2.5D and `icon <id> \"server\"` puts an illustration on a named step; an unknown name is rejected with the list of names.";

struct Fail {
    status: u16,
    body: Value,
}

fn fail(status: u16, message: impl Into<String>) -> Fail {
    Fail {
        status,
        body: json!({ "error": message.into() }),
    }
}

fn syntax_fail(e: &str) -> Fail {
    let line = e
        .split_once("행 · ")
        .and_then(|(n, _)| n.parse::<usize>().ok());
    let mut f = fail(
        422,
        format!("저장 안 함 · 문법 오류 {e} · 오류 행 고친 뒤 다시 저장"),
    );
    if let Some(line) = line {
        f.body["line"] = json!(line);
    }
    f
}

struct Entry {
    rev: String,
    title: String,
    kind: Option<String>,
    mtime: Option<SystemTime>,
    size: u64,
}

#[derive(Default)]
struct State {
    seq: u64,
    files: BTreeMap<String, Entry>,
    focus: Option<(String, u64)>,
    viewing: Option<Value>,
    // Last rev and text the agent read or wrote, per path.
    seen: HashMap<String, (String, String)>,
    polled: Option<Instant>,
    scanned: Option<Instant>,
}

struct Shared {
    root: PathBuf,
    workspace: String,
    editor: String,
    origin: String,
    token: String,
    port: u16,
    state: Mutex<State>,
    wake: Condvar,
}

fn rev(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Path rule shared by the MCP tools and the HTTP channel. Returns the full
/// path and whether the file already exists.
fn resolve(root: &Path, path: &str) -> Result<(PathBuf, bool), Fail> {
    let reject = |why: &str| {
        fail(
            422,
            format!("경로 거절 · {why} · 작업 폴더 기준 상대 경로의 다이어그램 파일 지정"),
        )
    };
    if path.is_empty() || path.len() > 1024 {
        return Err(reject("빈 경로 또는 1024바이트 초과"));
    }
    if path.starts_with('/') {
        return Err(reject("절대 경로"));
    }
    if path.contains('\\') {
        return Err(reject("백슬래시 포함"));
    }
    if path.chars().any(char::is_control) {
        return Err(reject("제어 문자 포함"));
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() > MAX_DEPTH + 1 {
        return Err(reject("폴더 8단계 초과"));
    }
    for part in &parts {
        if part.is_empty() {
            return Err(reject("빈 마디"));
        }
        if *part == ".." {
            return Err(reject("상위 폴더 이동"));
        }
        if part.starts_with('.') {
            return Err(reject("숨김 마디"));
        }
        if part.contains(':') {
            return Err(reject("콜론 포함"));
        }
    }
    let name = parts[parts.len() - 1];
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    if !ext.is_some_and(|e| EXTENSIONS.contains(&e.as_str())) {
        return Err(reject("허용하지 않는 확장자"));
    }
    let mut full = root.to_path_buf();
    for (i, part) in parts.iter().enumerate() {
        full.push(part);
        let Ok(meta) = fs::symlink_metadata(&full) else {
            return Ok((root.join(path), false));
        };
        if meta.file_type().is_symlink() {
            return Err(reject("심볼릭 링크"));
        }
        let last = i == parts.len() - 1;
        if (last && !meta.is_file()) || (!last && !meta.is_dir()) {
            return Err(reject("파일 또는 폴더 종류 불일치"));
        }
    }
    if !fs::canonicalize(&full).is_ok_and(|p| p.starts_with(root)) {
        return Err(reject("작업 폴더 밖"));
    }
    Ok((full, true))
}

fn existing(root: &Path, path: &str) -> Result<PathBuf, Fail> {
    match resolve(root, path)? {
        (full, true) => Ok(full),
        _ => Err(fail(
            404,
            "파일 없음 · 작업 폴더에 없는 경로 · 파일 목록에서 경로 확인",
        )),
    }
}

fn read_bytes(full: &Path) -> Result<Vec<u8>, Fail> {
    let io = |_| fail(404, "파일 없음 · 읽기 실패 · 파일 목록에서 경로 확인");
    let mut data = Vec::new();
    fs::File::open(full)
        .map_err(io)?
        .take(MAX_SOURCE as u64 + 1)
        .read_to_end(&mut data)
        .map_err(io)?;
    if data.len() > MAX_SOURCE {
        return Err(fail(413, "읽기 안 함 · 256 KiB 초과 · 파일 나누기"));
    }
    Ok(data)
}

fn text(bytes: Vec<u8>) -> Result<String, Fail> {
    let s = String::from_utf8(bytes)
        .map_err(|_| fail(422, "읽기 안 함 · UTF-8 아님 · UTF-8로 저장"))?;
    if s.contains('\0') {
        return Err(fail(422, "읽기 안 함 · NUL 문자 포함 · NUL 문자 제거"));
    }
    Ok(s)
}

fn check_source(s: &str) -> Result<(), Fail> {
    if s.len() > MAX_SOURCE {
        return Err(fail(413, "저장 안 함 · 256 KiB 초과 · 파일 나누기"));
    }
    if s.contains('\0') {
        return Err(fail(422, "저장 안 함 · NUL 문자 포함 · NUL 문자 제거"));
    }
    Ok(())
}

fn describe(path: &str, bytes: &[u8]) -> (String, Option<String>) {
    let name = path.rsplit('/').next().unwrap_or(path).to_string();
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|t| source::inspect(t).ok())
        .map(|v| {
            let title = v["title"].as_str().unwrap_or(&name).to_string();
            (title, v["diagramType"].as_str().map(str::to_string))
        })
        .unwrap_or((name, None))
}

fn load(root: &Path, path: &str) -> Option<Entry> {
    let full = root.join(path);
    let meta = fs::symlink_metadata(&full).ok()?;
    if !meta.is_file() || meta.len() > MAX_SOURCE as u64 {
        return None;
    }
    let bytes = read_bytes(&full).ok()?;
    let (title, kind) = describe(path, &bytes);
    Some(Entry {
        rev: rev(&bytes),
        title,
        kind,
        mtime: meta.modified().ok(),
        size: meta.len(),
    })
}

fn walk(root: &Path, rel: &str, depth: usize, budget: &mut usize, out: &mut Vec<String>) {
    let Ok(dir) = fs::read_dir(root.join(rel)) else {
        return;
    };
    for e in dir.flatten() {
        // A home folder can hold millions of entries; stop early instead of stalling.
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        let (Ok(name), Ok(ft)) = (e.file_name().into_string(), e.file_type()) else {
            continue;
        };
        let path = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if ft.is_dir() {
            if depth < MAX_DEPTH && !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_str()) {
                walk(root, &path, depth + 1, budget, out);
            }
        } else if ft.is_file() && resolve(root, &path).is_ok() {
            out.push(path);
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn canvas_url(&self) -> String {
        format!("{}?live={}#{}", self.editor, self.port, self.token)
    }

    fn connected(st: &State) -> bool {
        st.polled
            .is_some_and(|t| t.elapsed() < Duration::from_secs(40))
    }

    fn refresh(&self, st: &mut State) {
        let mut changed = false;
        if st
            .scanned
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
        {
            st.scanned = Some(Instant::now());
            let mut found = vec![];
            walk(&self.root, "", 0, &mut 20_000, &mut found);
            found.sort();
            found.truncate(MAX_FILES);
            let before = st.files.len();
            st.files.retain(|p, _| found.binary_search(p).is_ok());
            changed |= st.files.len() != before;
            for p in found {
                if !st.files.contains_key(&p)
                    && let Some(e) = load(&self.root, &p)
                {
                    st.files.insert(p, e);
                    changed = true;
                }
            }
        }
        let mut gone = vec![];
        for (p, e) in st.files.iter_mut() {
            let meta = fs::symlink_metadata(self.root.join(p));
            let fresh = meta
                .as_ref()
                .is_ok_and(|m| m.is_file() && m.len() == e.size && m.modified().ok() == e.mtime);
            if fresh {
                continue;
            }
            match load(&self.root, p) {
                Some(n) => {
                    changed |= n.rev != e.rev;
                    *e = n;
                }
                None => gone.push(p.clone()),
            }
        }
        for p in gone {
            st.files.remove(&p);
            changed = true;
        }
        if changed {
            st.seq += 1;
            self.wake.notify_all();
        }
    }

    fn snapshot(&self, st: &State) -> Value {
        let files: Vec<_> = st
            .files
            .iter()
            .map(|(p, e)| json!({"path": p, "rev": e.rev, "title": e.title, "kind": e.kind}))
            .collect();
        json!({
            "seq": st.seq,
            "workspace": self.workspace,
            "files": files,
            "focus": st.focus.as_ref().map(|(p, s)| json!({"path": p, "seq": s})),
        })
    }

    /// Writes atomically and records the new state. The caller holds the lock
    /// for the whole check-then-write so editor and agent cannot interleave.
    fn store(&self, st: &mut State, path: &str, full: &Path, body: &str) -> Result<String, Fail> {
        let io = |_| {
            fail(
                422,
                "저장 안 함 · 파일 쓰기 실패 · 폴더 권한과 남은 공간 확인",
            )
        };
        let dir = full.parent().ok_or_else(|| io(()))?;
        fs::create_dir_all(dir).map_err(|_| io(()))?;
        let mut nonce = [0u8; 8];
        getrandom::getrandom(&mut nonce).map_err(|_| io(()))?;
        let tmp = dir.join(format!(".mumu-{}.tmp", hex(&nonce)));
        let result = (|| -> std::io::Result<()> {
            let mut f = fs::File::options()
                .write(true)
                .create_new(true)
                .open(&tmp)?;
            if let Ok(m) = fs::metadata(full) {
                f.set_permissions(m.permissions())?;
            }
            f.write_all(body.as_bytes())?;
            f.sync_all()?;
            fs::rename(&tmp, full)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
            return Err(io(()));
        }
        let r = rev(body.as_bytes());
        let (title, kind) = describe(path, body.as_bytes());
        let meta = fs::symlink_metadata(full).ok();
        st.files.insert(
            path.to_string(),
            Entry {
                rev: r.clone(),
                title,
                kind,
                mtime: meta.as_ref().and_then(|m| m.modified().ok()),
                size: body.len() as u64,
            },
        );
        st.seq += 1;
        self.wake.notify_all();
        Ok(r)
    }
}

fn diff(before: &str, after: &str) -> Vec<String> {
    if before == after {
        return vec![];
    }
    source::changes(before, after)
        .unwrap_or_else(|e| vec![format!("단계 비교 안 함 · {e} · source 전체 확인")])
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, Fail> {
    args[key]
        .as_str()
        .ok_or_else(|| fail(422, format!("입력 오류 · {key} 없음 · 문자열로 {key} 지정")))
}

fn get_canvas(s: &Shared) -> Value {
    let mut st = s.lock();
    s.refresh(&mut st);
    let files: Vec<_> = st
        .files
        .iter()
        .map(|(p, e)| {
            let edited = st.seen.get(p).is_none_or(|(r, _)| *r != e.rev);
            json!({"path": p, "title": e.title, "kind": e.kind, "rev": e.rev, "edited": edited})
        })
        .collect();
    json!({
        "workspace": s.workspace,
        "canvasUrl": s.canvas_url(),
        "connected": Shared::connected(&st),
        "viewing": st.viewing,
        "files": files,
    })
}

fn read_flow(s: &Shared, args: &Value) -> Result<Value, Fail> {
    let path = str_arg(args, "path")?;
    let bytes = read_bytes(&existing(&s.root, path)?)?;
    let r = rev(&bytes);
    let src = text(bytes)?;
    let changes = match s.lock().seen.insert(path.into(), (r.clone(), src.clone())) {
        Some((old_rev, old)) if old_rev != r => diff(&old, &src),
        _ => vec![],
    };
    let data = match source::inspect(&src) {
        Ok(v) => v,
        Err(e) => return Ok(json!({"source": src, "error": e})),
    };
    let d = &data["diagram"];
    let list = |key: &str, fields: &[&str]| -> Vec<Value> {
        d[key]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|x| {
                        fields
                            .iter()
                            .map(|f| (f.to_string(), x[*f].clone()))
                            .collect()
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok(json!({
        "path": path,
        "rev": r,
        "format": data["format"],
        "source": src,
        "title": data["title"],
        "kind": data["diagramType"],
        "nodes": list("nodes", &["id", "label", "kind", "line"]),
        "edges": list("edges", &["from", "to", "label", "line"]),
        "warnings": data["warnings"],
        "changes": changes,
    }))
}

fn audit_flow(s: &Shared, args: &Value) -> Result<Value, Fail> {
    let path = str_arg(args, "path")?;
    let profile = args["profile"].as_str().unwrap_or("standard");
    let src = text(read_bytes(&existing(&s.root, path)?)?)?;
    if source::format(&src) != "flow" {
        return Err(fail(
            422,
            "검사 안 함 · Flow 문법 파일 아님 · .flow 파일 지정",
        ));
    }
    let d = parse(&src).map_err(|e| {
        fail(
            422,
            format!("검사 안 함 · 문법 오류 {e} · read_flow로 오류 확인"),
        )
    })?;
    quality::audit(&d, profile).map_err(|e| {
        fail(
            422,
            format!("검사 안 함 · {e} · profile을 standard 또는 showcase로 지정"),
        )
    })
}

fn write_flow(s: &Shared, args: &Value) -> Result<Value, Fail> {
    let path = str_arg(args, "path")?;
    let body = str_arg(args, "source")?;
    let show = args["show"].as_bool().unwrap_or(true);
    let (full, exists) = resolve(&s.root, path)?;
    check_source(body)?;
    let data = source::inspect(body).map_err(|e| {
        fail(
            422,
            format!("저장 안 함 · 문법 오류 {e} · 오류 행 고친 뒤 다시 쓰기"),
        )
    })?;
    let mut st = s.lock();
    let mut changes = vec![];
    if exists {
        let bytes = read_bytes(&full)?;
        let current = rev(&bytes);
        match st.seen.get(path) {
            Some((r, _)) if *r == current => {}
            Some(_) => {
                return Err(fail(
                    409,
                    "저장 안 함 · 읽은 뒤 파일이 바뀜 · read_flow로 최신 내용 확인 후 다시 쓰기",
                ));
            }
            None => {
                return Err(fail(
                    409,
                    "저장 안 함 · 읽지 않은 기존 파일 · read_flow로 내용 확인 후 다시 쓰기",
                ));
            }
        }
        changes = diff(&text(bytes)?, body);
    }
    let r = s.store(&mut st, path, &full, body)?;
    st.seen.insert(path.into(), (r.clone(), body.into()));
    if show {
        st.focus = Some((path.into(), st.seq));
    }
    let count = |k: &str| data["diagram"][k].as_array().map_or(0, Vec::len);
    Ok(json!({
        "path": path,
        "rev": r,
        "created": !exists,
        "title": data["title"],
        "nodes": count("nodes"),
        "edges": count("edges"),
        "warnings": data["warnings"],
        "changes": changes,
        "canvasUrl": s.canvas_url(),
        "connected": Shared::connected(&st),
    }))
}

fn open_canvas(s: &Shared, args: &Value) -> Result<Value, Fail> {
    if let Some(path) = args["path"].as_str() {
        existing(&s.root, path)?;
        let mut st = s.lock();
        st.seq += 1;
        st.focus = Some((path.into(), st.seq));
        s.wake.notify_all();
    }
    let url = s.canvas_url();
    let mut cmd = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        let mut c = Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        Command::new("xdg-open")
    };
    // stdout belongs to the MCP protocol; the launcher must not write to it.
    let opened = cmd
        .arg(&url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|st| st.success());
    Ok(json!({"canvasUrl": url, "opened": opened}))
}

fn tools() -> Value {
    let path = json!({"type": "string", "description": "Path relative to the workspace folder, using / separators, e.g. docs/checkout.flow"});
    let read = json!({"readOnlyHint": true});
    json!([
        {
            "name": "get_canvas",
            "description": "List the diagram files in the workspace, whether the MUMU editor is connected, and the file and step the user is viewing or has selected. `edited` is true when a file changed since you last read or wrote it.",
            "inputSchema": {"type": "object", "properties": {}},
            "annotations": read,
        },
        {
            "name": "read_flow",
            "description": "Read a diagram file: source, steps, links, review warnings, and `changes` made since you last read or wrote it (user edits from the canvas). Required before overwriting an existing file.",
            "inputSchema": {"type": "object", "properties": {"path": path}, "required": ["path"]},
            "annotations": read,
        },
        {
            "name": "audit_flow",
            "description": "Run the quality audit on a Flow file.",
            "inputSchema": {"type": "object", "properties": {
                "path": path,
                "profile": {"type": "string", "enum": ["standard", "showcase"], "default": "standard"}
            }, "required": ["path"]},
            "annotations": read,
        },
        {
            "name": "write_flow",
            "description": "Check the syntax, save the diagram file and redraw it in the editor. Creates the file and folders if missing. An existing file is saved only if you read its latest version with read_flow.",
            "inputSchema": {"type": "object", "properties": {
                "path": path,
                "source": {"type": "string", "description": "Full diagram source (Flow, Mermaid or PlantUML), at most 256 KiB"},
                "show": {"type": "boolean", "default": true, "description": "Ask the editor to show this file"}
            }, "required": ["path", "source"]},
        },
        {
            "name": "open_canvas",
            "description": "Open the MUMU editor in the default browser, connected to this workspace.",
            "inputSchema": {"type": "object", "properties": {"path": path}},
        },
    ])
}

fn call(s: &Shared, params: &Value) -> Option<Value> {
    let args = &params["arguments"];
    let result = match params["name"].as_str()? {
        "get_canvas" => Ok(get_canvas(s)),
        "read_flow" => read_flow(s, args),
        "audit_flow" => audit_flow(s, args),
        "write_flow" => write_flow(s, args),
        "open_canvas" => open_canvas(s, args),
        _ => return None,
    };
    let (body, is_error) = match result {
        Ok(v) => (v, false),
        Err(f) => (json!({"error": f.body["error"]}), true),
    };
    Some(json!({"content": [{"type": "text", "text": body.to_string()}], "isError": is_error}))
}

fn rpc(s: &Shared, msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let error = |code: i64, message: &str| {
        Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}))
    };
    let Some(method) = msg["method"].as_str() else {
        return error(-32600, "Invalid Request");
    };
    let result = match method {
        "initialize" => {
            let asked = msg["params"]["protocolVersion"].as_str().unwrap_or("");
            let version = if PROTOCOLS.contains(&asked) {
                asked
            } else {
                PROTOCOLS[2]
            };
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "mumu", "version": env!("CARGO_PKG_VERSION")},
                "instructions": INSTRUCTIONS,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => match call(s, &msg["params"]) {
            Some(v) => v,
            None => return error(-32602, "Unknown tool"),
        },
        _ => return error(-32601, "Method not found"),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn header<'a>(req: &'a Request, name: &'static str) -> Result<Option<&'a str>, ()> {
    let mut found = req.headers().iter().filter(|h| h.field.equiv(name));
    let first = found.next().map(|h| h.value.as_str());
    // Duplicate security headers are ambiguous; refuse rather than pick one.
    if found.next().is_some() {
        return Err(());
    }
    Ok(first)
}

fn h(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("ascii header")
}

fn reply(s: &Shared, status: u16, body: Option<&Value>) -> Response<Cursor<Vec<u8>>> {
    let data = body.map(|b| b.to_string()).unwrap_or_default();
    Response::from_string(data)
        .with_status_code(status)
        .with_header(h("Content-Type", "application/json; charset=utf-8"))
        .with_header(h("Cache-Control", "no-store"))
        .with_header(h("Access-Control-Allow-Origin", &s.origin))
        .with_header(h("Vary", "Origin"))
}

/// Host, then Origin, then token. Anything unexpected is refused.
fn admit(s: &Shared, req: &Request) -> Result<(), Fail> {
    let host_ok = header(req, "Host").ok().flatten().is_some_and(|h| {
        let port = format!(":{}", s.port);
        h.strip_suffix(&port)
            .is_some_and(|n| n == "127.0.0.1" || n.eq_ignore_ascii_case("localhost"))
    });
    if !host_ok {
        return Err(fail(
            403,
            "접속 거절 · 허용하지 않는 Host · 127.0.0.1 주소로 연결",
        ));
    }
    let origin = header(req, "Origin")
        .map_err(|_| fail(403, "접속 거절 · Origin 중복 · 편집기에서 다시 연결"))?;
    let preflight = *req.method() == Method::Options;
    if origin.is_some_and(|o| o != s.origin) || (preflight && origin.is_none()) {
        return Err(fail(
            403,
            "접속 거절 · 허용하지 않는 출처 · --editor로 지정한 편집기에서 연결",
        ));
    }
    if preflight {
        return Ok(());
    }
    let token_ok = header(req, "Authorization")
        .ok()
        .flatten()
        .and_then(|a| a.strip_prefix("Bearer "))
        .is_some_and(|t| same(t.as_bytes(), s.token.as_bytes()));
    if !token_ok {
        return Err(fail(
            401,
            "접속 거절 · 토큰 없음 또는 불일치 · 편집기 주소로 다시 연결",
        ));
    }
    Ok(())
}

fn query(q: &str, key: &str) -> Option<String> {
    q.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k != key {
            return None;
        }
        let v = v.replace('+', " ");
        let decoded = percent_encoding::percent_decode_str(&v)
            .decode_utf8()
            .ok()?;
        Some(decoded.into_owned())
    })
}

fn body(req: &mut Request) -> Result<Value, Fail> {
    let too_big = || fail(413, "요청 거절 · 본문 1 MiB 초과 · 내용 줄이기");
    if req.body_length().is_some_and(|n| n > MAX_BODY) {
        return Err(too_big());
    }
    let mut data = Vec::new();
    req.as_reader()
        .take(MAX_BODY as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| fail(422, "요청 거절 · 본문 읽기 실패 · 다시 요청"))?;
    if data.len() > MAX_BODY {
        return Err(too_big());
    }
    let s =
        text(data).map_err(|_| fail(422, "요청 거절 · UTF-8 아님 또는 NUL 포함 · 본문 확인"))?;
    serde_json::from_str(&s).map_err(|_| fail(422, "요청 거절 · JSON 형식 오류 · 본문 확인"))
}

fn poll(s: &Shared, since: Option<u64>) -> (u16, Option<Value>) {
    let start = Instant::now();
    let mut st = s.lock();
    st.polled = Some(start);
    s.refresh(&mut st);
    while since == Some(st.seq) {
        let left = Duration::from_secs(25).saturating_sub(start.elapsed());
        if left.is_zero() {
            st.polled = Some(Instant::now());
            return (204, None);
        }
        st = s
            .wake
            .wait_timeout(st, left.min(Duration::from_millis(300)))
            .unwrap_or_else(|e| e.into_inner())
            .0;
        s.refresh(&mut st);
    }
    st.polled = Some(Instant::now());
    (200, Some(s.snapshot(&st)))
}

fn put_file(s: &Shared, path: &str, req: &mut Request) -> Result<Value, Fail> {
    let full = existing(&s.root, path)?;
    let input = body(req)?;
    let src = input["source"]
        .as_str()
        .ok_or_else(|| fail(422, "저장 안 함 · source 없음 · 문자열 source 지정"))?;
    let base = input["base"]
        .as_str()
        .ok_or_else(|| fail(422, "저장 안 함 · base 없음 · 편집을 시작한 rev 지정"))?;
    check_source(src)?;
    source::inspect(src).map_err(|e| syntax_fail(&e))?;
    let mut st = s.lock();
    let bytes = read_bytes(&full)?;
    let current = rev(&bytes);
    if !same(base.as_bytes(), current.as_bytes()) {
        let mut f = fail(
            409,
            "저장 안 함 · 편집을 시작한 뒤 파일이 바뀜 · 최신본 확인 후 다시 저장",
        );
        f.body["rev"] = json!(current);
        f.body["source"] = json!(String::from_utf8_lossy(&bytes));
        return Err(f);
    }
    let r = s.store(&mut st, path, &full, src)?;
    Ok(json!({"rev": r}))
}

fn view(s: &Shared, req: &mut Request) -> Result<(), Fail> {
    let input = body(req)?;
    let viewing = match input["path"].as_str() {
        None => None,
        Some(path) => {
            existing(&s.root, path)?;
            let sel = &input["selection"];
            let selection = sel.is_object().then(|| {
                let short = |k: &str| {
                    sel[k]
                        .as_str()
                        .map(|v| v.chars().take(200).collect::<String>())
                };
                json!({"id": short("id"), "label": short("label"), "line": sel["line"].as_u64()})
            });
            Some(json!({"path": path, "selection": selection}))
        }
    };
    s.lock().viewing = viewing;
    Ok(())
}

fn handle(s: &Shared, mut req: Request) {
    let url = req.url().to_string();
    let (route, q) = url.split_once('?').unwrap_or((&url, ""));
    let path = query(q, "path").unwrap_or_default();
    let method = req.method().clone();
    let result = match (method, route) {
        (Method::Get, "/v1/changes") => Ok(poll(s, query(q, "since").and_then(|v| v.parse().ok()))),
        (Method::Get, "/v1/file") => existing(&s.root, &path)
            .and_then(|full| read_bytes(&full))
            .and_then(|bytes| {
                let r = rev(&bytes);
                Ok((
                    200,
                    Some(json!({"path": path, "rev": r, "source": text(bytes)?})),
                ))
            }),
        (Method::Put, "/v1/file") => put_file(s, &path, &mut req).map(|v| (200, Some(v))),
        (Method::Post, "/v1/view") => view(s, &mut req).map(|_| (204, None)),
        _ => Err(fail(
            404,
            "주소 없음 · 지원하지 않는 요청 · 편집기 통로 규격 확인",
        )),
    };
    let response = match &result {
        Ok((status, b)) => reply(s, *status, b.as_ref()),
        Err(f) => reply(s, f.status, Some(&f.body)),
    };
    let _ = req.respond(response);
}

fn serve(server: Server, s: Arc<Shared>) {
    for req in server.incoming_requests() {
        match admit(&s, &req) {
            Err(f) => {
                let _ = req.respond(reply(&s, f.status, Some(&f.body)));
            }
            Ok(()) if *req.method() == Method::Options => {
                let _ = req.respond(
                    reply(&s, 204, None)
                        .with_header(h("Access-Control-Allow-Methods", "GET, PUT, POST, OPTIONS"))
                        .with_header(h(
                            "Access-Control-Allow-Headers",
                            "authorization, content-type",
                        ))
                        .with_header(h("Access-Control-Allow-Private-Network", "true"))
                        .with_header(h("Access-Control-Max-Age", "600")),
                );
            }
            Ok(()) => {
                let s = s.clone();
                thread::spawn(move || handle(&s, req));
            }
        }
    }
}

/// Accepts https:// or loopback http:// and returns (editor URL, origin).
fn editor_origin(url: &str) -> Result<(String, String), String> {
    let bad = || {
        format!(
            "편집기 주소 거절 · {url} · https:// 또는 http://127.0.0.1, http://localhost, http://[::1] 주소 지정"
        )
    };
    let (scheme, rest) = url.split_once("://").ok_or_else(bad)?;
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest
        .split('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !url.is_ascii()
        || url.contains(['?', '#', '@', '\\', ' '])
        || url.chars().any(|c| c.is_control())
    {
        return Err(bad());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if h.starts_with('[') == h.ends_with(']') => {
            if p.parse::<u16>().is_err() {
                return Err(bad());
            }
            (h.to_string(), Some(p))
        }
        _ => (authority.clone(), None),
    };
    let allowed = match scheme.as_str() {
        "https" => {
            host.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-.[]:".contains(c))
                && !host.is_empty()
        }
        "http" => matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]"),
        _ => false,
    };
    if !allowed {
        return Err(bad());
    }
    let default = if scheme == "https" { "443" } else { "80" };
    let origin = match port {
        Some(p) if p != default => format!("{scheme}://{host}:{p}"),
        _ => format!("{scheme}://{host}"),
    };
    Ok((url.to_string(), origin))
}

pub fn run(args: &[&str]) -> Result<(), Box<dyn Error>> {
    let (mut folder, mut port, mut editor): (Option<&str>, u16, &str) = (None, 0, DEFAULT_EDITOR);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match *arg {
            "--port" => port = it.next().ok_or("--port 값 없음")?.parse()?,
            "--editor" => editor = it.next().ok_or("--editor 값 없음")?,
            a if !a.starts_with('-') && folder.is_none() => folder = Some(a),
            a => {
                return Err(format!(
                    "알 수 없는 인자 · {a} · mumu mcp [폴더] [--port 포트] [--editor 편집기 주소]"
                )
                .into());
            }
        }
    }
    let (editor, origin) = editor_origin(editor)?;
    let root = fs::canonicalize(folder.unwrap_or("."))?;
    if !root.is_dir() {
        return Err("작업 폴더 아님 · 폴더 경로 지정".into());
    }
    let server = Server::http(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let port = server
        .server_addr()
        .to_ip()
        .ok_or("편집기 통로 열기 실패")?
        .port();
    let mut secret = [0u8; 32];
    getrandom::getrandom(&mut secret).map_err(|e| e.to_string())?;
    let shared = Arc::new(Shared {
        workspace: root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        root,
        editor,
        origin,
        token: hex(&secret),
        port,
        state: Mutex::new(State {
            seq: 1,
            ..State::default()
        }),
        wake: Condvar::new(),
    });
    {
        let mut st = shared.lock();
        shared.refresh(&mut st);
    }
    eprintln!(
        "mumu mcp · 작업 폴더 {} · 편집기 통로 127.0.0.1:{port}",
        shared.root.display()
    );
    let http = shared.clone();
    thread::spawn(move || serve(server, http));

    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Err(_) => Some(
                json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Parse error"}}),
            ),
            Ok(Value::Array(batch)) => {
                let items: Vec<_> = batch.iter().filter_map(|m| rpc(&shared, m)).collect();
                (!items.is_empty()).then_some(Value::Array(items))
            }
            Ok(msg) => rpc(&shared, &msg),
        };
        if let Some(r) = reply {
            writeln!(out, "{r}")?;
            out.flush()?;
        }
    }
    Ok(())
}
