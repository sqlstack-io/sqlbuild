//! sqb's selector parser for the UI: the caller writes UTF-8 text into memory from `alloc`, and each call returns JSON
//! as `pointer << 32 | length`, which the caller reads and gives back to `free`.

use sqlbuild_selector_syntax::selector::main::selection_json::selection_json;
use sqlbuild_selector_syntax::selector::main::selector_kinds_json::selector_kinds_json;

#[unsafe(no_mangle)]
pub extern "C" fn alloc(length: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; length].into_boxed_slice()).cast()
}

/// # Safety
/// `pointer` and `length` come from `alloc` or a returned JSON, once each.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn free(pointer: *mut u8, length: usize) {
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(pointer, length)) });
}

/// # Safety
/// `pointer` and `length` hold UTF-8 text written into memory from `alloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn selection(pointer: *const u8, length: usize) -> u64 {
    let bytes: &[u8] = unsafe { std::slice::from_raw_parts(pointer, length) };
    returned(selection_json(&String::from_utf8_lossy(bytes)))
}

#[unsafe(no_mangle)]
pub extern "C" fn kinds() -> u64 {
    returned(selector_kinds_json())
}

fn returned(json: String) -> u64 {
    let length: usize = json.len();
    let pointer: *mut u8 = Box::into_raw(json.into_bytes().into_boxed_slice()).cast();
    ((pointer as usize as u64) << 32) | length as u64
}
