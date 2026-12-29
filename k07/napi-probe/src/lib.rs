#![cfg_attr(feature = "lint_forbid", forbid(unsafe_code))]
#![cfg_attr(feature = "lint_deny", deny(unsafe_code))]

use napi_derive::napi;

#[napi]
pub fn add(a: i32, b: i32) -> i32 {
    a + b
}
