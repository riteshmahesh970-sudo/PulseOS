#![no_std]
#![no_main]
mod machine;
use core::{
    arch::asm,
    fmt::{self, Write},
    panic::PanicInfo,
};
use machine::*;

fn out(port: u16, byte: u8) {
    unsafe { asm!("out dx, al", in("dx")port,in("al")byte,options(nomem,nostack,preserves_flags)) }
}
fn input(port: u16) -> u8 {
    let byte: u8;
    unsafe { asm!("in al, dx",in("dx")port,out("al")byte,options(nomem,nostack,preserves_flags)) }
    byte
}
struct Serial;
impl fmt::Write for Serial {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for byte in s.bytes() {
            while input(0x3fd) & 32 == 0 {
                core::hint::spin_loop()
            }
            out(0x3f8, byte)
        }
        Ok(())
    }
}
struct Frames;
impl Memory for Frames {
    fn page(&mut self, index: usize, before: u8, after: u8) -> bool {
        // Reserved physical RAM 0x30000..0x40000 in the identity mapping.
        if index >= PAGES {
            return false;
        }
        let ptr = (0x30000 + index * 4096) as *mut u8;
        unsafe {
            if before != 0
                && (ptr.read_volatile() != before || ptr.add(4095).read_volatile() != before)
            {
                return false;
            }
            core::ptr::write_bytes(ptr, after, 4096);
            ptr.read_volatile() == after && ptr.add(4095).read_volatile() == after
        }
    }
}
fn finish(code: u32) -> ! {
    while input(0x3fd) & 64 == 0 {
        core::hint::spin_loop()
    }
    unsafe { asm!("out dx, eax",in("dx")0xf4u16,in("eax")code) }
    loop {
        unsafe { asm!("hlt") }
    }
}
#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    finish(0x12)
}
#[no_mangle]
#[link_section = ".text.entry"]
pub extern "C" fn kernel_main() -> ! {
    for (offset, value) in [(1, 0), (3, 128), (0, 1), (1, 0), (3, 3), (2, 199), (4, 11)] {
        out(0x3f8 + offset, value)
    }
    // BIOS loader reads sector 96 into the last 512 bytes of its transfer.
    let code = unsafe { &*(0x1be00 as *const Program) };
    let end = execute(code, Frames, |event| {
        let _ = writeln!(Serial, "{}", event);
    });
    if end == PANIC {
        panic!("requested by MiniLang")
    }
    finish(0x10)
}
