#![cfg_attr(feature = "lint_forbid", forbid(unsafe_code))]
#![cfg_attr(feature = "lint_deny", deny(unsafe_code))]

pub fn safe_add(a: i32, b: i32) -> i32 {
    a + b
}

#[cfg(feature = "case_bare_unsafe")]
pub fn bare_unsafe() -> i32 {
    unsafe { 1 }
}

#[cfg(feature = "case_allowed_unsafe")]
#[allow(unsafe_code)]
pub fn allowed_unsafe() -> i32 {
    unsafe { 1 }
}
