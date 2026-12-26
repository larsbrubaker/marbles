//! `marbles-mcp [port]`: Marbles served to an AI client over MCP on 127.0.0.1 (47810 unless
//! told otherwise). It is the real game, the widget tree a window would hold, painted on an
//! offscreen GPU frame; only the clock is the client's: nothing moves until `play` says how many
//! ticks. `game` holds the game and runs the tools (`tools` describes them); this file carries
//! each call to the one thread the game lives on.

mod game;
mod tools;

use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

use gfg_mcp::{
    HttpConfig, HttpListener, McpServer, ServerInfo, ToolDescriptor, ToolDispatcher, ToolResult,
};
use serde_json::Value;

const PORT: u16 = 47810;

struct Call {
    name: String,
    arguments: Value,
    answer: Sender<ToolResult>,
}

/// Hands calls to the game's thread and waits for what it says.
struct Desk(Mutex<Sender<Call>>);

impl ToolDispatcher for Desk {
    fn tools(&self) -> Vec<ToolDescriptor> {
        tools::all()
    }

    fn call(&self, name: &str, arguments: Value) -> ToolResult {
        let (answer, heard) = channel();
        let call = Call {
            name: name.to_string(),
            arguments,
            answer,
        };
        let sent = self.0.lock().is_ok_and(|desk| desk.send(call).is_ok());
        if !sent {
            return ToolResult::error("the game has stopped");
        }
        heard
            .recv()
            .unwrap_or_else(|_| ToolResult::error("the game stopped while answering"))
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port = std::env::args().nth(1).map_or(Ok(PORT), |p| p.parse())?;
    let (desk, calls) = channel::<Call>();
    let info = ServerInfo {
        name: "marbles".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        instructions: tools::HOW.into(),
    };
    let server = Arc::new(McpServer::new(info, Arc::new(Desk(Mutex::new(desk)))));
    let listener = HttpListener::start(server, HttpConfig { port, token: None })?;
    println!("{}", listener.url());
    let mut game = game::Game::new();
    for call in calls {
        let said = game.call(&call.name, &call.arguments);
        // A client that hung up is not the game's trouble.
        let _ = call.answer.send(said.unwrap_or_else(ToolResult::error));
    }
    Ok(())
}
