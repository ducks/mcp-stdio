//! A tiny, synchronous, tokio-free MCP server over stdio.
//!
//! For the common case that the official async SDK is overkill for: a
//! handful of read-only tools exposed to an LLM agent over stdin/stdout,
//! newline-delimited JSON-RPC 2.0. You implement one trait describing your
//! tools; this crate owns the handshake, the dispatch loop, and the
//! response/error wrapping.
//!
//! ```no_run
//! use mcp_stdio::{serve, Server, Tool};
//! use serde_json::{json, Value};
//!
//! struct Echo;
//! impl Server for Echo {
//!     fn name(&self) -> &str { "echo" }
//!     fn version(&self) -> &str { "0.1.0" }
//!     fn tools(&self) -> Vec<Tool> {
//!         vec![Tool {
//!             name: "echo".into(),
//!             description: "Echo the input text back.".into(),
//!             input_schema: json!({
//!                 "type": "object",
//!                 "properties": { "text": { "type": "string" } },
//!                 "required": ["text"]
//!             }),
//!         }]
//!     }
//!     fn call(&self, name: &str, args: &Value) -> Result<String, String> {
//!         match name {
//!             "echo" => Ok(args["text"].as_str().unwrap_or("").to_string()),
//!             other => Err(format!("unknown tool: {other}")),
//!         }
//!     }
//! }
//!
//! serve(&Echo);
//! ```

use std::io::{self, BufRead, Write};

use serde_json::{json, Value};

/// A tool the server exposes. `description` is prompt text the agent reads
/// to decide when and how to call the tool - write it for that reader.
/// `input_schema` is a JSON Schema object for the tool's arguments.
pub struct Tool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// Implement this to expose your tools. The crate handles everything else.
pub trait Server {
    /// Server name reported in the `initialize` handshake.
    fn name(&self) -> &str;
    /// Server version reported in the handshake.
    fn version(&self) -> &str;
    /// The tools this server offers.
    fn tools(&self) -> Vec<Tool>;
    /// Run a tool. Return the text result, or an error message (surfaced to
    /// the agent as an `isError` tool result, not a protocol error).
    fn call(&self, name: &str, args: &Value) -> Result<String, String>;
}

/// Run the server: read newline-delimited JSON-RPC from stdin, dispatch,
/// write responses to stdout. Blocks until stdin closes.
pub fn serve<S: Server>(server: &S) {
    let stdin = io::stdin();
    let stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };

        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");

        let result = match method {
            "initialize" => Some(initialize(server, &msg)),
            "ping" => Some(json!({})),
            "tools/list" => Some(list_tools(server)),
            "tools/call" => Some(call_tool(server, &msg["params"])),
            _ => None,
        };

        // Notifications (no id) never get a response.
        let id = match id {
            Some(id) => id,
            None => continue,
        };
        let out = match result {
            Some(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            None => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("method not found: {method}") }
            }),
        };

        let mut lock = stdout.lock();
        let _ = writeln!(lock, "{out}");
        let _ = lock.flush();
    }
}

fn initialize<S: Server>(server: &S, msg: &Value) -> Value {
    // Echo the client's protocol version (default to a known-good one).
    let pv = msg["params"]["protocolVersion"]
        .as_str()
        .unwrap_or("2024-11-05")
        .to_string();
    json!({
        "protocolVersion": pv,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": server.name(), "version": server.version() }
    })
}

fn list_tools<S: Server>(server: &S) -> Value {
    let tools: Vec<Value> = server
        .tools()
        .into_iter()
        .map(|t| {
            json!({
                "name": t.name,
                "description": t.description,
                "inputSchema": t.input_schema,
            })
        })
        .collect();
    json!({ "tools": tools })
}

fn call_tool<S: Server>(server: &S, params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    match server.call(name, &args) {
        Ok(text) => json!({ "content": [{ "type": "text", "text": text }] }),
        Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;
    impl Server for Echo {
        fn name(&self) -> &str {
            "echo"
        }
        fn version(&self) -> &str {
            "0.1.0"
        }
        fn tools(&self) -> Vec<Tool> {
            vec![Tool {
                name: "echo".into(),
                description: "Echo text back.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": { "text": { "type": "string" } },
                    "required": ["text"],
                }),
            }]
        }
        fn call(&self, name: &str, args: &Value) -> Result<String, String> {
            match name {
                "echo" => Ok(args["text"].as_str().unwrap_or("").to_string()),
                other => Err(format!("unknown tool: {other}")),
            }
        }
    }

    #[test]
    fn initialize_reports_server_info() {
        let msg = json!({"params": {"protocolVersion": "2025-03-26"}});
        let r = initialize(&Echo, &msg);
        assert_eq!(r["serverInfo"]["name"], "echo");
        assert_eq!(r["serverInfo"]["version"], "0.1.0");
        assert_eq!(r["protocolVersion"], "2025-03-26");
        assert!(r["capabilities"]["tools"].is_object());
    }

    #[test]
    fn tools_list_shape() {
        let r = list_tools(&Echo);
        let tools = r["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], "echo");
        assert!(tools[0]["inputSchema"]["properties"]["text"].is_object());
    }

    #[test]
    fn call_ok_wraps_text_content() {
        let params = json!({"name": "echo", "arguments": {"text": "hi"}});
        let r = call_tool(&Echo, &params);
        assert_eq!(r["content"][0]["type"], "text");
        assert_eq!(r["content"][0]["text"], "hi");
        assert!(r.get("isError").is_none());
    }

    #[test]
    fn call_err_sets_is_error() {
        let params = json!({"name": "nope", "arguments": {}});
        let r = call_tool(&Echo, &params);
        assert_eq!(r["isError"], true);
        assert!(r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("unknown tool"));
    }

    #[test]
    fn call_missing_arguments_defaults_to_empty() {
        let params = json!({"name": "echo"}); // no arguments key
        let r = call_tool(&Echo, &params);
        assert_eq!(r["content"][0]["text"], "");
    }
}
