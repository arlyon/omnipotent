//! One standalone, single-threaded WASM instance per surface. No imports or
//! callbacks: the host can only access linear memory between synchronous calls.
use crate::{Activity, Display, Edition, Icon, Region, Screen};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}

static mut DISPLAY: Display = Display::new();
static mut TEXT: [[u8; 64]; 4] = [[0; 64]; 4];

#[unsafe(no_mangle)]
pub extern "C" fn text() -> *mut [[u8; 64]; 4] {
    &raw mut TEXT
}

#[unsafe(no_mangle)]
pub extern "C" fn pixels() -> *const u8 {
    // SAFETY: DISPLAY is private to this instance; see module contract.
    unsafe { (*(&raw const DISPLAY)).pixels().as_ptr() }
}

#[unsafe(no_mangle)]
pub extern "C" fn regions() -> *const Region {
    // SAFETY: the host reads this array only until the next render or commit.
    unsafe { (*(&raw const DISPLAY)).regions().as_ptr() }
}

#[unsafe(no_mangle)]
pub extern "C" fn render(icon: u32, red: bool, battery: u32, used: u32) -> usize {
    // SAFETY: no host execution while these borrows are live.
    let (text, display) = unsafe { (&*(&raw const TEXT), &mut *(&raw mut DISPLAY)) };
    let field = |i: usize| {
        let buf = &text[i];
        let n = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        core::str::from_utf8(&buf[..n]).unwrap_or("?")
    };
    let icons = [
        Icon::Moon,
        Icon::Radio,
        Icon::Books,
        Icon::Mail,
        Icon::Sun,
        Icon::Battery,
        Icon::Live(Activity::Starting),
        Icon::Live(Activity::Ready),
        Icon::Live(Activity::Transfer),
        Icon::Live(Activity::Installed),
        Icon::Live(Activity::Interrupted),
        Icon::Live(Activity::Search),
        Icon::Live(Activity::Reading),
        Icon::Live(Activity::Unavailable),
    ];
    let screen = Screen {
        header: field(0),
        title: field(1),
        detail: field(2),
        footer: field(3),
        icon: icons.get(icon as usize).copied(),
        battery: (battery <= 100).then_some(battery as u8),
        used: (used <= 100).then_some(used as u8),
    };
    display
        .render(
            &screen,
            if red {
                Edition::RedWhite
            } else {
                Edition::BlackYellow
            },
        )
        .len()
}

#[unsafe(no_mangle)]
pub extern "C" fn commit() {
    // SAFETY: no other call is active in this instance.
    unsafe { (*(&raw mut DISPLAY)).commit() }
}
