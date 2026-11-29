//! The meta-schema table: each place named once with the package's words, and what the table
//! leaves to the receiver.

use super::{checks_meta_schema, meta_schema_problems, property_name_problems};
use crate::js::JsValue;
use crate::js::json_parse::json_parse;

fn problems(text: &str) -> Vec<String> {
    meta_schema_problems(&json_parse(text).unwrap())
}

#[test]
fn a_nested_schema_is_checked_by_the_table() {
    assert_eq!(
        problems(r#"{"properties":{"a":{"properties":{"b":{"minLength":-1}}}}}"#),
        ["/properties/a/properties/b/minLength must be a non-negative integer"]
    );
    assert_eq!(
        problems(r#"{"type":"strin"}"#),
        [
            "/type must be one of array, boolean, integer, null, number, object, string, or a list of unique ones"
        ]
    );
    assert_eq!(
        meta_schema_problems(&JsValue::Undefined),
        ["(root) must be a schema (an object or a boolean)"]
    );
}

#[test]
fn then_is_a_schema_and_unknown_keywords_pass() {
    assert_eq!(
        problems(r#"{"then":5}"#),
        ["/then must be a schema (an object or a boolean)"]
    );
    assert!(problems(r#"{"x-anything":5,"$anchor":"1x"}"#).is_empty());
}

#[test]
fn numbers_are_read_as_javascript_reads_them() {
    let positive = JsValue::from([("multipleOf", JsValue::Number(f64::INFINITY))]);
    assert!(meta_schema_problems(&positive).is_empty());
    let nan = JsValue::from([("maximum", JsValue::Number(f64::NAN))]);
    assert_eq!(meta_schema_problems(&nan), ["/maximum must be a number"]);
    let zero = JsValue::from([("minLength", JsValue::Number(-0.0))]);
    assert!(meta_schema_problems(&zero).is_empty());
}

#[test]
fn names_and_dialects() {
    let schema = json_parse(r#"{"properties":{"ok":{},"has space":{}}}"#).unwrap();
    assert_eq!(property_name_problems(&schema).len(), 1);
    assert!(checks_meta_schema(&json_parse(r#"{"$schema":5}"#).unwrap()));
    assert!(!checks_meta_schema(
        &json_parse(r#"{"$schema":"http://json-schema.org/draft-07/schema#"}"#).unwrap()
    ));
}
