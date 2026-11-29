//! Tests of `js.rs`.

use indexmap::IndexMap;

use super::*;

// bun -e 'console.log([1, -0, 1e300, 1.5, NaN, Infinity].map(Number.isInteger))' prints
// [ true, true, true, false, false, false ]
// bun -e 'console.log(["7".padStart(2, "0"), "2026".padStart(4, "0"), "-1".padStart(4, "0"),
// "x".padStart(4, "ab"), "x".padStart(3, "")])' prints [ "07", "2026", "00-1", "abax", "x" ]
#[test]
fn pad_start_follows_javascript() {
    let padded = [
        pad_start("7", 2, "0"),
        pad_start("2026", 4, "0"),
        pad_start("-1", 4, "0"),
        pad_start("x", 4, "ab"),
        pad_start("x", 3, ""),
    ];
    assert_eq!(padded, ["07", "2026", "00-1", "abax", "x"]);
}

#[test]
fn integers_follow_javascript() {
    let answers = [1.0, -0.0, 1e300, 1.5, f64::NAN, f64::INFINITY].map(is_integer);
    assert_eq!(answers, [true, true, true, false, false, false]);
}

// bun -e 'console.log(NaN === NaN, 0 === -0, null === undefined, "1" === 1)' prints
// false true false false
#[test]
fn strict_equality_follows_javascript() {
    let nan = JsValue::Number(f64::NAN);
    assert!(!strict_equals(&nan, &nan));
    assert!(strict_equals(&JsValue::Number(0.0), &JsValue::Number(-0.0)));
    assert!(!strict_equals(&JsValue::Null, &JsValue::Undefined));
    assert!(!strict_equals(&JsValue::from("1"), &JsValue::Number(1.0)));
    assert!(strict_equals(&JsValue::from("a"), &JsValue::from("a")));
}

// bun -e 'console.log([undefined,null,false,0,-0,NaN,"","0",[],{}].map(Boolean))' prints
// [ false, false, false, false, false, false, false, true, true, true ]
#[test]
fn truthiness_follows_javascript() {
    let falsy = [
        JsValue::Undefined,
        JsValue::Null,
        JsValue::Bool(false),
        JsValue::Number(0.0),
        JsValue::Number(-0.0),
        JsValue::Number(f64::NAN),
        JsValue::String(String::new()),
    ];
    assert!(falsy.iter().all(|value| !is_truthy(value)));
    let truthy = [
        JsValue::String("0".to_owned()),
        JsValue::Array(Vec::new()),
        JsValue::Object(JsObject::new()),
        JsValue::Number(1.0),
    ];
    assert!(truthy.iter().all(is_truthy));
}

// bun -e 'console.log(JSON.stringify(" a\u00a0\ufeff\u0085 ".trimEnd()))' prints " a" ahead of U+0085
#[test]
fn trim_end_cuts_javascripts_blanks() {
    assert_eq!(trim_end(" a\u{A0}\u{FEFF} "), " a");
    assert_eq!(trim_end("a\u{85}"), "a\u{85}");
}

// bun -e 'console.log(Object.keys({b:1,"10":2,a:3,"2":4}))' prints [ "2", "10", "b", "a" ]
#[test]
fn a_record_is_held_in_key_order() {
    let map = IndexMap::from([
        ("b".to_owned(), 1),
        ("10".to_owned(), 2),
        ("a".to_owned(), 3),
        ("2".to_owned(), 4),
    ]);
    let keys: Vec<String> = in_key_order(map).into_keys().collect();
    assert_eq!(keys, ["2", "10", "b", "a"]);
}

// bun -e 'console.log(JSON.stringify(["a\r\nb","a\r\r\nb\r","\n","", "a\rb"].map((t) => t.split(/\r?\n/))))' prints
// [["a","b"],["a\r","b\r"],["",""],[""],["a\rb"]]
#[test]
fn lines_are_cut_at_a_line_feed_with_one_carriage_return() {
    assert_eq!(split_line_breaks("a\r\nb"), ["a", "b"]);
    assert_eq!(split_line_breaks("a\r\r\nb\r"), ["a\r", "b\r"]);
    assert_eq!(split_line_breaks("\n"), ["", ""]);
    assert_eq!(split_line_breaks(""), [""]);
    assert_eq!(split_line_breaks("a\rb"), ["a\rb"]);
}

#[test]
fn the_space_class_is_javascripts_whitespace() {
    let class = Regex::new(&format!("^[{SPACE_CLASS}]$")).ok();
    assert!(class.is_some());
    for point in 0..=0x2FFFF_u32 {
        let Some(character) = char::from_u32(point) else {
            continue;
        };
        let text = character.to_string();
        let in_class = class.as_ref().is_some_and(|regex| regex.is_match(&text));
        assert_eq!(in_class, is_whitespace(character), "U+{point:04X}");
    }
}

#[test]
fn numbers_read_as_javascript_writes_them() {
    let cases = [
        (1.0, "1"),
        (-0.0, "0"),
        (0.1, "0.1"),
        (123.456, "123.456"),
        (1e21, "1e+21"),
        (1e20, "100000000000000000000"),
        (1e-7, "1e-7"),
        (0.000_001, "0.000001"),
        (1.5e-7, "1.5e-7"),
        (2.5e25, "2.5e+25"),
        (900_719_925_474_099.2, "900719925474099.2"),
        (f64::NAN, "NaN"),
        (f64::NEG_INFINITY, "-Infinity"),
    ];
    for (value, text) in cases {
        assert_eq!(number_to_string(value), text, "{value:e}");
    }
}

#[test]
fn fixed_rounds_half_up_on_the_exact_value() {
    let cases = [
        (16.25, 1, "16.3"),
        (16.2, 1, "16.2"),
        (0.5, 0, "1"),
        (2.5, 0, "3"),
        (9.96, 1, "10.0"),
        (0.0, 1, "0.0"),
        (-1.25, 1, "-1.3"),
        (1.005, 2, "1.00"),
        (123.456, 1, "123.5"),
    ];
    for (value, digits, text) in cases {
        assert_eq!(to_fixed(value, digits), text, "{value} {digits}");
    }
}

#[test]
fn bitwise_and_hex_readings_follow_javascript() {
    assert_eq!(to_int32(4_294_967_295.0), -1);
    assert_eq!(to_int32(65_536.0 * 65_536.0 + 5.0), 5);
    assert_eq!(to_int32(f64::NAN), 0);
    assert_eq!(parse_int_hex("fe80"), 65_152.0);
    assert_eq!(parse_int_hex("1.2.3.4"), 1.0);
    assert_eq!(parse_int_hex("0x1f"), 31.0);
    assert!(parse_int_hex("").is_nan());
    assert!(parse_int_hex(".").is_nan());
    assert_eq!(parse_int_hex(" -a"), -10.0);
}

// bun -e 'for (const t of ["2744f72f879b898395472a", "270d8cb562dff97574edf942a0",
//   "415c05406b0c2a775d08", "f".repeat(256), "1"+"0".repeat(256), "0".repeat(300)+"ff"])
//   console.log(Number.parseInt(t, 16))'
// JavaScriptCore sums a long run digit by digit, so it is not the correctly rounded number
// (`Number(BigInt("0x2744f72f879b898395472a"))` is 4.747378765646893e+25).
#[test]
fn long_hex_runs_are_summed_as_the_runtime_sums_them() {
    assert_eq!(
        parse_int_hex("2744f72f879b898395472a"),
        4.747_378_765_646_894e25
    );
    assert_eq!(
        parse_int_hex("270d8cb562dff97574edf942a0"),
        3.094_091_749_370_986e30
    );
    assert_eq!(
        parse_int_hex("415c05406b0c2a775d08"),
        3.086_513_002_613_769_4e23
    );
    assert_eq!(parse_int_hex(&"f".repeat(256)), f64::INFINITY);
    assert_eq!(
        parse_int_hex(&format!("1{}", "0".repeat(256))),
        f64::INFINITY
    );
    assert_eq!(parse_int_hex(&format!("{}ff", "0".repeat(300))), 255.0);
}

// bun -e 'console.log(Object.keys({b:1, "10":1, "2":1, "01":1, a:1, "4294967295":1,
//   "4294967294":1}))' lists 2, 10, 4294967294, b, 01, a, 4294967295.
#[test]
fn key_order_lists_indexes_first() {
    let keys: Vec<String> = ["b", "10", "2", "01", "a", "4294967295", "4294967294"]
        .iter()
        .map(|key| (*key).to_owned())
        .collect();
    let ordered: Vec<&str> = key_order(&keys).into_iter().map(String::as_str).collect();
    assert_eq!(
        ordered,
        ["2", "10", "4294967294", "b", "01", "a", "4294967295"]
    );
}

#[test]
fn order_is_by_code_unit() {
    assert_eq!(
        compare_code_units("\u{FF61}", "\u{1F600}"),
        Ordering::Greater
    );
    assert_eq!("\u{FF61}".cmp("\u{1F600}"), Ordering::Less);
    assert_eq!(code_unit_length("a\u{1F600}"), 3);
    assert_eq!(trim("\u{FEFF} a \u{85}"), "a \u{85}");
}

#[test]
fn the_space_class_is_is_whitespace() {
    let class = Regex::new(&format!("^[{SPACE_CLASS}]$")).ok();
    assert!(class.is_some(), "the class compiles");
    for character in (0..=0xFFFF_u32).filter_map(char::from_u32) {
        assert_eq!(
            class
                .as_ref()
                .is_some_and(|class| class.is_match(&character.to_string())),
            is_whitespace(character),
            "U+{:04X}",
            u32::from(character)
        );
    }
}

#[test]
fn safe_integers_end_at_two_to_the_53_minus_1() {
    assert!(is_safe_integer(0.0));
    assert!(is_safe_integer(-0.0));
    assert!(is_safe_integer(MAX_SAFE_INTEGER));
    assert!(is_safe_integer(-MAX_SAFE_INTEGER));
    assert!(!is_safe_integer(MAX_SAFE_INTEGER + 1.0));
    assert!(!is_safe_integer(1.5));
    assert!(!is_safe_integer(f64::NAN));
    assert!(!is_safe_integer(f64::INFINITY));
}

#[test]
fn keys_list_indexes_first() {
    let members: JsValue =
        json_parse::json_parse(r#"{"b":1,"10":2,"2":3,"01":4,"a":5}"#).unwrap_or_default();
    let keys: Vec<&str> = members
        .as_object()
        .map(property_order)
        .unwrap_or_default()
        .into_iter()
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(keys, ["2", "10", "b", "01", "a"]);
}

// bun -e 'console.log(JSON.stringify({b:1,"2":[0,5,-0,"a\n"],d:null}),
//   JSON.stringify({a:undefined,b:NaN,c:[undefined]}))' writes
// {"2":[0,5,0,"a\n"],"b":1,"d":null} and {"b":null,"c":[null]}.
#[test]
fn json_stringify_writes_what_javascript_writes() {
    let value =
        json_parse::json_parse(r#"{"b":1,"2":[0,5,-0,"a\n"],"d":null}"#).unwrap_or_default();
    assert_eq!(
        json_stringify(&value).as_deref(),
        Some(r#"{"2":[0,5,0,"a\n"],"b":1,"d":null}"#)
    );
    assert_eq!(json_stringify(&JsValue::Undefined), None);
    let object = JsValue::from([
        ("a", JsValue::Undefined),
        ("b", JsValue::Number(f64::NAN)),
        ("c", JsValue::Array(vec![JsValue::Undefined])),
    ]);
    assert_eq!(
        json_stringify(&object).as_deref(),
        Some(r#"{"b":null,"c":[null]}"#)
    );
}

// bun -e 'console.log([undefined,null,false,0,-0,NaN,"","0",[],{},1].map(Boolean).join())'
// writes false,false,false,false,false,false,false,true,true,true,true.
#[test]
fn is_truthy_answers_as_javascript() {
    let falsy = [
        JsValue::Undefined,
        JsValue::Null,
        JsValue::Bool(false),
        JsValue::Number(0.0),
        JsValue::Number(-0.0),
        JsValue::Number(f64::NAN),
        JsValue::String(String::new()),
    ];
    assert!(falsy.iter().all(|value| !is_truthy(value)));
    let truthy = [
        JsValue::String("0".to_owned()),
        JsValue::Array(Vec::new()),
        JsValue::Object(JsObject::new()),
        JsValue::Number(1.0),
    ];
    assert!(truthy.iter().all(is_truthy));
}

#[test]
fn line_terminators_are_the_four_dot_skips() {
    for character in ['\n', '\r', '\u{2028}', '\u{2029}'] {
        assert!(is_line_terminator(character));
    }
    for character in [' ', '\t', '\u{85}', 'a'] {
        assert!(!is_line_terminator(character));
    }
}
