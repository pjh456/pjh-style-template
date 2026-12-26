//! `__CLI_BIN__ mcp`: a stdio JSON-RPC 2.0 MCP server over the library.
//!
//! Reads one JSON-RPC message per stdin line, writes one response line per
//! request, and stays silent for notifications. Tools call the library
//! directly; tool failures travel the `isError: true` channel, never as a
//! protocol error or a crash.

use std::io::{BufRead, Write};
use std::path::PathBuf;

use anyhow::{anyhow, bail, Context as _};
use serde_json::{json, Value};

use crate::format::{rules_json, ReportFormat};
use crate::{check_with_options, CheckOptions, Config, Context, LoadOptions};

/// MCP protocol version advertised in `initialize`.
const PROTOCOL_VERSION: &str = "2024-11-05";

/// Tool argument keys accepted by `check`; anything else is a tool error.
const CHECK_KEYS: [&str; 8] = [
    "path",
    "text",
    "name",
    "config",
    "only",
    "skip",
    "strict",
    "format",
];

/// Run the server: one message per stdin line, with batch messages
/// answering each contained request. Lines are decoded lossily; only a
/// structurally damaged result becomes a parse error, while invalid UTF-8
/// alone does not end the session. A closed stdout pipe (e.g. `| head`)
/// ends the session cleanly.
pub fn run() -> anyhow::Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    let mut input = stdin.lock();
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        if input.read_until(b'\n', &mut bytes)? == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&bytes);
        let line = line.trim_end_matches(['\n', '\r']);
        if line.trim().is_empty() {
            continue;
        }
        if let Some(text) = handle_line(line) {
            let written = writeln!(out, "{text}").and_then(|()| out.flush());
            match written {
                Ok(()) => {}
                // A closed stdout pipe (e.g. `| head`) ends the session.
                Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => return Ok(()),
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok(())
}

/// One stdin line in, one response line out, or `None` for notifications.
/// A JSON-RPC batch (array) is answered with one response line per
/// contained request, joined with newlines; a batch without requests, or
/// any other notification-only line, gets no response.
fn handle_line(line: &str) -> Option<String> {
    let msg: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(error) => {
            return Some(
                error_resp(Value::Null, -32700, &format!("parse error: {error}")).to_string(),
            )
        }
    };
    if let Value::Array(items) = msg {
        let mut responses = Vec::new();
        for item in items {
            if let Some(text) = handle_message(item) {
                responses.push(text);
            }
        }
        if responses.is_empty() {
            return None;
        }
        return Some(responses.join("\n"));
    }
    handle_message(msg)
}

/// One JSON-RPC message out, one response line, or `None` when the message
/// carries no `id` (a notification). A non-object message answers
/// `-32600 invalid request` with a null id.
fn handle_message(msg: Value) -> Option<String> {
    if !msg.is_object() {
        return Some(error_resp(Value::Null, -32600, "invalid request").to_string());
    }
    let id = msg.get("id")?.clone();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let result = match method {
        "initialize" => json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "__CLI_BIN__", "version": env!("CARGO_PKG_VERSION")},
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => call_tool(&params),
        other => {
            return Some(error_resp(id, -32601, &format!("method not found: {other}")).to_string())
        }
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string())
}

fn error_resp(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn tools() -> Value {
    json!([
        {
            "name": "check",
            "description": "Run the style rules and return the report. Pass \
                            `path` (file or directory, relative to the server \
                            working directory) or in-memory `text`, never both; \
                            with neither, check '.'. `name` labels the text \
                            document (default '<stdin>'). `config` loads that \
                            config file instead of discovering \
                            .pjh-style.toml. `only` and `skip` \
                            filter rules by code prefix, `strict` fails on \
                            warnings, and `format` selects human, json, or \
                            github output (default json). `isError` is true \
                            when the check fails or on a tool error.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "File or directory to check; defaults to '.' when path and text are both absent."},
                    "text": {"type": "string", "description": "One in-memory document; conflicts with path."},
                    "name": {"type": "string", "description": "Logical path for the text document; default <stdin>; requires text."},
                    "config": {"type": "string", "description": "Config file to load instead of discovering .pjh-style.toml from the working directory."},
                    "only": {"type": "array", "items": {"type": "string"}, "description": "Run only rules whose code starts with every prefix."},
                    "skip": {"type": "array", "items": {"type": "string"}, "description": "Skip rules whose code starts with any prefix."},
                    "strict": {"type": "boolean", "description": "Treat warnings as errors; default false."},
                    "format": {"type": "string", "enum": ["human", "json", "github"], "description": "Report format; default json."},
                },
                "required": [],
                "additionalProperties": false,
            },
        },
        {
            "name": "rules",
            "description": "List the registered rules as a pretty JSON array of code, title, and severity. Takes no arguments.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "required": [],
                "additionalProperties": false,
            },
        },
    ])
}

/// One `tools/call` result; tool failures travel `isError: true`, so a bad
/// call never ends the server or becomes a protocol error.
fn call_tool(params: &Value) -> Value {
    let name = match params.get("name").and_then(Value::as_str) {
        Some(name) => name,
        None => return tool_error(&anyhow!("missing tool name in tools/call params")),
    };
    let args = match params.get("arguments") {
        None => json!({}),
        Some(value @ Value::Object(_)) => value.clone(),
        Some(value) => {
            return tool_error(&anyhow!(
                "tools/call arguments must be an object, got {value}"
            ))
        }
    };
    let result = match name {
        "rules" => rules_tool(&args).map(|text| (text, false)),
        "check" => check_tool(&args),
        other => Err(anyhow!("unknown tool {other:?}, expected check or rules")),
    };
    match result {
        Ok((text, is_error)) => json!({
            "content": [{"type": "text", "text": text}],
            "isError": is_error,
        }),
        Err(error) => tool_error(&error),
    }
}

/// One single-line tool error result.
fn tool_error(error: &anyhow::Error) -> Value {
    let text = format!("{error:#}").replace(['\r', '\n'], " ");
    json!({
        "content": [{"type": "text", "text": format!("error: {text}")}],
        "isError": true,
    })
}

/// Run the check tool and report `(rendered report, isError)`. `isError` is
/// true when the CLI check would exit 1: any error, or any finding under
/// `strict`.
fn check_tool(args: &Value) -> anyhow::Result<(String, bool)> {
    reject_unknown(args, &CHECK_KEYS, "check")?;
    let path = arg_str(args, "path")?;
    let text = arg_str(args, "text")?;
    let name = arg_str(args, "name")?;
    if path.is_some() && text.is_some() {
        bail!("arguments path and text are mutually exclusive");
    }
    if name.is_some() && text.is_none() {
        bail!("argument name is only valid with text");
    }
    let only = arg_prefixes(args, "only")?;
    let skip = arg_prefixes(args, "skip")?;
    let strict = arg_bool(args, "strict")?;
    let config = match arg_str(args, "config")? {
        Some(path) => Config::load(&path)?,
        None => {
            let cwd = std::env::current_dir().context("cannot resolve the working directory")?;
            Config::discover(&cwd)?.unwrap_or_default()
        }
    };
    let format = match arg_str(args, "format")?.as_deref() {
        None => ReportFormat::Json,
        Some("human") => ReportFormat::Human,
        Some("json") => ReportFormat::Json,
        Some("github") => ReportFormat::Github,
        Some(other) => bail!("unknown format {other:?}, expected human, json, or github"),
    };

    let mut options = CheckOptions { only, skip };
    options.skip.extend(config.disable);
    let ctx = match &text {
        Some(text) => Context::from_text(name.as_deref().unwrap_or("<stdin>"), text.as_str()),
        None => {
            let path = path.unwrap_or_else(|| ".".to_string());
            Context::from_paths(
                &[PathBuf::from(path)],
                &LoadOptions {
                    ignore: config.ignore,
                },
            )?
        }
    };
    let report = check_with_options(&ctx, &options)?;
    let text = format.render(&report)?;
    let is_error = report.has_errors() || (strict && report.has_findings());
    Ok((text, is_error))
}

/// Run the rules tool: the `rules --json` metadata array.
fn rules_tool(args: &Value) -> anyhow::Result<String> {
    reject_unknown(args, &[], "rules")?;
    rules_json()
}

fn reject_unknown(args: &Value, keys: &[&str], tool: &str) -> anyhow::Result<()> {
    for key in args
        .as_object()
        .into_iter()
        .flat_map(|object| object.keys())
    {
        if !keys.contains(&key.as_str()) {
            bail!("unknown argument {key:?} for tool {tool}");
        }
    }
    Ok(())
}

fn arg_str(args: &Value, key: &str) -> anyhow::Result<Option<String>> {
    match args.get(key) {
        None => Ok(None),
        Some(value) => value
            .as_str()
            .map(str::to_string)
            .map(Some)
            .ok_or_else(|| anyhow!("argument {key} must be a string")),
    }
}

fn arg_bool(args: &Value, key: &str) -> anyhow::Result<bool> {
    match args.get(key) {
        None => Ok(false),
        Some(value) => value
            .as_bool()
            .ok_or_else(|| anyhow!("argument {key} must be a boolean")),
    }
}

fn arg_prefixes(args: &Value, key: &str) -> anyhow::Result<Vec<String>> {
    let items = match args.get(key) {
        None => return Ok(Vec::new()),
        Some(Value::Array(items)) => items,
        Some(value) => bail!("argument {key} must be an array of strings, got {value}"),
    };
    let mut prefixes = Vec::new();
    for item in items {
        let prefix = item
            .as_str()
            .ok_or_else(|| anyhow!("argument {key} entries must be strings"))?;
        if prefix.is_empty() {
            bail!("argument {key} entries must not be empty");
        }
        prefixes.push(prefix.to_string());
    }
    Ok(prefixes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_line_answers_requests_and_skips_notifications() {
        let resp = handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#).expect("response");
        let value: Value = serde_json::from_str(&resp).expect("json");
        assert_eq!(value["id"], 1);
        assert_eq!(value["result"], json!({}));
        assert!(handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        let resp = handle_line("{oops").expect("parse error");
        let value: Value = serde_json::from_str(&resp).expect("json");
        assert_eq!(value["id"], Value::Null);
        assert_eq!(value["error"]["code"], -32700);
        let resp = handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"nope"}"#).expect("response");
        let value: Value = serde_json::from_str(&resp).expect("json");
        assert_eq!(value["error"]["code"], -32601);
    }

    #[test]
    fn tool_errors_stay_on_the_error_channel() {
        let resp = call_tool(&json!({"name": "nope", "arguments": {}}));
        assert_eq!(resp["isError"], true);
        let resp = call_tool(&json!({"name": "check", "arguments": {"path": "a", "text": "b"}}));
        assert_eq!(resp["isError"], true);
        assert!(resp["content"][0]["text"]
            .as_str()
            .expect("text")
            .starts_with("error: "));
        let resp = call_tool(&json!({"arguments": {}}));
        assert_eq!(resp["isError"], true);
    }

    #[test]
    fn tools_advertise_schemas() {
        let tools = tools();
        let tools = tools.as_array().expect("tools array");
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
    }
}
