//! What the npm package gets from JavaScript itself and Rust spells differently: strings are
//! UTF-16 code units there (their length, their order), a number has one text and reads from a
//! text by JavaScript's grammar, `JSON.parse` words its errors, `new URL` reads an address,
//! `normalize` composes a text and `new RegExp` reads a pattern by ECMAScript's grammar and
//! matches it on UTF-16 (`regexp`).
//! The ports of its modules use these wherever JavaScript's own semantics reach a result;
//! `scripts/rust/js-oracle.ts` records the built-ins themselves, which `tests/differential/js.rs`
//! holds these to.

pub mod array_join;
pub mod identifier;
pub mod indexing;
pub mod json_parse;
pub mod json_stringify;
mod math;
pub mod normalize;
mod objects;
mod promise;
mod radix;
pub mod regexp;
mod slice;
mod string_to_number;
mod uri;
pub mod url;
pub mod utf16;
pub mod value;

pub use array_join::{array_join, string_of};
pub use json_stringify::{json_stringify, json_stringify_indented};
pub use math::{math_max, math_min, math_round};
pub use objects::{Bytes, Map, RegExp, Set};
pub use promise::{SharedPromise, promise_all, promise_all_pair};
pub use radix::{to_exponential, to_radix_string};
pub use slice::{slice_code_units, slice_index};
pub use string_to_number::number;
pub use uri::{decode_uri_component, encode_uri_component};
pub use value::{JsObject, JsValue};

use std::cmp::Ordering;
use std::sync::LazyLock;

use regex::Regex;

mod order;
pub use order::{in_key_order, in_property_order, key_order, property_order};

/// The order of two texts by UTF-16 code units, JavaScript's `<` on strings. It differs from
/// Rust's byte order only between a character above U+FFFF and one in U+E000..=U+FFFF.
#[must_use]
pub fn compare_code_units(first: &str, second: &str) -> Ordering {
    first.encode_utf16().cmp(second.encode_utf16())
}

/// The length of a text in UTF-16 code units, JavaScript's `String.prototype.length`.
#[must_use]
pub fn code_unit_length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Whether a character is one JavaScript's `trim` removes: its `WhiteSpace` and
/// `LineTerminator`. Rust's `char::is_whitespace` differs in two: it keeps U+FEFF and removes
/// U+0085.
#[must_use]
pub fn is_whitespace(character: char) -> bool {
    matches!(
        character,
        '\u{9}' | '\u{A}' | '\u{B}' | '\u{C}' | '\u{D}' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// Whether a character is a JavaScript `LineTerminator`: one `.` does not match in a regular
/// expression without the `s` flag.
#[must_use]
pub const fn is_line_terminator(character: char) -> bool {
    matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// A text without the blanks around it, as JavaScript's `String.prototype.trim` cuts them.
#[must_use]
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_whitespace)
}

/// JavaScript's `\s` inside a character class of a Rust regular expression, `is_whitespace`'s
/// set (RS6): `[{SPACE_CLASS}]` is `\s` and `[^{SPACE_CLASS}()]` is `[^\s()]`. Rust's own `\s`
/// differs in U+0085 and U+FEFF, as `char::is_whitespace` does.
pub const SPACE_CLASS: &str = r"\t\n\x0B\x0C\r \u{A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}";

/// The largest integer a double holds exactly, `Number.MAX_SAFE_INTEGER` (2^53 - 1).
pub const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// `Number.isSafeInteger`: a whole number a double holds exactly, so within 2^53 - 1 either way.
#[must_use]
pub fn is_safe_integer(value: f64) -> bool {
    value.is_finite() && value.fract() == 0.0 && value.abs() <= MAX_SAFE_INTEGER
}

/// `Number.isInteger`: a finite number with no fraction (`-0` and `1e300` are integers).
#[must_use]
pub fn is_integer(value: f64) -> bool {
    value.is_finite() && value.fract() == 0.0
}

/// `text.padStart(width, fill)`: `fill` repeated in front, cut to fit, until the text is `width`
/// UTF-16 code units long; a longer text or an empty `fill` gives the text as it is.
#[must_use]
pub fn pad_start(text: &str, width: usize, fill: &str) -> String {
    let length = code_unit_length(text);
    let fill_length = code_unit_length(fill);
    if length >= width || fill_length == 0 {
        return text.to_owned();
    }
    let missing = width - length;
    let mut padding: String = fill.repeat(missing.div_ceil(fill_length));
    padding = slice_code_units(&padding, 0, Some(missing));
    padding + text
}

/// A number's text as JavaScript writes it (`String(n)`, `JSON.stringify(n)` for a finite one):
/// the shortest digits that read back as the same number, plain from 1e-6 up to 1e21 and in
/// exponent form outside it.
#[must_use]
pub fn number_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let sign = if value < 0.0 { "-" } else { "" };
    let (digits, exponent) = shortest_digits(value.abs());
    format!("{sign}{}", place_point(&digits, exponent))
}

/// A number with a fixed count of decimals as JavaScript's `Number.prototype.toFixed` writes it:
/// the exact value of the double rounded half up (Rust's `{:.n}` breaks a tie to even, so
/// `16.25` is `16.3` here and `16.2` there). From 1e21 on it is `number_to_string`'s text.
#[must_use]
pub fn to_fixed(value: f64, digits: usize) -> String {
    if value.is_nan() || value.abs() >= 1e21 {
        return number_to_string(value);
    }
    // Thirty places past the wanted ones hold the exact tail for every tie and near-tie.
    let text = format!("{:.*}", digits + 30, value.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((text.as_str(), ""));
    let mut kept: Vec<u8> = whole.bytes().chain(fraction.bytes().take(digits)).collect();
    let mut carry = fraction.as_bytes().get(digits).is_some_and(|d| *d >= b'5');
    for digit in kept.iter_mut().rev() {
        if !carry {
            break;
        }
        carry = *digit == b'9';
        *digit = if carry { b'0' } else { *digit + 1 };
    }
    if carry {
        kept.insert(0, b'1');
    }
    let point = kept.len().saturating_sub(digits);
    let (integer, decimals) = kept.split_at(point);
    let sign = if value < 0.0 { "-" } else { "" };
    let integer: String = integer.iter().map(|byte| char::from(*byte)).collect();
    if digits == 0 {
        return format!("{sign}{integer}");
    }
    let decimals: String = decimals.iter().map(|byte| char::from(*byte)).collect();
    format!("{sign}{integer}.{decimals}")
}

/// A regular expression literal of the package, compiled once. It is an `Option` because a
/// pattern that fails to compile must never panic (RS4); a test of the module catches it.
pub type Pattern = LazyLock<Option<Regex>>;

/// JavaScript's `regex.test(text)` for a [`Pattern`]. The pattern is written with JavaScript's
/// classes (RS6): `[0-9]`, `[A-Za-z0-9_]`, `(?-u:\b)`; `.` is `[^\n\r\u{2028}\u{2029}]`; a flag
/// `i` without `u` folds ASCII letters only, which `(?i-u:...)` spells.
#[must_use]
pub fn regex_test(pattern: &Pattern, text: &str) -> bool {
    pattern.as_ref().is_some_and(|regex| regex.is_match(text))
}

/// JavaScript's `ToInt32` of a number, what its bitwise operators (`&`, `>>`) apply first: the
/// integer part modulo 2^32 read as signed. NaN and the infinities are 0.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "the value is an integer in -2^31..2^31 after the modulo"
)]
pub fn to_int32(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    let wrapped = value.trunc().rem_euclid(4_294_967_296.0);
    let signed = if wrapped >= 2_147_483_648.0 {
        wrapped - 4_294_967_296.0
    } else {
        wrapped
    };
    signed as i32
}

/// JavaScript's `Number.parseInt(text, 16)`: the hexadecimal digits the text starts with
/// (after blanks, with an optional sign and `0x`), or NaN when it starts with none.
#[must_use]
pub fn parse_int_hex(text: &str) -> f64 {
    let trimmed = trim_start(text);
    let (negative, unsigned) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let digits = unsigned
        .strip_prefix("0x")
        .or_else(|| unsigned.strip_prefix("0X"))
        .unwrap_or(unsigned);
    let run: Vec<u32> = digits
        .chars()
        .map_while(|character| character.to_digit(16))
        .collect();
    if run.is_empty() {
        return f64::NAN;
    }
    let number = radix_value(&run, 16.0);
    if negative { -number } else { number }
}

/// The value of digits in a power-of-two radix as the runtime's `parseInt` sums them
/// (JavaScriptCore): digit by digit, most significant first, while it stays below 2^53; past that
/// the digits are summed again from the least significant one, each times a running power of the
/// radix that is itself a double, so a long run is not the correctly rounded number
/// (`parseIntOverflow`). Zeros after the power has overflowed add nothing; any other digit then
/// makes the value infinite.
fn radix_value(digits: &[u32], radix: f64) -> f64 {
    let mut number = 0.0_f64;
    for digit in digits {
        number = number * radix + f64::from(*digit);
    }
    if number < 9_007_199_254_740_992.0 {
        return number;
    }
    let mut sum = 0.0_f64;
    let mut multiplier = 1.0_f64;
    for digit in digits.iter().rev() {
        if multiplier.is_infinite() {
            if *digit != 0 {
                return f64::INFINITY;
            }
        } else {
            sum += f64::from(*digit) * multiplier;
        }
        multiplier *= radix;
    }
    sum
}

/// JavaScript's `Number.parseInt(digits, 8)` of a run of octal digits (as YAML's `0o17` holds
/// after its prefix), NaN for none.
#[must_use]
pub fn parse_int_octal(digits: &str) -> f64 {
    let run: Vec<u32> = digits
        .chars()
        .map_while(|character| character.to_digit(8))
        .collect();
    if run.is_empty() {
        return f64::NAN;
    }
    radix_value(&run, 8.0)
}

/// A text without the blanks before it, as JavaScript's `String.prototype.trimStart` cuts them.
#[must_use]
pub fn trim_start(text: &str) -> &str {
    text.trim_start_matches(is_whitespace)
}

/// A text without the blanks after it, as JavaScript's `String.prototype.trimEnd` cuts them.
#[must_use]
pub fn trim_end(text: &str) -> &str {
    text.trim_end_matches(is_whitespace)
}

/// `text.split(/\r?\n/)`: the lines of a text, each cut at a `\n` or a `\r\n`. A `\r` that is
/// not followed by a `\n` stays in its line, and so does one at the very end of the text.
#[must_use]
pub fn split_line_breaks(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    let last = lines.len().saturating_sub(1);
    for line in lines.iter_mut().take(last) {
        *line = line.strip_suffix('\r').unwrap_or(line);
    }
    lines
}

/// The shortest round-trip digits of a positive finite number and `n`, the position of the
/// decimal point after the first digit counted as JavaScript's algorithm counts it. Of the
/// shortest, the closest to the number, the even one of two as close (Number::toString, ECMA-262
/// §6.1.6.1.20): Rust's shortest digits settle the count, its exact rounding then the digits.
pub(crate) fn shortest_digits(value: f64) -> (String, i64) {
    let shortest = format!("{value:e}");
    let count = shortest
        .split('e')
        .next()
        .unwrap_or_default()
        .bytes()
        .filter(u8::is_ascii_digit)
        .count();
    let scientific = format!("{value:.*e}", count.saturating_sub(1));
    let (mantissa, exponent) = scientific
        .split_once('e')
        .unwrap_or((scientific.as_str(), "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let trimmed = digits.trim_end_matches('0');
    let digits = if trimmed.is_empty() { "0" } else { trimmed };
    (digits.to_owned(), exponent.parse::<i64>().unwrap_or(0) + 1)
}

fn place_point(digits: &str, n: i64) -> String {
    let k = i64::try_from(digits.len()).unwrap_or(i64::MAX);
    if (k..=21).contains(&n) {
        return format!(
            "{digits}{}",
            "0".repeat(usize::try_from(n - k).unwrap_or(0))
        );
    }
    if (1..=21).contains(&n) {
        let (whole, fraction) = digits.split_at(usize::try_from(n).unwrap_or(0));
        return format!("{whole}.{fraction}");
    }
    if (-5..=0).contains(&n) {
        return format!("0.{}{digits}", "0".repeat(usize::try_from(-n).unwrap_or(0)));
    }
    let exponent = n - 1;
    let sign = if exponent < 0 { '-' } else { '+' };
    let (first, rest) = digits.split_at(1);
    let point = if rest.is_empty() {
        String::new()
    } else {
        format!(".{rest}")
    };
    format!("{first}{point}e{sign}{}", exponent.abs())
}

/// Whether JavaScript reads `value` as true in a condition: not `undefined`, `null`, `false`, `0`,
/// `-0`, `NaN` or the empty string.
#[must_use]
pub fn is_truthy(value: &JsValue) -> bool {
    match value {
        JsValue::Undefined | JsValue::Null => false,
        JsValue::Bool(flag) => *flag,
        JsValue::Number(number) => *number != 0.0 && !number.is_nan(),
        JsValue::String(text) => !text.is_empty(),
        JsValue::Array(_) | JsValue::Object(_) => true,
    }
}

/// `a === b`: primitives by value (`NaN` equals nothing, `0` equals `-0`); an array or object only
/// itself, and a [`JsValue`] is owned and has no identity, so it answers `false` for them
/// (`indexOf` and `includes` over a list of primitives).
#[must_use]
pub fn strict_equals(a: &JsValue, b: &JsValue) -> bool {
    match (a, b) {
        (JsValue::Undefined, JsValue::Undefined) | (JsValue::Null, JsValue::Null) => true,
        (JsValue::Bool(a), JsValue::Bool(b)) => a == b,
        (JsValue::Number(a), JsValue::Number(b)) => a == b,
        (JsValue::String(a), JsValue::String(b)) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
