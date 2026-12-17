//! Single-threaded, import-free browser ABI. Each WebAssembly instance owns one Session.
use guidekit::runtime::Session;
use std::cell::RefCell;

const LIMIT: usize = 2 * 1024 * 1024;

#[derive(Default)]
struct Bridge {
    session: Session,
    input: Vec<u8>,
    output: String,
}

thread_local! {
    static BRIDGE: RefCell<Bridge> = RefCell::new(Bridge::default());
}

/// Reserve a request in module memory. The host writes exactly this many UTF-8 bytes.
#[no_mangle]
pub extern "C" fn guidekit_input(len: usize) -> *mut u8 {
    BRIDGE.with_borrow_mut(|bridge| {
        bridge.input.clear();
        if len > LIMIT {
            return std::ptr::null_mut();
        }
        bridge.input.resize(len, 0);
        bridge.input.as_mut_ptr()
    })
}

/// Consume the reserved request. Copy the response before the next command.
#[no_mangle]
pub extern "C" fn guidekit_handle() -> *const u8 {
    BRIDGE.with_borrow_mut(|bridge| {
        let line = std::str::from_utf8(&bridge.input).unwrap_or("");
        bridge.output = bridge
            .session
            .handle(line.trim_start_matches('\u{feff}'))
            .to_string();
        bridge.input.clear();
        bridge.output.as_ptr()
    })
}

#[no_mangle]
pub extern "C" fn guidekit_output_len() -> usize {
    BRIDGE.with_borrow(|bridge| bridge.output.len())
}
