//! The tools as a client reads them: names, what each is for, and its arguments.

use gfg_mcp::ToolDescriptor;
use marbles::mode::Mode;
use serde_json::{json, Value};

pub const HOW: &str = "Plays Marbles. Time stands still between calls: `new_game` with \
some players, then `play` ticks (60 a second) with each player's hands, asking for pictures as you \
go. Directions are the screen's (x right, y up); positions are the course's, metres, z up. `eye` \
moves the camera to look at the art. `keep` and `back` wind the game back exactly.";

pub fn all() -> Vec<ToolDescriptor> {
    let screens = json!({
        "type": "array",
        "description": "Which screens to picture: a player's number from 0 (that phone's own view), \"pad0\" (that player's phone as the controller), or \"tv\" (the big screen: everyone, split), or in a party \"phone0\" (what that phone itself shows). Default [\"tv\"].",
        "items": {}
    });
    let size = json!({
        "type": "array", "items": {"type": "integer"}, "minItems": 2, "maxItems": 2,
        "description": "Pixels wide and high. Default [1280, 720]."
    });
    let hands = json!({
        "type": "array",
        "description": "What players' hands do from now until told otherwise.",
        "items": {
            "type": "object",
            "properties": {
                "player": {"type": "integer"},
                "push": {"type": "array", "items": {"type": "number"}, "description": "On the screen: x right, y up, no longer than 1."},
                "to": {"type": "array", "items": {"type": "number"}, "description": "Instead of push: steer for this x, y on the course, every tick."},
                "speed": {"type": "number", "description": "With `to`: metres a second to arrive at. Default 3."},
                "button": {"type": "boolean", "description": "Held: brakes and winds up. Let go: bursts."}
            },
            "required": ["player"]
        }
    });
    let games: Vec<String> = (0..)
        .map_while(Mode::of)
        .map(|m| m.name().to_lowercase())
        .collect();
    let tool = |name: &str, about: &str, properties: Value| {
        ToolDescriptor::new(
            name,
            about,
            json!({"type": "object", "properties": properties}),
        )
    };
    vec![
        tool("new_game", "Starts a game over, with this many marbles at the start line.", json!({
            "players": {"type": "integer", "minimum": 1, "maximum": 8},
            "mode": {"type": "string", "enum": games, "description": "Which game, course or long level. Default the first. Knockout with one player adds three bots; everyone shares one picture."},
            "menu": {"type": "boolean", "description": "Stay on the opening screen instead of starting."}
        })),
        tool("party", "Opens a room on a site with the relay and brings phones into it: each is a real controller, joined over the network, so ticks then take their real time. The big screen is in the lobby; press Enter to start the race. `hands` then move the phones. Friends come after the phones, each with the game on a screen of their own.", json!({
            "site": {"type": "string", "description": "Like http://localhost:8787 (a local wrangler dev)."},
            "phones": {"type": "integer", "minimum": 0, "maximum": 8, "description": "With none there is no big screen: this one is player 0, and plays with friends."},
            "friends": {"type": "integer", "minimum": 0, "maximum": 7, "description": "Their screens are \"phone\" and a number too, after the phones."},
            "pick": {"type": "boolean", "description": "False leaves every phone asking how to steer."}
        })),
        tool("friend", "One more friend opens the link of the room now open, however far its game has got. They get the next `phone` number.", json!({})),
        tool("play", "Runs the game this many ticks and says where everyone is. With `every`, pictures the screens each time that many ticks pass (1 for frame by frame), and always at the end if `screens` is given.", json!({
            "ticks": {"type": "integer", "minimum": 1, "maximum": 7200},
            "hands": hands,
            "every": {"type": "integer", "minimum": 1},
            "screens": screens, "size": size,
            "sheet": {"type": "integer", "description": "Lay the pictures out on one sheet, this many across."},
            "until_finish": {"type": "boolean", "description": "Stop once every marble has finished, or the match is won."}
        })),
        tool("screens", "Pictures the screens as they are now.", json!({
            "screens": screens, "size": size, "sheet": {"type": "integer"}
        })),
        tool("state", "Where every marble is, how fast, its checkpoint, falls and clock.", json!({})),
        tool("place", "Puts a marble somewhere, rolling at a velocity; `power` makes it something other than glass for a while.", json!({
            "player": {"type": "integer"},
            "big": {"type": "boolean", "description": "The Big One's ball instead of a player's marble."},
            "at": {"type": "array", "items": {"type": "number"}},
            "velocity": {"type": "array", "items": {"type": "number"}},
            "power": {"type": "string", "enum": ["steel", "rubber", "ghost", "magnet"]}
        })),
        tool("eye", "Looks from anywhere, for every screen, until called with nothing.", json!({
            "from": {"type": "array", "items": {"type": "number"}},
            "to": {"type": "array", "items": {"type": "number"}},
            "fov": {"type": "number", "description": "Degrees, vertical. Default 32."}
        })),
        tool("keep", "Remembers this tick under a name.", json!({"name": {"type": "string"}})),
        tool("back", "Goes back to a remembered tick, exactly.", json!({"name": {"type": "string"}})),
        tool("press", "Clicks a point on the game's screen (pixels from the top left of `size`), or presses a key.", json!({
            "at": {"type": "array", "items": {"type": "number"}}, "size": size,
            "phone": {"type": "integer", "description": "Press this phone of a party instead of the big screen."},
            "key": {"type": "string", "description": "One character, or Enter or Escape."}
        })),
    ]
}
