//! Remembers a few numbers between runs, in the registry under HKEY_CURRENT_USER\Software\Top10.
use crate::{sampler::wide, win::*};
use std::ptr::null_mut;

const KEY: &str = "Software\\Top10";

/// A number from the registry of the current user.
pub fn read(key: &str, name: &str) -> Option<u32> {
    let (mut value, mut len) = (0u32, 4u32);
    let status = unsafe {
        RegGetValueW(CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), 0x10, null_mut(), (&raw mut value).cast(), &mut len)
    };
    (status == 0).then_some(value)
}

pub fn load(name: &str) -> Option<u32> { read(KEY, name) }

pub fn save(name: &str, value: u32) {
    unsafe { RegSetKeyValueW(CURRENT_USER, wide(KEY).as_ptr(), wide(name).as_ptr(), 4, (&raw const value).cast(), 4) };
}
