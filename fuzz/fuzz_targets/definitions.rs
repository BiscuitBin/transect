//! The text of a table's definition that a run in another process declares.
#![no_main]
#![forbid(unsafe_code)]
#![expect(
    clippy::disallowed_macros,
    reason = "a fuzz target reports a failure by panicking"
)]

use libfuzzer_sys::fuzz_target;
use libtransect::fuzzing::definition_text;

/// A text that is taken. Chance alone would never find one.
const TEXT: &str = concat!(
    r#"{"columns":[{"name":"at","required":false,"type":"timestamp"},"#,
    r#"{"name":"name","required":true,"type":"text"}],"#,
    r#""component":{"name":"tests","version":"1"},"key":["name"],"#,
    r#""kind":"keyed_state","tenant_levels":["org"],"tenant_scope":"tenant_scoped"}"#
);

/// Puts a text in the place of a part of `TEXT`.
fn changed(from: u8, length: u8, text: &str) -> String {
    let from = usize::from(from);
    let end = from.saturating_add(length.into());
    let before = TEXT.get(..from).unwrap_or(TEXT);
    let after = TEXT.get(end..).unwrap_or_default();
    [before, text, after].concat()
}

// A text that is taken is the one way to write its definition: files and other processes
// compare these texts.
fuzz_target!(|input: (u8, u8, &str)| {
    let (from, length, text) = input;
    let text = changed(from, length, text);
    let again = definition_text(&text);
    assert!(again.is_none_or(|again| again == text));
    assert!(definition_text(TEXT).is_some());
});
