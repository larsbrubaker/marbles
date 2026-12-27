//! Prints this machine's fingerprint of every game (`play`), for `scripts/same.mjs` to compare
//! with the browser's.

mod play;

fn main() {
    print!("{}", play::all());
}
