//! Volumen del sistema por CoreAudio.

use benteveo_core::types::VolumeCmd;
use std::ffi::c_void;

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyData(id: u32, a: *const Address, qs: u32, q: *const c_void, size: *mut u32, out: *mut c_void) -> i32;
    fn AudioObjectSetPropertyData(id: u32, a: *const Address, qs: u32, q: *const c_void, size: u32, data: *const c_void) -> i32;
}

const fn code(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}
const SYSTEM: u32 = 1;

fn read<T: Default>(id: u32, selector: &[u8; 4], scope: &[u8; 4]) -> Option<T> {
    let a = Address { selector: code(selector), scope: code(scope), element: 0 };
    let (mut v, mut size) = (T::default(), size_of::<T>() as u32);
    // SAFETY: `v` tiene el tamaño que se declara en `size`.
    (unsafe { AudioObjectGetPropertyData(id, &a, 0, std::ptr::null(), &mut size, (&raw mut v).cast()) } == 0).then_some(v)
}

fn write<T>(id: u32, selector: &[u8; 4], v: T) -> bool {
    let a = Address { selector: code(selector), scope: code(b"outp"), element: 0 };
    unsafe { AudioObjectSetPropertyData(id, &a, 0, std::ptr::null(), size_of::<T>() as u32, (&raw const v).cast()) == 0 }
}

fn device() -> Option<u32> {
    read::<u32>(SYSTEM, b"dOut", b"glob").filter(|d| *d != 0)
}

pub fn volume() -> Option<f32> {
    read::<f32>(device()?, b"vmvc", b"outp")
}

pub fn muted() -> Option<bool> {
    read::<u32>(device()?, b"mute", b"outp").map(|m| m != 0)
}

pub fn set(cmd: VolumeCmd) -> bool {
    let Some(d) = device() else { return false };
    let now = volume().unwrap_or(0.5);
    let to = |v: f32| write(d, b"mute", 0u32) | write(d, b"vmvc", v.clamp(0.0, 1.0));
    match cmd {
        VolumeCmd::Up => to(now + 0.125),
        VolumeCmd::Down => to(now - 0.125),
        VolumeCmd::Set(n) => to(n as f32 / 100.0),
        VolumeCmd::Mute => write(d, b"mute", 1u32),
        VolumeCmd::Unmute => write(d, b"mute", 0u32),
    }
}
