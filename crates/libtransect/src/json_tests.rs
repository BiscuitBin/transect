use super::*;

fn text(value: &str) -> Json {
    Json::Text(value.to_owned())
}

fn object<const N: usize>(members: [(&str, Json); N]) -> Json {
    Json::Object(
        members
            .into_iter()
            .map(|(key, member)| (key.to_owned(), member))
            .collect(),
    )
}

fn written(value: &Json) -> String {
    JsonText::new(value).unwrap().as_str().to_owned()
}

#[test]
fn keys_are_sorted_at_every_depth_and_arrays_keep_their_order() {
    let inner = object([("z", Json::Integer(1)), ("é", Json::Null), ("B", text(""))]);
    let value = object([
        (
            "b",
            Json::Array(vec![Json::Boolean(true), inner, text("a")]),
        ),
        ("a", object([])),
        ("", Json::Array(vec![])),
    ]);
    assert_eq!(
        written(&value),
        r#"{"":[],"a":{},"b":[true,{"B":"","z":1,"é":null},"a"]}"#
    );
}

#[test]
fn a_string_escapes_only_what_json_requires() {
    assert_eq!(
        written(&text(
            "\0\u{1}\u{8}\t\n\u{b}\u{c}\r\u{1f} \"\\/\u{7f}é\u{2028}😀"
        )),
        "\"\\u0000\\u0001\\b\\t\\n\\u000b\\f\\r\\u001f \\\"\\\\/\u{7f}é\u{2028}😀\""
    );
    assert_eq!(written(&object([("\n", Json::Null)])), r#"{"\n":null}"#);
}

#[test]
fn every_character_is_escaped_the_same_wherever_it_stands_in_a_text() {
    // The writer takes a text in blocks, so a place in one must not matter.
    for (character, expected) in [
        ('"', "\\\""),
        ('\u{1f}', "\\u001f"),
        ('é', "é"),
        ('😀', "😀"),
    ] {
        for before in 0..70 {
            let around = "x".repeat(before);
            assert_eq!(
                written(&text(&format!("{around}{character}{around}"))),
                format!("\"{around}{expected}{around}\"")
            );
        }
    }
}

#[test]
fn integers_are_plain_decimals_to_the_ends_of_64_bits() {
    assert_eq!(written(&Json::Integer(0)), "0");
    assert_eq!(written(&Json::Integer(i64::MIN)), "-9223372036854775808");
    assert_eq!(written(&Json::Integer(i64::MAX)), "9223372036854775807");
}

/// The golden texts. Stored values hold them: a change here is a decision, not a repair.
#[test]
fn floats_have_one_shortest_form_that_stays_a_float() {
    for (value, expected) in [
        (0.0, "0.0"),
        (-0.0, "-0.0"),
        (1.0, "1.0"),
        (100.0, "100.0"),
        (0.1, "0.1"),
        (-2.5, "-2.5"),
        (0.1 + 0.2, "0.30000000000000004"),
        // No exponent from 1e-5 up to 1e16.
        (0.0001, "0.0001"),
        (0.000_012_5, "0.0000125"),
        (0.000_01, "0.00001"),
        (0.000_009_999_999_999_999_999, "9.999999999999999e-6"),
        (2.5e-7, "2.5e-7"),
        (1e-7, "1e-7"),
        (12_345_678.0, "12345678.0"),
        (9_007_199_254_740_992.0, "9007199254740992.0"),
        (9_999_999_999_999_998.0, "9999999999999998.0"),
        (1e16, "1e+16"),
        (-1.5e16, "-1.5e+16"),
        (1e21, "1e+21"),
        (1.5e300, "1.5e+300"),
        // It lies halfway between this text and the one that ends in 3: the even digit is taken.
        (85_826_394_969_431.13, "85826394969431.12"),
        (f64::MAX, "1.7976931348623157e+308"),
        (f64::MIN_POSITIVE, "2.2250738585072014e-308"),
        (f64::from_bits(1), "5e-324"),
    ] {
        let text = written(&Json::Float(value));
        assert_eq!(text, expected);
        // A reader takes it for a float, and an exact one for the same float.
        let read: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(read.is_f64(), "{text}");
        assert_eq!(text.parse::<f64>().unwrap().to_bits(), value.to_bits());
    }
}

#[test]
fn any_float_reads_back_from_the_fewest_digits() {
    let digits = |text: &str| -> String {
        let number = text.split('e').next().unwrap_or_default();
        let digits: String = number.chars().filter(char::is_ascii_digit).collect();
        digits.trim_matches('0').to_owned()
    };
    let mut random = fastrand::Rng::with_seed(16);
    for round in 0..200_000 {
        let value = if round & 1 == 0 {
            f64::from_bits(random.u64(..))
        } else {
            (random.f64() - 0.5) * 10_f64.powi(random.i32(-7..19))
        };
        if value.is_finite() {
            let text = written(&Json::Float(value));
            assert_eq!(text.parse::<f64>().unwrap().to_bits(), value.to_bits());
            assert!(text.contains(['.', 'e']), "{text}");
            let shortest = digits(&format!("{value:e}"));
            assert_eq!(digits(&text).len(), shortest.len(), "{text}");
        }
    }
}

#[test]
fn a_value_that_is_not_finite_at_any_depth_does_not_fit() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let nested = object([("a", Json::Array(vec![Json::Null, Json::Float(value)]))]);
        assert_eq!(JsonText::new(&nested), None);
    }
}

#[test]
fn values_nest_to_the_limit_and_no_deeper() {
    let nested = |depth| (0..depth).fold(Json::Null, |inner, _| object([("v", inner)]));
    let deepest = nested(MAX_JSON_DEPTH);
    let expected = r#"{"v":"#.repeat(MAX_JSON_DEPTH) + "null" + &"}".repeat(MAX_JSON_DEPTH);
    assert_eq!(written(&deepest), expected);
    assert_eq!(JsonText::new(&nested(MAX_JSON_DEPTH + 1)), None);
    assert_eq!(JsonText::new(&Json::Array(vec![deepest])), None);
}

#[test]
fn a_parser_reads_back_what_was_written() {
    let value = object([
        (
            "k\"\\\u{1}",
            Json::Array(vec![Json::Null, Json::Boolean(false)]),
        ),
        (
            "n",
            object([("x", Json::Float(1e-9)), ("y", text("\u{85}"))]),
        ),
    ]);
    let read: serde_json::Value = serde_json::from_str(&written(&value)).unwrap();
    assert_eq!(
        read,
        serde_json::json!({"k\"\\\u{1}": [null, false], "n": {"x": 1e-9, "y": "\u{85}"}})
    );
}

#[test]
fn a_host_that_writes_its_own_value_gets_the_text_of_the_same_json() {
    let value = object([
        ("a", Json::Array(vec![Json::Float(1e16), Json::Null])),
        ("b", object([("", Json::Boolean(true))])),
        ("c", Json::Integer(-1)),
        ("d", text("\"")),
    ]);
    let host = JsonText::write(|to| {
        assert!(to.start_object());
        to.key("a");
        assert!(to.start_array());
        to.float(1e16);
        to.null();
        to.end();
        to.key("b");
        assert!(to.start_object());
        to.key("");
        to.boolean(true);
        to.end();
        to.key("c");
        to.integer(-1);
        to.key("d");
        to.text("\"");
        to.end();
    });
    assert_eq!(host, JsonText::new(&value));
    assert!(host.is_some());
}

#[test]
fn calls_that_do_not_make_one_whole_value_have_no_text() {
    type Calls = fn(&mut JsonWriter<'_>);
    let wrong: [(&str, Calls); 12] = [
        ("nothing", |_| ()),
        ("two values", |to| {
            to.null();
            to.null();
        }),
        ("an array after a value", |to| {
            to.null();
            to.start_array();
            to.end();
        }),
        ("a key in no object", |to| to.key("k")),
        ("a key in an array", |to| {
            to.start_array();
            to.key("k");
            to.null();
            to.end();
        }),
        ("a key without a value", |to| {
            to.start_object();
            to.key("k");
            to.end();
        }),
        ("two keys for a value", |to| {
            to.start_object();
            to.key("k");
            to.key("l");
            to.null();
            to.end();
        }),
        ("a value without a key", |to| {
            to.start_object();
            to.null();
            to.end();
        }),
        ("an array that is left open", |to| {
            to.start_array();
        }),
        ("an object that is left open", |to| {
            to.start_object();
        }),
        ("an end of nothing", |to| {
            to.null();
            to.end();
        }),
        ("a value that the host refuses", |to| {
            to.start_array();
            to.refuse();
            to.null();
            to.end();
        }),
    ];
    for (name, calls) in wrong {
        assert_eq!(JsonText::write(calls), None, "{name}");
    }
}

#[test]
fn a_writer_says_where_a_value_is_too_deep_even_after_it_was_refused() {
    let text = JsonText::write(|to| {
        to.refuse();
        for depth in 0..MAX_JSON_DEPTH + 2 {
            assert_eq!(to.start_array(), depth < MAX_JSON_DEPTH);
        }
        to.end();
        assert!(to.start_object());
        assert!(!to.start_object());
        assert!(format!("{to:?}").contains("fits: false"));
    });
    assert_eq!(text, None);
}
