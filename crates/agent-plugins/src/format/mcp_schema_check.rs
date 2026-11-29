//! Ported from `src/format/mcp-schema-check.ts` at sha256:20d45586b1a1, held to its vectors.
//!
//! The check mcp.md ("Tools with invalid input schemas") names: "The schema must be valid against
//! the JSON Schema draft 2020-12 meta-schema", and "Top-level property names must be 1 to 64
//! characters long and use only ASCII letters and digits, `_`, `.`, and `-`". The kit has no JSON
//! Schema validator, so the meta-schema is carried as a table: each keyword of its vocabularies
//! (core, applicator, unevaluated, validation, format, content, meta-data, and the deprecated
//! `definitions` and `dependencies`) with the shape its value must have. A keyword the
//! vocabularies do not define is allowed, as in the meta-schema.

use std::collections::HashSet;

use crate::js::json_stringify::json_stringify;
use crate::js::{JsValue, property_order};
use crate::protocol::is_record::is_record;

/// What a keyword's value must be (`Check`): each of the package's checks by its name there.
#[derive(Clone, Copy, Debug)]
enum Check {
    Text,
    Flag,
    Anything,
    Number,
    Positive,
    Count,
    List,
    StringSet,
    TypeName,
    Schema,
    Schemas,
    SchemaOrStrings,
    /// `mapOf(schema)`.
    MapOfSchema,
    /// `mapOf(flag)`.
    MapOfFlag,
    /// `mapOf(stringSet)`.
    MapOfStringSet,
    /// `mapOf(schemaOrStrings)`.
    MapOfSchemaOrStrings,
}

const SIMPLE_TYPES: [&str; 7] = [
    "array", "boolean", "integer", "null", "number", "object", "string",
];

/// Where problems are written, `path: message`.
type Report<'a> = dyn FnMut(&str, &str) + 'a;

/// `typed(what, test)`: a value `test` refuses is reported as `must be <what>`.
fn typed(what: &str, fine: bool, at: &str, report: &mut Report<'_>) {
    if !fine {
        report(at, &format!("must be {what}"));
    }
}

/// `unique`: no two items with the same JSON text.
fn unique(items: &[JsValue]) -> bool {
    let texts: HashSet<Option<String>> = items.iter().map(json_stringify).collect();
    texts.len() == items.len()
}

fn string_set(value: &JsValue, at: &str, report: &mut Report<'_>) {
    let fine = value
        .as_array()
        .is_some_and(|items| items.iter().all(JsValue::is_string) && unique(items));
    if !fine {
        report(at, "must be an array of unique strings");
    }
}

fn type_name(value: &JsValue, at: &str, report: &mut Report<'_>) {
    let single = [value.clone()];
    let names: &[JsValue] = value.as_array().map_or(&single, Vec::as_slice);
    let fine = !names.is_empty()
        && names.iter().all(|name| {
            name.as_str()
                .is_some_and(|name| SIMPLE_TYPES.contains(&name))
        })
        && unique(names);
    if !fine {
        report(
            at,
            &format!(
                "must be one of {}, or a list of unique ones",
                SIMPLE_TYPES.join(", ")
            ),
        );
    }
}

/// Keywords whose value is a schema and that the table below does not list (the package's
/// `SCHEMA_BRANCHES`: `then`).
const SCHEMA_BRANCHES: [&str; 1] = ["then"];

fn schema(value: &JsValue, at: &str, report: &mut Report<'_>) {
    if value.is_boolean() {
        return;
    }
    let Some(members) = value.as_object().filter(|_| is_record(value)) else {
        report(at, "must be a schema (an object or a boolean)");
        return;
    };
    for (keyword, inner) in property_order(members) {
        let check = keyword_check(keyword).or_else(|| {
            SCHEMA_BRANCHES
                .contains(&keyword.as_str())
                .then_some(Check::Schema)
        });
        if let Some(check) = check {
            run(check, inner, &format!("{at}/{keyword}"), report);
        }
    }
}

fn map_of(each: Check, value: &JsValue, at: &str, report: &mut Report<'_>) {
    let Some(members) = value.as_object().filter(|_| is_record(value)) else {
        report(at, "must be an object");
        return;
    };
    for (key, inner) in property_order(members) {
        run(each, inner, &format!("{at}/{key}"), report);
    }
}

fn schemas(value: &JsValue, at: &str, report: &mut Report<'_>) {
    let Some(items) = value.as_array().filter(|items| !items.is_empty()) else {
        report(at, "must be a non-empty array of schemas");
        return;
    };
    for (index, inner) in items.iter().enumerate() {
        schema(inner, &format!("{at}/{index}"), report);
    }
}

fn schema_or_strings(value: &JsValue, at: &str, report: &mut Report<'_>) {
    if value.is_array() {
        string_set(value, at, report);
    } else {
        schema(value, at, report);
    }
}

/// A number JavaScript's `Number.isFinite` accepts.
fn finite(value: &JsValue) -> Option<f64> {
    value.as_f64().filter(|number| number.is_finite())
}

/// One check of the table on `value`.
fn run(check: Check, value: &JsValue, at: &str, report: &mut Report<'_>) {
    match check {
        Check::Text => typed("a string", value.is_string(), at, report),
        Check::Flag => typed("a boolean", value.is_boolean(), at, report),
        Check::Anything => {}
        Check::Number => typed("a number", finite(value).is_some(), at, report),
        Check::Positive => typed(
            "a number above 0",
            value.as_f64().is_some_and(|number| number > 0.0),
            at,
            report,
        ),
        Check::Count => typed(
            "a non-negative integer",
            finite(value).is_some_and(|number| number.fract() == 0.0 && number >= 0.0),
            at,
            report,
        ),
        Check::List => typed("an array", value.is_array(), at, report),
        Check::StringSet => string_set(value, at, report),
        Check::TypeName => type_name(value, at, report),
        Check::Schema => schema(value, at, report),
        Check::Schemas => schemas(value, at, report),
        Check::SchemaOrStrings => schema_or_strings(value, at, report),
        Check::MapOfSchema => map_of(Check::Schema, value, at, report),
        Check::MapOfFlag => map_of(Check::Flag, value, at, report),
        Check::MapOfStringSet => map_of(Check::StringSet, value, at, report),
        Check::MapOfSchemaOrStrings => map_of(Check::SchemaOrStrings, value, at, report),
    }
}

const KEYWORDS: &[(&str, Check)] = &[
    // core
    ("$id", Check::Text),
    ("$schema", Check::Text),
    ("$ref", Check::Text),
    ("$anchor", Check::Text),
    ("$dynamicRef", Check::Text),
    ("$dynamicAnchor", Check::Text),
    ("$vocabulary", Check::MapOfFlag),
    ("$comment", Check::Text),
    ("$defs", Check::MapOfSchema),
    ("definitions", Check::MapOfSchema),
    // applicator
    ("prefixItems", Check::Schemas),
    ("items", Check::Schema),
    ("contains", Check::Schema),
    ("additionalProperties", Check::Schema),
    ("properties", Check::MapOfSchema),
    ("patternProperties", Check::MapOfSchema),
    ("dependentSchemas", Check::MapOfSchema),
    ("dependencies", Check::MapOfSchemaOrStrings),
    ("propertyNames", Check::Schema),
    ("if", Check::Schema),
    ("else", Check::Schema),
    ("allOf", Check::Schemas),
    ("anyOf", Check::Schemas),
    ("oneOf", Check::Schemas),
    ("not", Check::Schema),
    // unevaluated
    ("unevaluatedItems", Check::Schema),
    ("unevaluatedProperties", Check::Schema),
    // validation
    ("type", Check::TypeName),
    ("const", Check::Anything),
    ("enum", Check::List),
    ("multipleOf", Check::Positive),
    ("maximum", Check::Number),
    ("exclusiveMaximum", Check::Number),
    ("minimum", Check::Number),
    ("exclusiveMinimum", Check::Number),
    ("maxLength", Check::Count),
    ("minLength", Check::Count),
    ("pattern", Check::Text),
    ("maxItems", Check::Count),
    ("minItems", Check::Count),
    ("uniqueItems", Check::Flag),
    ("maxContains", Check::Count),
    ("minContains", Check::Count),
    ("maxProperties", Check::Count),
    ("minProperties", Check::Count),
    ("required", Check::StringSet),
    ("dependentRequired", Check::MapOfStringSet),
    // format, content and meta-data
    ("format", Check::Text),
    ("contentEncoding", Check::Text),
    ("contentMediaType", Check::Text),
    ("contentSchema", Check::Schema),
    ("title", Check::Text),
    ("description", Check::Text),
    ("default", Check::Anything),
    ("deprecated", Check::Flag),
    ("readOnly", Check::Flag),
    ("writeOnly", Check::Flag),
    ("examples", Check::List),
];

/// `KEYWORDS[keyword]` when the table has it as its own member.
fn keyword_check(keyword: &str) -> Option<Check> {
    KEYWORDS
        .iter()
        .find(|(name, _)| *name == keyword)
        .map(|(_, check)| *check)
}

/// The places in `value` that break the draft 2020-12 meta-schema, as `path: message`.
#[must_use]
pub fn meta_schema_problems(value: &JsValue) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    schema(value, "", &mut |path: &str, message: &str| {
        let place = if path.is_empty() { "(root)" } else { path };
        found.push(format!("{place} {message}"));
    });
    found
}

/// "1 to 64 characters long and use only ASCII letters and digits, `_`, `.`, and `-`" (the API's
/// `^[a-zA-Z0-9_.-]{1,64}$`).
fn is_valid_property_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | '-')
        })
}

/// The top-level properties whose names the API would refuse.
#[must_use]
pub fn property_name_problems(value: &JsValue) -> Vec<String> {
    let Some(properties) = value
        .get("properties")
        .filter(|properties| is_record(value) && is_record(properties))
        .and_then(JsValue::as_object)
    else {
        return Vec::new();
    };
    property_order(properties)
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| !is_valid_property_name(name))
        .map(|name| {
            format!("\"{name}\" is not a valid property name: use 1 to 64 ASCII letters, digits, _, . or -")
        })
        .collect()
}

/// The dialect the meta-schema check applies to: none declared, or draft 2020-12.
const DRAFT_2020_12: &str = "https://json-schema.org/draft/2020-12/schema";

/// Whether the meta-schema check applies to `value`'s declared dialect.
#[must_use]
pub fn checks_meta_schema(value: &JsValue) -> bool {
    let declared = if is_record(value) {
        value.get("$schema").and_then(JsValue::as_str)
    } else {
        None
    };
    match declared {
        None => true,
        Some(declared) => declared.strip_suffix('#').unwrap_or(declared) == DRAFT_2020_12,
    }
}

crate::registry::exports! {
    "format/mcp-schema-check" {
        "metaSchemaProblems" => ok |value: JsValue| meta_schema_problems(&value);
        "propertyNameProblems" => ok |value: JsValue| property_name_problems(&value);
        "checksMetaSchema" => ok |value: JsValue| checks_meta_schema(&value);
    }
}

#[cfg(test)]
mod tests;
