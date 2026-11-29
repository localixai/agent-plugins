//! Property order: the order JavaScript gives an object's members and keys (array indexes first,
//! ascending, then the rest as written).

use crate::js::{JsObject, JsValue};
use indexmap::IndexMap;

/// Whether a key is an array index, which a JavaScript object lists first: the canonical text of
/// an integer from 0 to 2^32 - 2.
pub(super) fn array_index(key: &str) -> Option<u32> {
    let canonical =
        key == "0" || (!key.starts_with('0') && key.bytes().all(|b| b.is_ascii_digit()));
    if !canonical || key.is_empty() {
        return None;
    }
    key.parse::<u32>().ok().filter(|index| *index != u32::MAX)
}

/// Array-index keys ascending, then the others in the order they were written: the order of
/// `Object.keys`, `Object.entries`, `Object.values` and `for...in` over an object.
pub(super) fn ordered<'a, T>(
    items: impl IntoIterator<Item = (&'a String, T)>,
) -> Vec<(&'a String, T)> {
    let mut indexed: Vec<(u32, (&String, T))> = Vec::new();
    let mut named: Vec<(&String, T)> = Vec::new();
    for item in items {
        match array_index(item.0) {
            Some(index) => indexed.push((index, item)),
            None => named.push(item),
        }
    }
    indexed.sort_by_key(|(index, _)| *index);
    indexed
        .into_iter()
        .map(|(_, item)| item)
        .chain(named)
        .collect()
}

/// The members of an object in the order `Object.entries` and `Object.keys` give them: the array
/// indexes ascending, then the other keys in the order they were written.
#[must_use]
pub fn property_order(members: &JsObject) -> Vec<(&String, &JsValue)> {
    ordered(members)
}

/// An object with its members in JavaScript's own order, the order every object JavaScript makes
/// holds them in: what `JSON.parse` and an object literal give, so a reader of the result
/// iterates as `Object.entries` does without sorting again.
#[must_use]
pub fn in_property_order(members: JsObject) -> JsObject {
    if !members.keys().any(|key| array_index(key).is_some()) {
        return members;
    }
    let mut indexed: Vec<(u32, (String, JsValue))> = Vec::new();
    let mut named: Vec<(String, JsValue)> = Vec::new();
    for (key, value) in members {
        match array_index(&key) {
            Some(index) => indexed.push((index, (key, value))),
            None => named.push((key, value)),
        }
    }
    indexed.sort_by_key(|(index, _)| *index);
    indexed
        .into_iter()
        .map(|(_, member)| member)
        .chain(named)
        .collect()
}

/// The keys of a record held as any ordered map (`IndexMap`, a struct's field list) in the order
/// `Object.keys` gives them, as [`property_order`] orders an object's.
#[must_use]
pub fn key_order<'a>(keys: impl IntoIterator<Item = &'a String>) -> Vec<&'a String> {
    ordered(keys.into_iter().map(|key| (key, ())))
        .into_iter()
        .map(|(key, ())| key)
        .collect()
}

/// A record held as any ordered map, with its entries in the order an object holds them: the array
/// indexes ascending, then the other keys as written (`key_order`). A port builds one with it
/// wherever the TypeScript builds an object with `Object.fromEntries` or a spread.
#[must_use]
pub fn in_key_order<V>(map: IndexMap<String, V>) -> IndexMap<String, V> {
    #[expect(
        clippy::needless_collect,
        reason = "the order borrows the map the loop below drains"
    )]
    let order: Vec<String> = key_order(map.keys()).into_iter().cloned().collect();
    let mut map = map;
    order
        .into_iter()
        .filter_map(|key| map.swap_remove(&key).map(|value| (key, value)))
        .collect()
}
