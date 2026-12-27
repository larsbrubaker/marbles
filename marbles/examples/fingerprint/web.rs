//! The same fingerprint (`play`) from wasm, as bytes for `scripts/same.mjs` to read out of memory.

mod play;

/// Where the text is: how long it is in the high half, where it begins in the low.
#[no_mangle]
pub extern "C" fn fingerprint() -> u64 {
    let text = play::all().into_bytes().leak();
    ((text.len() as u64) << 32) | text.as_ptr() as u64
}
