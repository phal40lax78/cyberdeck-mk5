//! `chatq-mcp [--root <dir>]`: chatq's tools for Claude Desktop, an MCP server
//! on stdin and stdout. `--version` says its version and
//! stops. Its stderr is kept by the client in its own MCP log.

#![deny(unsafe_code)]

use chatq_mcp::root::{parse_cli, resolve};
use chatq_mcp::tools::Ctx;
use chatq_mcp::{VERSION, protocol};
use std::io::{BufReader, stdin, stdout};
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = parse_cli(std::env::args().skip(1));
    if cli.version {
        println!("chatq-mcp {VERSION}");
        return ExitCode::SUCCESS;
    }
    let root = resolve(cli.root.as_deref(), &|k| std::env::var(k).ok());
    eprintln!("chatq-mcp {VERSION}: serving {root}");
    let ctx = Ctx::new(&root);
    // a client that went away (a closed pipe) is the end, as stdin closing is
    let _ = protocol::serve(&ctx, BufReader::new(stdin().lock()), stdout().lock());
    ExitCode::SUCCESS
}
