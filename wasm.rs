//! Synchronous single-thread Wasm ABI. Copy output before the next call.
mod machine;
mod minilang;
mod trace;
mod vault;
use std::cell::RefCell;
use trace::*;
thread_local! {
    static INPUT:RefCell<[u8;MAX_BYTES]>=const{RefCell::new([0;MAX_BYTES])};
    static OUTPUT:RefCell<Vec<u8>>=const{RefCell::new(Vec::new())};
}
#[no_mangle]
pub extern "C" fn input() -> *mut u8 {
    INPUT.with(|i| i.borrow_mut().as_mut_ptr())
}
#[no_mangle]
pub extern "C" fn output() -> *const u8 {
    OUTPUT.with(|o| o.borrow().as_ptr())
}
fn process(mode: u32, data: &[u8]) -> Result<Vec<u8>, String> {
    if mode == 0 {
        let script = minilang::compile(std::str::from_utf8(data).map_err(|_| "Expected UTF-8")?)?;
        let mut t = Trace::default();
        for e in minilang::simulate(&script.bytes) {
            t.append(e)?
        }
        Ok(t.json(&script.names).into_bytes())
    } else {
        let t = vault::decode(data)?;
        if mode == 2 {
            let mut raw = vault::MAGIC.to_vec();
            for e in t.events {
                raw.extend(vault::encode(e))
            }
            Ok(raw)
        } else {
            Ok(t.json(&[]).into_bytes())
        }
    }
}
#[no_mangle]
pub extern "C" fn execute(mode: u32, len: usize) -> i32 {
    let result = INPUT.with(|i| process(mode, &i.borrow()[..len.min(MAX_BYTES)]));
    let (raw, sign) = match result {
        Ok(v) => (v, 1),
        Err(e) => (e.into_bytes(), -1),
    };
    let size = raw.len() as i32;
    OUTPUT.with(|o| *o.borrow_mut() = raw);
    sign * size
}
