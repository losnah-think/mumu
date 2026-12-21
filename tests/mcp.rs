use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};

const ORIGIN: &str = "https://losnah-think.github.io";
const FLOW: &str = "flow 결제:\n    start 주문\n    pay = 결제 승인\n    end 완료\n";

struct Mcp {
    child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
    id: u64,
    dir: PathBuf,
    port: u16,
    token: String,
}

impl Mcp {
    fn start() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mumu-mcp-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let dir = fs::canonicalize(dir).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_mumu"))
            .arg("mcp")
            .arg(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut m = Mcp {
            stdin: child.stdin.take().unwrap(),
            out: BufReader::new(child.stdout.take().unwrap()),
            child,
            id: 0,
            dir,
            port: 0,
            token: String::new(),
        };
        let init = m.request("initialize", json!({"protocolVersion": "2025-06-18"}));
        assert_eq!(init["protocolVersion"], "2025-06-18");
        m.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        let url = m.tool("get_canvas", json!({})).0["canvasUrl"]
            .as_str()
            .unwrap()
            .to_string();
        let (_, rest) = url.split_once("?live=").unwrap();
        let (port, token) = rest.split_once('#').unwrap();
        m.port = port.parse().unwrap();
        m.token = token.to_string();
        assert_eq!(m.token.len(), 64);
        m
    }

    fn send(&mut self, msg: &Value) {
        writeln!(self.stdin, "{msg}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn line(&mut self) -> Value {
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn raw(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let id = self.id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let reply = self.line();
        assert_eq!(reply["id"], id);
        reply
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.raw(method, params)["result"].clone()
    }

    fn tool(&mut self, name: &str, args: Value) -> (Value, bool) {
        let r = self.request("tools/call", json!({"name": name, "arguments": args}));
        let body = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
        (body, r["isError"] == true)
    }

    fn http(
        &self,
        method: &str,
        target: &str,
        extra: &[(&str, &str)],
        body: &str,
    ) -> (u16, String, String) {
        let auth = format!("Bearer {}", self.token);
        let host = format!("127.0.0.1:{}", self.port);
        let mut headers = vec![
            ("Host", host.as_str()),
            ("Origin", ORIGIN),
            ("Authorization", auth.as_str()),
        ];
        for (k, v) in extra {
            headers.retain(|(h, _)| h != k);
            if !v.is_empty() {
                headers.push((k, v));
            }
        }
        raw_http(self.port, method, target, &headers, body)
    }

    fn json(&self, method: &str, target: &str, body: &str) -> (u16, Value) {
        let (status, _, text) = self.http(method, target, &[], body);
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn raw_http(
    port: u16,
    method: &str,
    target: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, String, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(40))).unwrap();
    let mut req = format!(
        "{method} {target} HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let (head, text) = out.split_once("\r\n\r\n").unwrap();
    let status = head[9..12].parse().unwrap();
    (status, head.to_string(), text.to_string())
}

fn seq(m: &Mcp) -> u64 {
    let (status, v) = m.json("GET", "/v1/changes", "");
    assert_eq!(status, 200);
    v["seq"].as_u64().unwrap()
}

#[test]
fn mcp_round_trip() {
    let mut m = Mcp::start();
    let other = m.request("initialize", json!({"protocolVersion": "1999-01-01"}));
    assert_eq!(other["protocolVersion"], "2025-06-18");
    assert_eq!(other["serverInfo"]["name"], "mumu");
    assert!(
        other["instructions"]
            .as_str()
            .unwrap()
            .contains("write_flow")
    );
    assert_eq!(m.raw("nope", json!({}))["error"]["code"], -32601);
    m.stdin.write_all(b"{broken\n").unwrap();
    assert_eq!(m.line()["error"]["code"], -32700);
    assert!(m.request("ping", json!({})).is_object());

    let tools = m.request("tools/list", json!({}));
    let names: Vec<_> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "get_canvas",
            "read_flow",
            "audit_flow",
            "write_flow",
            "open_canvas"
        ]
    );
    assert_eq!(tools["tools"][0]["annotations"]["readOnlyHint"], true);

    let (w, err) = m.tool(
        "write_flow",
        json!({"path": "docs/checkout.flow", "source": FLOW}),
    );
    assert!(!err, "{w}");
    assert_eq!(w["created"], true);
    assert_eq!(w["nodes"], 3);
    assert_eq!(w["title"], "결제");
    assert_eq!(
        fs::read_to_string(m.dir.join("docs/checkout.flow")).unwrap(),
        FLOW
    );

    let (r, err) = m.tool("read_flow", json!({"path": "docs/checkout.flow"}));
    assert!(!err, "{r}");
    assert_eq!(r["rev"], w["rev"]);
    assert_eq!(r["changes"], json!([]));
    assert!(
        r["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["id"] == "pay" && n["label"] == "결제 승인")
    );

    let (c, _) = m.tool("get_canvas", json!({}));
    assert_eq!(c["files"][0]["path"], "docs/checkout.flow");
    assert_eq!(c["files"][0]["kind"], "flow");
    assert_eq!(c["files"][0]["edited"], false);
    assert_eq!(c["connected"], false);

    let (bad, err) = m.tool(
        "write_flow",
        json!({"path": "x.flow", "source": "flow 결제:\n    goto nowhere\n"}),
    );
    assert!(err);
    assert!(bad["error"].as_str().unwrap().contains("2행"));
    let (a, err) = m.tool("audit_flow", json!({"path": "docs/checkout.flow"}));
    assert!(!err && a["profile"] == "standard", "{a}");
}

#[test]
fn editor_channel() {
    let mut m = Mcp::start();
    let (w, _) = m.tool(
        "write_flow",
        json!({"path": "checkout.flow", "source": FLOW}),
    );
    let rev = w["rev"].as_str().unwrap().to_string();

    assert_eq!(
        m.http("GET", "/v1/changes", &[("Authorization", "")], "").0,
        401
    );
    assert_eq!(
        m.http("GET", "/v1/changes", &[("Authorization", "Bearer 00")], "")
            .0,
        401
    );
    assert_eq!(
        m.http(
            "GET",
            "/v1/changes",
            &[("Origin", "https://evil.example")],
            ""
        )
        .0,
        403
    );
    assert_eq!(
        m.http("GET", "/v1/changes", &[("Host", "evil.example")], "")
            .0,
        403
    );
    let host = format!("localhost:{}", m.port);
    assert_eq!(
        m.http("GET", "/v1/changes", &[("Host", &host), ("Origin", "")], "")
            .0,
        200
    );

    let (status, head, _) = m.http("OPTIONS", "/v1/file", &[("Authorization", "")], "");
    assert_eq!(status, 204);
    let head = head.to_ascii_lowercase();
    assert!(head.contains(&format!("access-control-allow-origin: {ORIGIN}")));
    assert!(head.contains("access-control-allow-private-network: true"));
    assert!(head.contains("access-control-allow-methods: get, put, post, options"));
    assert_eq!(
        m.http(
            "OPTIONS",
            "/v1/file",
            &[("Origin", "http://evil.example")],
            ""
        )
        .0,
        403
    );

    let (status, head, text) = m.http("GET", "/v1/changes", &[], "");
    assert_eq!(status, 200);
    assert!(
        head.to_ascii_lowercase()
            .contains("cache-control: no-store")
    );
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["files"][0]["rev"], rev);
    assert_eq!(v["focus"]["path"], "checkout.flow");

    let (status, f) = m.json("GET", "/v1/file?path=checkout.flow", "");
    assert_eq!(status, 200);
    assert_eq!(f["source"], FLOW);

    let edited = FLOW.replace("결제 승인", "카드 결제");
    let put = |m: &Mcp, path: &str, source: &str, base: &str| {
        m.json(
            "PUT",
            &format!("/v1/file?path={path}"),
            &json!({"source": source, "base": base}).to_string(),
        )
    };
    let (status, saved) = put(&m, "checkout.flow", &edited, &rev);
    assert_eq!(status, 200, "{saved}");
    assert_eq!(
        fs::read_to_string(m.dir.join("checkout.flow")).unwrap(),
        edited
    );

    let (status, conflict) = put(&m, "checkout.flow", FLOW, &rev);
    assert_eq!(status, 409);
    assert_eq!(conflict["source"], edited);
    assert_eq!(conflict["rev"], saved["rev"]);
    let (status, broken) = put(
        &m,
        "checkout.flow",
        "flow 결제:\n    goto nowhere\n",
        saved["rev"].as_str().unwrap(),
    );
    assert_eq!(status, 422);
    assert_eq!(broken["line"], 2);
    assert_eq!(put(&m, "missing.flow", FLOW, &rev).0, 404);
    let big = json!({"source": "x".repeat(300 * 1024), "base": rev}).to_string();
    assert_eq!(m.json("PUT", "/v1/file?path=checkout.flow", &big).0, 413);

    let (c, _) = m.tool("get_canvas", json!({}));
    assert_eq!(c["connected"], true);
    assert_eq!(c["files"][0]["edited"], true);
    let (refused, err) = m.tool(
        "write_flow",
        json!({"path": "checkout.flow", "source": FLOW}),
    );
    assert!(err);
    assert!(refused["error"].as_str().unwrap().starts_with("저장 안 함"));
    assert_eq!(
        fs::read_to_string(m.dir.join("checkout.flow")).unwrap(),
        edited
    );

    let (r, _) = m.tool("read_flow", json!({"path": "checkout.flow"}));
    let changes = r["changes"].to_string();
    assert!(changes.contains("카드 결제"), "{changes}");
    let (_, err) = m.tool(
        "write_flow",
        json!({"path": "checkout.flow", "source": edited}),
    );
    assert!(!err);

    let view = json!({"path": "checkout.flow", "selection": {"id": "pay", "label": "카드 결제", "line": 3}});
    assert_eq!(m.http("POST", "/v1/view", &[], &view.to_string()).0, 204);
    let (c, _) = m.tool("get_canvas", json!({}));
    assert_eq!(c["viewing"]["selection"]["id"], "pay");
    assert_eq!(m.http("GET", "/v2/nothing", &[], "").0, 404);
}

#[test]
fn path_rules() {
    let mut m = Mcp::start();
    let outside = m.dir.with_extension("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("x.flow"), FLOW).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, m.dir.join("link")).unwrap();
        std::os::unix::fs::symlink(outside.join("x.flow"), m.dir.join("one.flow")).unwrap();
    }
    for path in [
        "../x.flow",
        "/etc/x.flow",
        ".git/x.flow",
        "a.txt",
        "a\\b.flow",
        "a//b.flow",
        "link/x.flow",
        "one.flow",
        "link/new.flow",
    ] {
        let (v, err) = m.tool("write_flow", json!({"path": path, "source": FLOW}));
        assert!(err, "{path} accepted");
        assert!(
            v["error"].as_str().unwrap().starts_with("경로 거절"),
            "{path}: {v}"
        );
        let (_, err) = m.tool("read_flow", json!({"path": path}));
        assert!(err, "{path} readable");
    }
    for path in [
        "..%2Fx.flow",
        "%2Fetc%2Fx.flow",
        "link%2Fx.flow",
        "one.flow",
    ] {
        assert_eq!(
            m.http("GET", &format!("/v1/file?path={path}"), &[], "").0,
            422,
            "{path}"
        );
    }
    assert_eq!(fs::read_to_string(outside.join("x.flow")).unwrap(), FLOW);
    let (_, err) = m.tool(
        "write_flow",
        json!({"path": "a/b/c.mmd", "source": "flowchart TD\n  A --> B\n"}),
    );
    assert!(!err);
    let (c, _) = m.tool("get_canvas", json!({}));
    assert_eq!(c["files"].as_array().unwrap().len(), 1);
    fs::remove_dir_all(outside).unwrap();
}

#[test]
fn long_poll_and_disk_edits() {
    let mut m = Mcp::start();
    m.tool("write_flow", json!({"path": "a.flow", "source": FLOW}));
    let since = seq(&m);
    assert_eq!(
        m.http("GET", &format!("/v1/changes?since={}", since - 1), &[], "")
            .0,
        200
    );

    let (port, token) = (m.port, m.token.clone());
    let waiter = thread::spawn(move || {
        let start = Instant::now();
        let auth = format!("Bearer {token}");
        let host = format!("127.0.0.1:{port}");
        let headers = [
            ("Host", host.as_str()),
            ("Origin", ORIGIN),
            ("Authorization", auth.as_str()),
        ];
        let (status, _, text) = raw_http(
            port,
            "GET",
            &format!("/v1/changes?since={since}"),
            &headers,
            "",
        );
        (status, text, start.elapsed())
    });
    thread::sleep(Duration::from_millis(500));
    m.tool("read_flow", json!({"path": "a.flow"}));
    m.tool(
        "write_flow",
        json!({"path": "a.flow", "source": FLOW.replace("완료", "끝")}),
    );
    let (status, text, took) = waiter.join().unwrap();
    assert_eq!(status, 200);
    assert!(took < Duration::from_secs(25));
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v["seq"].as_u64().unwrap() > since);

    // An agent editing the file with its own tools, not write_flow.
    let since = seq(&m);
    let changed = FLOW.replace("주문", "장바구니");
    fs::write(m.dir.join("a.flow"), &changed).unwrap();
    fs::write(m.dir.join("b.flow"), FLOW).unwrap();
    let start = Instant::now();
    let (status, v) = m.json("GET", &format!("/v1/changes?since={since}"), "");
    assert_eq!(status, 200);
    assert!(start.elapsed() < Duration::from_secs(5));
    let mut found = v;
    while found["files"].as_array().unwrap().len() < 2 && start.elapsed() < Duration::from_secs(10)
    {
        found = m
            .json("GET", &format!("/v1/changes?since={}", found["seq"]), "")
            .1;
    }
    let files = found["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    let (_, f) = m.json("GET", "/v1/file?path=a.flow", "");
    assert_eq!(files[0]["rev"], f["rev"]);
    assert_eq!(f["source"], changed);
    let (c, _) = m.tool("get_canvas", json!({}));
    assert!(
        c["files"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["edited"] == true)
    );
}
