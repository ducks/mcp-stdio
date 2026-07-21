# mcp-stdio

A tiny, synchronous, tokio-free [Model Context Protocol](https://modelcontextprotocol.io/)
server over stdio.

The official Rust SDK is async, tokio-based, and implements the full
protocol. That's the right choice for a big stateful server. It's overkill
for the common case: a handful of read-only tools exposed to an agent over
stdin/stdout. `mcp-stdio` is for that case - it's ~150 lines, its only
dependency is `serde_json`, and you understand all of it.

## Use

Implement one trait describing your tools. The crate owns the handshake, the
dispatch loop, and the response/error wrapping.

```rust
use mcp_stdio::{serve, Server, Tool};
use serde_json::{json, Value};

struct Echo;

impl Server for Echo {
    fn name(&self) -> &str { "echo" }
    fn version(&self) -> &str { "0.1.0" }

    fn tools(&self) -> Vec<Tool> {
        vec![Tool {
            name: "echo".into(),
            description: "Echo the input text back.".into(),
            input_schema: json!({
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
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

fn main() {
    serve(&Echo);
}
```

Register it with an MCP client (e.g. Claude Code):

```sh
claude mcp add echo -- /path/to/your-binary serve
```

## What it does and doesn't

Handles `initialize`, `ping`, `tools/list`, and `tools/call` - the minimum
for a working tool server. A tool that returns `Err` becomes an `isError`
tool result (the agent sees the message), not a protocol error.

It does **not** implement resources, prompts, sampling, notifications, or
non-stdio transports. If you need those, use the
[official SDK](https://github.com/modelcontextprotocol/rust-sdk). If you
just want three read-only tools over a CLI, this is smaller and calmer.

## License

MIT
