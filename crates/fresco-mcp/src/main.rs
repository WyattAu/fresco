//! fresco-mcp: MCP over stdio - one request per stdin line, one
//! response per stdout line. Diagnostics go to stderr; stdout is the
//! protocol.

fn main() {
    use std::io::{BufRead, Write};
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(resp) = fresco_mcp::serve_line(&line)
            && (writeln!(stdout, "{resp}").is_err() || stdout.flush().is_err())
        {
            break;
        }
    }
}
