//! End-to-end tests for the stdio MCP server: spawn `__CLI_BIN__ mcp`,
//! drive line-delimited JSON-RPC sessions, and assert the response shapes.

use std::io::{BufRead, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};

use serde_json::{json, Value};
use tempfile::TempDir;

const SENTINEL: &str = "top\n__TOPIC__.example.violation one\n";

struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    reader: std::io::BufReader<std::process::ChildStdout>,
}

impl Session {
    fn new(dir: &Path) -> Self {
        let mut child = Command::new(assert_cmd::cargo::cargo_bin("__CLI_BIN__"))
            .arg("mcp")
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn mcp server");
        let stdin = child.stdin.take().expect("stdin pipe");
        let reader = std::io::BufReader::new(child.stdout.take().expect("stdout pipe"));
        Session {
            child,
            stdin: Some(stdin),
            reader,
        }
    }

    fn send(&mut self, req: Value) {
        self.send_line(&req.to_string());
    }

    fn send_line(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().expect("stdin open");
        writeln!(stdin, "{line}").expect("write line");
        stdin.flush().expect("flush line");
    }

    fn send_bytes(&mut self, bytes: &[u8]) {
        let stdin = self.stdin.as_mut().expect("stdin open");
        stdin.write_all(bytes).expect("write bytes");
        stdin.flush().expect("flush bytes");
    }

    fn read(&mut self) -> Value {
        let mut line = String::new();
        self.reader.read_line(&mut line).expect("read line");
        assert!(!line.is_empty(), "server closed stdout");
        serde_json::from_str(&line).unwrap_or_else(|error| panic!("bad JSON {line}: {error}"))
    }

    /// Send one request and read the one response line it produces.
    fn call(&mut self, id: i64, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        self.read()
    }

    /// Close stdin and wait for a clean exit.
    fn finish(mut self) {
        self.stdin.take();
        let status = self.child.wait().expect("wait for server");
        assert!(status.success(), "server exit: {status}");
        std::mem::forget(self);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn repo(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().expect("temp dir");
    for (name, text) in files {
        let path = dir.path().join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("parent dir");
        }
        std::fs::write(&path, text).expect("write file");
    }
    dir
}

/// The single text content of a successful or failed tool result.
fn tool_text(resp: &Value) -> String {
    resp["result"]["content"][0]["text"]
        .as_str()
        .expect("text content")
        .to_string()
}

fn cli_output(dir: &Path, args: &[&str]) -> String {
    let output = assert_cmd::Command::cargo_bin("__CLI_BIN__")
        .expect("CLI binary")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run cli");
    assert!(
        output.status.success(),
        "cli failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .trim_end_matches('\n')
        .to_string()
}

#[test]
fn initialize_reports_identity_and_capabilities() {
    let dir = TempDir::new().expect("temp dir");
    let mut s = Session::new(dir.path());
    let resp = s.call(1, "initialize", json!({}));
    assert_eq!(resp["jsonrpc"], "2.0");
    assert_eq!(resp["id"], 1);
    assert_eq!(resp["result"]["protocolVersion"], "2024-11-05");
    assert_ne!(resp["result"]["capabilities"]["tools"], Value::Null);
    assert_eq!(resp["result"]["serverInfo"]["name"], "__CLI_BIN__");
    assert_eq!(
        resp["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );
}

#[test]
fn string_ids_are_echoed_back() {
    let dir = TempDir::new().expect("temp dir");
    let mut s = Session::new(dir.path());
    s.send(json!({"jsonrpc": "2.0", "id": "abc-123", "method": "ping"}));
    let resp = s.read();
    assert_eq!(resp["id"], "abc-123");
    assert_eq!(resp["result"], json!({}));
}

#[test]
fn tools_list_covers_check_and_rules() {
    let dir = TempDir::new().expect("temp dir");
    let mut s = Session::new(dir.path());
    let resp = s.call(1, "tools/list", json!({}));
    let tools = resp["result"]["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 2);
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().expect("name"))
        .collect();
    assert_eq!(names, ["check", "rules"]);
    for tool in tools {
        assert!(!tool["description"]
            .as_str()
            .expect("description")
            .is_empty());
        assert_eq!(tool["inputSchema"]["type"], "object");
        assert_eq!(tool["inputSchema"]["required"], json!([]));
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
    }
    let check = &tools[0]["inputSchema"]["properties"];
    assert_eq!(check["path"]["type"], "string");
    assert_eq!(check["text"]["type"], "string");
    assert_eq!(check["name"]["type"], "string");
    assert_eq!(check["config"]["type"], "string");
    assert_eq!(check["only"]["type"], "array");
    assert_eq!(check["skip"]["type"], "array");
    assert_eq!(check["strict"]["type"], "boolean");
    assert_eq!(check["format"]["type"], "string");
    assert_eq!(check["format"]["enum"], json!(["human", "json", "github"]));
    assert_eq!(tools[1]["inputSchema"]["properties"], json!({}));
}

#[test]
fn batch_requests_are_answered_per_item() {
    let dir = TempDir::new().expect("temp dir");
    let mut s = Session::new(dir.path());
    // A batch mixing requests and notifications answers only the
    // requests, one response line each.
    s.send(json!([
        {"jsonrpc": "2.0", "id": 1, "method": "ping"},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "ping"}
    ]));
    let first = s.read();
    let second = s.read();
    assert_eq!(first["id"], 1);
    assert_eq!(first["result"], json!({}));
    assert_eq!(second["id"], 2);
    assert_eq!(second["result"], json!({}));

    // An empty batch carries no requests and gets no response.
    s.send(json!([]));
    s.send(json!({"jsonrpc": "2.0", "id": 3, "method": "ping"}));
    let resp = s.read();
    assert_eq!(resp["id"], 3);
    assert_eq!(resp["result"], json!({}));
}

#[test]
fn notifications_get_no_response() {
    let dir = TempDir::new().expect("temp dir");
    let mut s = Session::new(dir.path());
    s.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    s.send(json!({"jsonrpc": "2.0", "method": "whatever/unknown"}));
    s.send(json!({"jsonrpc": "2.0", "id": 7, "method": "ping"}));
    let resp = s.read();
    assert_eq!(resp["id"], 7);
    assert_eq!(resp["result"], json!({}));
}

#[test]
fn check_text_defaults_to_json_and_honors_name() {
    let dir = TempDir::new().expect("temp dir");
    let mut s = Session::new(dir.path());
    let resp = s.call(
        1,
        "tools/call",
        json!({"name": "check", "arguments": {"text": SENTINEL, "name": "doc.md"}}),
    );
    assert_eq!(resp["result"]["isError"], false, "{resp}");
    let report: Value = serde_json::from_str(&tool_text(&resp)).expect("report json");
    assert_eq!(report["schema_version"], "1");
    assert_eq!(report["files_checked"], 1);
    assert_eq!(report["summary"]["warnings"], 1);
    assert_eq!(report["findings"][0]["path"], "doc.md");

    let resp = s.call(
        2,
        "tools/call",
        json!({"name": "check", "arguments": {"text": SENTINEL}}),
    );
    let report: Value = serde_json::from_str(&tool_text(&resp)).expect("report json");
    assert_eq!(report["findings"][0]["path"], "<stdin>");
}

#[test]
fn check_strict_marks_findings_as_errors() {
    let dir = TempDir::new().expect("temp dir");
    let mut s = Session::new(dir.path());
    let resp = s.call(
        1,
        "tools/call",
        json!({"name": "check", "arguments": {"text": SENTINEL, "strict": true}}),
    );
    assert_eq!(resp["result"]["isError"], true, "{resp}");
    let report: Value = serde_json::from_str(&tool_text(&resp)).expect("report json");
    assert_eq!(report["summary"]["warnings"], 1);
}

#[test]
fn check_path_reads_files_from_disk() {
    let dir = repo(&[("a.md", SENTINEL)]);
    let mut s = Session::new(dir.path());
    let resp = s.call(1, "tools/call", json!({"name": "check", "arguments": {}}));
    assert_eq!(resp["result"]["isError"], false, "{resp}");
    let report: Value = serde_json::from_str(&tool_text(&resp)).expect("report json");
    assert_eq!(report["files_checked"], 1);
    assert_eq!(report["findings"][0]["path"], "a.md");

    let resp = s.call(
        2,
        "tools/call",
        json!({"name": "check", "arguments": {"path": "a.md"}}),
    );
    let report: Value = serde_json::from_str(&tool_text(&resp)).expect("report json");
    assert_eq!(report["files_checked"], 1);
}

#[test]
fn check_config_arg_replaces_discovery() {
    let dir = repo(&[
        (
            ".pjh-style.toml",
            "version = 1\n\n[rules]\ndisable = [\"__TOPIC__\"]\n",
        ),
        ("alt.toml", "version = 1\n"),
        ("a.md", SENTINEL),
    ]);
    let mut s = Session::new(dir.path());
    let resp = s.call(
        1,
        "tools/call",
        json!({"name": "check", "arguments": {"config": "alt.toml"}}),
    );
    assert_eq!(resp["result"]["isError"], false, "{resp}");
    let report: Value = serde_json::from_str(&tool_text(&resp)).expect("report json");
    assert_eq!(report["summary"]["warnings"], 1);
}

#[test]
fn check_applies_discovered_config() {
    let dir = repo(&[
        (
            ".pjh-style.toml",
            "version = 1\nignore = [\"*.gen.md\"]\n\n[rules]\ndisable = [\"__TOPIC__\"]\n",
        ),
        ("a.md", SENTINEL),
        ("b.gen.md", SENTINEL),
    ]);
    let mut s = Session::new(dir.path());
    let resp = s.call(1, "tools/call", json!({"name": "check", "arguments": {}}));
    assert_eq!(resp["result"]["isError"], false, "{resp}");
    let report: Value = serde_json::from_str(&tool_text(&resp)).expect("report json");
    // a.md plus the config file itself; b.gen.md was ignored.
    assert_eq!(report["files_checked"], 2, "{report}");
    assert_eq!(report["findings"].as_array().expect("findings").len(), 0);

    // A broken config is a single-line tool error; the server keeps serving.
    std::fs::write(dir.path().join(".pjh-style.toml"), "version = 2\n").expect("write config");
    let resp = s.call(2, "tools/call", json!({"name": "check", "arguments": {}}));
    assert_eq!(resp["result"]["isError"], true, "{resp}");
    let text = tool_text(&resp);
    assert!(text.starts_with("error: "), "{text}");
    assert_eq!(text.lines().count(), 1, "{text}");
}

#[test]
fn check_only_and_skip_filter_rules() {
    let dir = repo(&[("a.md", SENTINEL)]);
    let mut s = Session::new(dir.path());
    let count = |s: &mut Session, id: i64, arguments: Value| -> usize {
        let resp = s.call(
            id,
            "tools/call",
            json!({"name": "check", "arguments": arguments}),
        );
        assert_eq!(resp["result"]["isError"], false, "{resp}");
        let report: Value = serde_json::from_str(&tool_text(&resp)).expect("report json");
        report["findings"].as_array().expect("findings").len()
    };
    assert_eq!(count(&mut s, 1, json!({"only": ["__TOPIC__"]})), 1);
    assert_eq!(count(&mut s, 2, json!({"only": ["nomatch"]})), 0);
    assert_eq!(count(&mut s, 3, json!({"skip": ["__TOPIC__"]})), 0);
    assert_eq!(
        count(
            &mut s,
            4,
            json!({"only": ["__TOPIC__"], "skip": ["__TOPIC__"]})
        ),
        0
    );

    let resp = s.call(
        5,
        "tools/call",
        json!({"name": "check", "arguments": {"only": [""]}}),
    );
    assert_eq!(resp["result"]["isError"], true, "{resp}");
    let text = tool_text(&resp);
    assert!(text.starts_with("error: "), "{text}");
    assert_eq!(text.lines().count(), 1, "{text}");
}

#[test]
fn invalid_calls_use_the_tool_error_channel() {
    let dir = repo(&[("a.md", SENTINEL)]);
    let mut s = Session::new(dir.path());
    let missing = dir.path().join("nope.md");
    let cases = [
        json!({"name": "check", "arguments": {"path": "a.md", "text": "x"}}),
        json!({"name": "check", "arguments": {"name": "doc.md"}}),
        json!({"name": "check", "arguments": {"path": missing}}),
        json!({"name": "check", "arguments": {"format": "yaml"}}),
        json!({"name": "check", "arguments": {"bogus": true}}),
        json!({"name": "nope", "arguments": {}}),
        json!({"name": "rules", "arguments": {"bogus": true}}),
        json!({"arguments": {}}),
    ];
    for (index, params) in cases.into_iter().enumerate() {
        let resp = s.call(index as i64 + 1, "tools/call", params);
        assert_eq!(resp["result"]["isError"], true, "{resp}");
        let text = tool_text(&resp);
        assert!(text.starts_with("error: "), "{text}");
        assert_eq!(text.lines().count(), 1, "{text}");
    }
    // The server keeps serving after tool errors.
    let resp = s.call(99, "ping", json!({}));
    assert_eq!(resp["result"], json!({}));
}

#[test]
fn check_rule_panic_stays_a_tool_error_and_server_survives() {
    let dir = TempDir::new().expect("temp dir");
    let mut s = Session::new(dir.path());
    let resp = s.call(
        1,
        "tools/call",
        json!({"name": "check", "arguments": {"text": "__TOPIC__.example.panic\n"}}),
    );
    assert_eq!(resp["result"]["isError"], true, "{resp}");
    let text = tool_text(&resp);
    assert!(text.contains("panicked"), "{text}");
    // The server keeps serving after a contained rule panic.
    let resp = s.call(2, "ping", json!({}));
    assert_eq!(resp["result"], json!({}));
}

#[test]
fn check_formats_match_cli_output() {
    let dir = repo(&[("a.md", SENTINEL)]);
    let mut s = Session::new(dir.path());
    for (index, format) in ["human", "json", "github"].into_iter().enumerate() {
        let resp = s.call(
            index as i64 + 1,
            "tools/call",
            json!({"name": "check", "arguments": {"path": "a.md", "format": format}}),
        );
        assert_eq!(resp["result"]["isError"], false, "{resp}");
        assert_eq!(
            tool_text(&resp),
            cli_output(dir.path(), &["check", "--format", format, "a.md"]),
            "format {format}"
        );
    }
    let human = s.call(
        9,
        "tools/call",
        json!({"name": "check", "arguments": {"path": "a.md", "format": "human"}}),
    );
    let text = tool_text(&human);
    assert!(
        text.contains("  fix: remove the __TOPIC__.example.violation marker"),
        "{text}"
    );
    let github = s.call(
        10,
        "tools/call",
        json!({"name": "check", "arguments": {"path": "a.md", "format": "github"}}),
    );
    assert_eq!(
        tool_text(&github),
        "::warning file=a.md,line=2::example rule sentinel found [__TOPIC__.example.rule]"
    );
}

#[test]
fn check_github_clean_input_is_empty_text() {
    let dir = repo(&[("clean.md", "clean\n")]);
    let mut s = Session::new(dir.path());
    let resp = s.call(
        1,
        "tools/call",
        json!({"name": "check", "arguments": {"format": "github"}}),
    );
    assert_eq!(resp["result"]["isError"], false, "{resp}");
    assert_eq!(tool_text(&resp), "");
}

#[test]
fn rules_tool_returns_metadata_json() {
    let dir = TempDir::new().expect("temp dir");
    let mut s = Session::new(dir.path());
    let resp = s.call(1, "tools/call", json!({"name": "rules"}));
    assert_eq!(resp["result"]["isError"], false, "{resp}");
    let metas: Value = serde_json::from_str(&tool_text(&resp)).expect("rules json");
    let metas = metas.as_array().expect("rules array");
    assert!(
        metas
            .iter()
            .any(|meta| meta["code"] == "__TOPIC__.example.rule"),
        "{metas:?}"
    );
    assert_eq!(metas[0]["title"], "Example rule placeholder");
    assert_eq!(metas[0]["severity"], "warning");
    assert_eq!(
        tool_text(&resp),
        cli_output(dir.path(), &["rules", "--json"])
    );
}

#[test]
fn protocol_errors_and_blank_lines() {
    let dir = TempDir::new().expect("temp dir");
    let mut s = Session::new(dir.path());
    s.send_line("{oops");
    let resp = s.read();
    assert_eq!(resp["id"], Value::Null);
    assert_eq!(resp["error"]["code"], -32700);

    s.send_line("");
    let resp = s.call(3, "nope", json!({}));
    assert_eq!(resp["error"]["code"], -32601);
    let resp = s.call(4, "ping", json!({}));
    assert_eq!(resp["result"], json!({}));
}

#[test]
fn bad_utf8_lines_answer_parse_errors_and_the_server_survives() {
    let dir = TempDir::new().expect("temp dir");
    let mut s = Session::new(dir.path());
    s.send_bytes(b"\xff\xfe not json at all\n");
    let resp = s.read();
    assert_eq!(resp["id"], Value::Null);
    assert_eq!(resp["error"]["code"], -32700);

    // A lossily decoded line whose JSON structure survives is answered
    // normally, and following requests keep working.
    s.send_bytes(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"pi\xffng\"}\n");
    let resp = s.read();
    assert_eq!(resp["id"], 1);
    assert_eq!(resp["error"]["code"], -32601);

    let resp = s.call(2, "ping", json!({}));
    assert_eq!(resp["result"], json!({}));
}

#[test]
fn non_object_messages_answer_invalid_request() {
    let dir = TempDir::new().expect("temp dir");
    let mut s = Session::new(dir.path());
    for line in ["5", "\"hello\"", "null", "[1]"] {
        s.send_line(line);
        let resp = s.read();
        assert_eq!(resp["id"], Value::Null, "line {line}: {resp}");
        assert_eq!(resp["error"]["code"], -32600, "line {line}: {resp}");
    }
    // Non-object batch items answer too, next to the real request.
    s.send(json!([1, {"jsonrpc": "2.0", "id": 2, "method": "ping"}]));
    let first = s.read();
    assert_eq!(first["id"], Value::Null);
    assert_eq!(first["error"]["code"], -32600);
    let second = s.read();
    assert_eq!(second["id"], 2);
    assert_eq!(second["result"], json!({}));
}

#[test]
fn closed_stdout_pipe_shuts_the_server_down_cleanly() {
    let dir = TempDir::new().expect("temp dir");
    let mut child = Command::new(assert_cmd::cargo::cargo_bin("__CLI_BIN__"))
        .arg("mcp")
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn mcp server");
    // Drop the reader before the first response: the write hits a closed
    // pipe, which must end the session with exit 0, not an error.
    drop(child.stdout.take());
    let mut stdin = child.stdin.take().expect("stdin");
    writeln!(stdin, r#"{{"jsonrpc":"2.0","id":1,"method":"ping"}}"#).expect("write ping");
    stdin.flush().expect("flush ping");
    drop(stdin);
    let status = child.wait().expect("wait for server");
    assert!(status.success(), "server exit: {status}");
}

#[test]
fn eof_shuts_the_server_down_cleanly() {
    let dir = TempDir::new().expect("temp dir");
    let s = Session::new(dir.path());
    s.finish();
}
