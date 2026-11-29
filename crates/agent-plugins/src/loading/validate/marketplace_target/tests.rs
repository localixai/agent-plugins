//! Tests of `marketplace_target.rs`.

use super::entries::with_dots;

#[test]
fn writes_bracketed_indexes_with_dots() {
    assert_eq!(with_dots("plugins[0].tags[12]"), "plugins.0.tags.12");
    assert_eq!(with_dots("plugins[a][]x[3"), "plugins[a][]x[3");
    assert_eq!(with_dots("[[1]]"), "[.1]");
}
