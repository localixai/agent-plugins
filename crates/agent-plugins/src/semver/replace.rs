//! What turns a range's sugar into plain comparators (`classes/range.js`, from `parseComparator`
//! to `hyphenReplace`): carets, tildes, x-ranges, stars, `>=0.0.0` and hyphen ranges, with the
//! `loose` off and `includePrerelease` as the range was read with (`Options`): with it, the lower
//! bounds the sugar writes take `-0`, the lowest pre-release, so a pre-release inside them is in.
//! A number the package adds one to (`+M + 1`) is a JavaScript number, written as JavaScript
//! writes it (`js::number_to_string`).

use crate::js::{number, number_to_string, trim};

use crate::js::regexp::RegExpMatch;

use super::range::split_blanks;
use super::re::{BUILD, CARET, GTE0, GTE0PRE, STAR, TILDE, XRANGE, group, replace, replace_with};

/// `+text + 1`, as JavaScript writes it.
fn plus_one(text: &str) -> String {
    number_to_string(number(text) + 1.0)
}

/// `isX(id)`: no part, `x`, `X` or `*`.
fn is_x(id: Option<&str>) -> bool {
    id.is_none_or(|id| id.is_empty() || id.eq_ignore_ascii_case("x") || id == "*")
}

/// `invalidXRangeOrder(M, m, p)`: an x before a number (`x.1`, `1.x.2`).
fn invalid_x_range_order(major: Option<&str>, minor: Option<&str>, patch: Option<&str>) -> bool {
    (is_x(major) && !is_x(minor))
        || (is_x(minor) && patch.is_some_and(|p| !p.is_empty()) && !is_x(patch))
}

/// `options.includePrerelease ? '-0' : ''`: what a lower bound of the sugar ends with.
const fn lowest(include_prerelease: bool) -> &'static str {
    if include_prerelease { "-0" } else { "" }
}

/// `parseComparator(comp, options)`: the build cut, then carets, tildes, x-ranges and stars
/// replaced.
pub(super) fn parse_comparator(comp: &str, include_prerelease: bool) -> String {
    let comp = replace(&BUILD, comp, "");
    let comp = replace_carets(&comp, include_prerelease);
    let comp = replace_tildes(&comp, include_prerelease);
    let comp = replace_x_ranges(&comp, include_prerelease);
    replace_stars(&comp)
}

/// Each blank-separated part of `comp` (trimmed) replaced by `one`, joined by a space.
fn each_part(comp: &str, one: impl Fn(&str) -> String) -> String {
    let parts: Vec<String> = split_blanks(comp).into_iter().map(one).collect();
    parts.join(" ")
}

/// The groups `M`, `m`, `p` and `pr` of a tilde, caret or x-range match, from `first`.
fn parts(found: &RegExpMatch, first: usize) -> [Option<&str>; 4] {
    [first, first + 1, first + 2, first + 3].map(|index| group(found, index))
}

/// `~`, `~>` (any); `~2`, `~2.x` (`>=2.0.0 <3.0.0-0`); `~1.2` (`>=1.2.0 <1.3.0-0`); `~1.2.3`
/// (`>=1.2.3 <1.3.0-0`); `~0.0.1` (`>=0.0.1 <0.1.0-0`).
fn replace_tildes(comp: &str, include_prerelease: bool) -> String {
    each_part(trim(comp), |part| replace_tilde(part, include_prerelease))
}

fn replace_tilde(comp: &str, include_prerelease: bool) -> String {
    // With pre-releases, the lower bound is `-0`, so `~1.2` stays the `1.2.x` it is documented as.
    let z = lowest(include_prerelease);
    replace_with(&TILDE, comp, |found| {
        let [major, minor, patch, pre] = parts(found, 1);
        let (major_text, minor_text) = (major.unwrap_or_default(), minor.unwrap_or_default());
        let patch_text = patch.unwrap_or_default();
        if is_x(major) {
            String::new()
        } else if is_x(minor) {
            format!(">={major_text}.0.0{z} <{}.0.0-0", plus_one(major_text))
        } else if is_x(patch) {
            format!(
                ">={major_text}.{minor_text}.0{z} <{major_text}.{}.0-0",
                plus_one(minor_text)
            )
        } else if let Some(pre) = pre.filter(|pre| !pre.is_empty()) {
            format!(
                ">={major_text}.{minor_text}.{patch_text}-{pre} <{major_text}.{}.0-0",
                plus_one(minor_text)
            )
        } else {
            format!(
                ">={major_text}.{minor_text}.{patch_text} <{major_text}.{}.0-0",
                plus_one(minor_text)
            )
        }
    })
}

/// `^` (any); `^2`, `^2.x`, `^2.0` (`>=2.0.0 <3.0.0-0`); `^1.2.3` (`>=1.2.3 <2.0.0-0`); `^0.0.1`
/// (`>=0.0.1 <0.0.2-0`); `^0.1.0` (`>=0.1.0 <0.2.0-0`).
fn replace_carets(comp: &str, include_prerelease: bool) -> String {
    each_part(trim(comp), |part| replace_caret(part, include_prerelease))
}

fn replace_caret(comp: &str, include_prerelease: bool) -> String {
    let z = lowest(include_prerelease);
    replace_with(&CARET, comp, |found| {
        let [major, minor, patch, pre] = parts(found, 1);
        let (major_text, minor_text) = (major.unwrap_or_default(), minor.unwrap_or_default());
        let patch_text = patch.unwrap_or_default();
        if is_x(major) {
            return String::new();
        }
        if is_x(minor) {
            return format!(">={major_text}.0.0{z} <{}.0.0-0", plus_one(major_text));
        }
        if is_x(patch) {
            let upper = if major_text == "0" {
                format!("{major_text}.{}.0-0", plus_one(minor_text))
            } else {
                format!("{}.0.0-0", plus_one(major_text))
            };
            return format!(">={major_text}.{minor_text}.0{z} <{upper}");
        }
        let lower = match pre.filter(|pre| !pre.is_empty()) {
            Some(pre) => format!("{major_text}.{minor_text}.{patch_text}-{pre}"),
            None => format!("{major_text}.{minor_text}.{patch_text}"),
        };
        let upper = match (major_text, minor_text) {
            ("0", "0") => format!("{major_text}.{minor_text}.{}-0", plus_one(patch_text)),
            ("0", _) => format!("{major_text}.{}.0-0", plus_one(minor_text)),
            _ => format!("{}.0.0-0", plus_one(major_text)),
        };
        format!(">={lower} <{upper}")
    })
}

fn replace_x_ranges(comp: &str, include_prerelease: bool) -> String {
    each_part(comp, |part| replace_x_range(part, include_prerelease))
}

fn replace_x_range(comp: &str, include_prerelease: bool) -> String {
    let comp = trim(comp);
    replace_with(&XRANGE, comp, |found| {
        let whole = group(found, 0).unwrap_or_default();
        let gtlt = group(found, 1).unwrap_or_default();
        let [major, minor, patch, _] = parts(found, 2);
        if invalid_x_range_order(major, minor, patch) {
            return comp.to_owned();
        }
        // With pre-releases, a lower bound is `-0`, the lowest pre-release.
        let pre = lowest(include_prerelease);
        x_range(whole, (gtlt, pre), [major, minor, patch])
    })
}

/// One x-range's comparators (`replaceXRange`'s callback, past its order check): `gtlt` and the
/// `pr` its lower bounds end with.
fn x_range(
    whole: &str,
    (gtlt, pre): (&str, &str),
    [major, minor, patch]: [Option<&str>; 3],
) -> String {
    let x_major = is_x(major);
    let x_minor = x_major || is_x(minor);
    let any_x = x_minor || is_x(patch);
    let gtlt = if gtlt == "=" && any_x { "" } else { gtlt };
    let major_text = major.unwrap_or_default().to_owned();
    let minor_text = minor.unwrap_or_default().to_owned();
    if x_major {
        // Nothing is allowed, or nothing is forbidden.
        return if gtlt == ">" || gtlt == "<" {
            "<0.0.0-0"
        } else {
            "*"
        }
        .to_owned();
    }
    if !gtlt.is_empty() && any_x {
        // The patch is an x: an x is 0, and `>1` is `>=2.0.0`, `<=1.2` is `<1.3.0-0`.
        let (mut major, mut minor) = (
            major_text,
            if x_minor { "0".to_owned() } else { minor_text },
        );
        let gtlt = match gtlt {
            ">" => {
                if x_minor {
                    major = plus_one(&major);
                    "0".clone_into(&mut minor);
                } else {
                    minor = plus_one(&minor);
                }
                ">="
            }
            "<=" => {
                if x_minor {
                    major = plus_one(&major);
                } else {
                    minor = plus_one(&minor);
                }
                "<"
            }
            other => other,
        };
        let pre = if gtlt == "<" { "-0" } else { pre };
        return format!("{gtlt}{major}.{minor}.0{pre}");
    }
    if x_minor {
        return format!(">={major_text}.0.0{pre} <{}.0.0-0", plus_one(&major_text));
    }
    if any_x {
        return format!(
            ">={major_text}.{minor_text}.0{pre} <{major_text}.{}.0-0",
            plus_one(&minor_text)
        );
    }
    whole.to_owned()
}

/// `*` is ANDed with everything else, and `''` means any version: the first `*` is removed.
fn replace_stars(comp: &str) -> String {
    replace(&STAR, trim(comp), "")
}

/// `>=0.0.0` is `*` (`>=0.0.0-0` with pre-releases).
pub(super) fn replace_gte0(comp: &str, include_prerelease: bool) -> String {
    let token = if include_prerelease { &GTE0PRE } else { &GTE0 };
    replace(token, trim(comp), "")
}

/// `hyphenReplace(incPr)`: `1.2 - 3.4.5` is `>=1.2.0 <=3.4.5`, `1.2.3 - 3.4` is
/// `>=1.2.3 <3.5.0-0`; with pre-releases the lower bound takes `-0` and `- 3.4.5` is
/// `<3.4.6-0`.
pub(super) fn hyphen_replace(found: &RegExpMatch, inc_pr: bool) -> String {
    let from = group(found, 1).unwrap_or_default();
    let [from_major, from_minor, from_patch, from_pre] = parts(found, 2);
    let to = group(found, 7).unwrap_or_default();
    let [to_major, to_minor, to_patch, to_pre] = parts(found, 8);
    let (fm, fn_) = (
        from_major.unwrap_or_default(),
        from_minor.unwrap_or_default(),
    );
    let (tm, tn, tp) = (
        to_major.unwrap_or_default(),
        to_minor.unwrap_or_default(),
        to_patch.unwrap_or_default(),
    );
    let z = lowest(inc_pr);
    let lower = if is_x(from_major) {
        String::new()
    } else if is_x(from_minor) {
        format!(">={fm}.0.0{z}")
    } else if is_x(from_patch) {
        format!(">={fm}.{fn_}.0{z}")
    } else if from_pre.is_some_and(|pre| !pre.is_empty()) {
        format!(">={from}")
    } else {
        format!(">={from}{z}")
    };
    let upper = if is_x(to_major) {
        String::new()
    } else if is_x(to_minor) {
        format!("<{}.0.0-0", plus_one(tm))
    } else if is_x(to_patch) {
        format!("<{tm}.{}.0-0", plus_one(tn))
    } else if let Some(pre) = to_pre.filter(|pre| !pre.is_empty()) {
        format!("<={tm}.{tn}.{tp}-{pre}")
    } else if inc_pr {
        format!("<{tm}.{tn}.{}-0", plus_one(tp))
    } else {
        format!("<={to}")
    };
    trim(&format!("{lower} {upper}")).to_owned()
}
