//! Gives the build a number made from the game's own source, `MARBLES_BUILD`: friends online must
//! run the very same game (`net`), or their marbles drift apart.

fn main() {
    // The marbles roll by the physics library's sums as much as by this crate's.
    gfg_stamp::give("MARBLES_BUILD", &["src", "../../box3d-rust/src"]);
}
