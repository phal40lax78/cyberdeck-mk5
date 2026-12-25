//! The MCP server's side of JSON-RPC 2.0 on stdio: one
//! message a line, one answer a line, UTF-8 with no byte-order mark, flushed
//! after each. The method set and the protocol versions are the permit
//! bridge's ([Invoke-ChatqMcpRequest](src/permit.ps1),
//! `$script:ChatqPermitProtocols`).

use crate::VERSION;
use crate::tools::{self, Ctx};
use chatq_core::time::Instant;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

/// The versions of the protocol answered as asked.
pub const PROTOCOLS: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];
/// The version answered to a client asking for another.
const FALLBACK: &str = "2025-06-18";

const INSTRUCTIONS: &str = "These tools read chatq's local state (its board, usage, chat index, queue and run logs) and change nothing.";

fn result(id: &Value, r: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "result": r }).to_string()
}

fn error(id: &Value, code: i32, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}

/// One line from the client, answered: the reply's text, or None for a
/// notification, a blank line, and anything with no id to answer.
pub fn handle_line(ctx: &Ctx, line: &str, now: Instant) -> Option<String> {
    // a byte-order mark is stepped over, as the permit bridge does
    let line = line.trim_start_matches('\u{feff}').trim();
    if line.is_empty() {
        return None;
    }
    let Ok(msg) = serde_json::from_str::<Value>(line) else {
        return Some(error(&Value::Null, -32700, "Parse error"));
    };
    let Some(obj) = msg.as_object() else {
        return Some(error(&Value::Null, -32600, "Invalid Request"));
    };
    let method = obj.get("method").and_then(Value::as_str);
    if method.is_some_and(|m| m.starts_with("notifications/")) {
        return None;
    }
    let id = match obj.get("id") {
        None | Some(Value::Null) => return None,
        Some(id) if id.is_number() || id.is_string() => id,
        Some(_) => return Some(error(&Value::Null, -32600, "Invalid Request")),
    };
    let params = obj.get("params");
    Some(match method {
        Some("initialize") => {
            let asked = params
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let version = PROTOCOLS.iter().find(|v| **v == asked).unwrap_or(&FALLBACK);
            result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "chatq", "version": VERSION },
                    "instructions": INSTRUCTIONS,
                }),
            )
        }
        Some("ping") => result(id, json!({})),
        Some("tools/list") => result(id, json!({ "tools": tools::list() })),
        Some("tools/call") => {
            let Some(name) = params.and_then(|p| p.get("name")).and_then(Value::as_str) else {
                return Some(error(id, -32602, "tools/call needs a tool name"));
            };
            match tools::call(ctx, name, params.and_then(|p| p.get("arguments")), now) {
                None => error(id, -32602, &format!("no tool {name}")),
                Some(o) => result(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": o.text }],
                        "isError": o.is_error,
                    }),
                ),
            }
        }
        Some(_) => error(id, -32601, "Method not found"),
        None => error(id, -32600, "Invalid Request"),
    })
}

/// Answers `input` line by line until it ends, which is a clean stop. Bytes
/// that are not UTF-8 are read as the replacement character, so a bad line is
/// a line that is not JSON, not the end of the server.
pub fn serve(ctx: &Ctx, mut input: impl BufRead, mut out: impl Write) -> io::Result<()> {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if input.read_until(b'\n', &mut buf)? == 0 {
            return Ok(());
        }
        let line = String::from_utf8_lossy(&buf);
        if let Some(reply) = handle_line(ctx, &line, chrono::Utc::now()) {
            out.write_all(reply.as_bytes())?;
            out.write_all(b"\n")?;
            out.flush()?;
        }
    }
}
