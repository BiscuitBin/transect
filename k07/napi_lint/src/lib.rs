#![cfg_attr(feature = "lint-forbid", forbid(unsafe_code))]
#![cfg_attr(feature = "lint-deny", deny(unsafe_code))]

use napi_derive::napi;

#[napi]
pub fn add_one(x: i32) -> i32 {
    x + 1
}

#[cfg(feature = "deliberate-unsafe")]
pub fn positive_control_unsafe() -> i32 {
    unsafe { 0 }
}
