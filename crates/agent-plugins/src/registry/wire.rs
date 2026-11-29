//! What a call by name decodes and answers: arguments decoded into a port's parameters, results
//! and errors encoded into an [`Answer`].

use std::fmt::Display;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::js::value::{JsValue, to_js_value};

/// What a call answers (the module comment of [`crate::registry`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// The function's result.
    Result(JsValue),
    /// The message of what the function throws.
    Throws(String),
    /// A bug of the call: an unknown name, arguments that do not decode.
    Fault(String),
}

/// One parameter, decoded from the argument at its place.
pub trait Param: Sized {
    /// The argument at `index` (missing: `undefined`) as this parameter.
    ///
    /// # Errors
    ///
    /// The argument does not decode as the parameter's type.
    fn param(args: &[JsValue], index: usize) -> Result<Self, String>;
}

impl<T: DeserializeOwned> Param for T {
    /// The argument decoded as `T`, with JavaScript's values as they are: a [`JsValue`]
    /// parameter takes any (`undefined` too), an `Option` takes `undefined` and `null` as `None`,
    /// any other refuses `undefined`.
    fn param(args: &[JsValue], index: usize) -> Result<Self, String> {
        let raw = args.get(index).cloned().unwrap_or_default();
        T::deserialize(raw).map_err(|error| format!("argument {index} does not decode: {error}"))
    }
}

/// A rest parameter (`...values` in the TypeScript): the arguments from its place on, each decoded
/// as `T`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rest<T>(pub Vec<T>);

impl<T: DeserializeOwned> Param for Rest<T> {
    fn param(args: &[JsValue], index: usize) -> Result<Self, String> {
        (index..args.len())
            .map(|at| T::param(args, at))
            .collect::<Result<_, _>>()
            .map(Rest)
    }
}

/// An export's body: a closure over decoded parameters (none, for a constant), called with the
/// arguments of a call.
pub trait Handler<P> {
    /// What the body answers.
    type Output;

    /// Decodes the arguments for the body's parameters and calls it.
    ///
    /// # Errors
    ///
    /// An argument does not decode.
    fn call(self, args: &[JsValue]) -> Result<Self::Output, String>;
}

macro_rules! handlers {
    ($($name:ident $index:tt),*) => {
        impl<Body, Out, $($name: Param),*> Handler<($($name,)*)> for Body
        where
            Body: FnOnce($($name),*) -> Out,
        {
            type Output = Out;

            #[allow(unused_variables, clippy::allow_attributes, reason = "a constant reads no argument")]
            fn call(self, args: &[JsValue]) -> Result<Out, String> {
                Ok(self($($name::param(args, $index)?),*))
            }
        }
    };
}

handlers!();
handlers!(A 0);
handlers!(A 0, B 1);
handlers!(A 0, B 1, C 2);
handlers!(A 0, B 1, C 2, D 3);
handlers!(A 0, B 1, C 2, D 3, E 4);
handlers!(A 0, B 1, C 2, D 3, E 4, F 5);
handlers!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
handlers!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);

/// The body of an export called with a call's arguments (for `exports!`(crate::registry::exports)).
///
/// # Errors
///
/// An argument does not decode.
pub fn apply<P, B: Handler<P>>(args: &[JsValue], body: B) -> Result<B::Output, String> {
    body.call(args)
}

/// The answer of a call's body, a decoding failure as a fault.
pub fn run(body: impl FnOnce() -> Result<Answer, String>) -> Answer {
    body().unwrap_or_else(Answer::Fault)
}

fn encode<R: Serialize>(result: &R) -> Result<JsValue, String> {
    to_js_value(result).map_err(|error| format!("the result does not encode: {error}"))
}

/// A result; `None` (and so `null` at the top) is `undefined`.
pub fn ok<R: Serialize>(result: R) -> Answer {
    match encode(&result) {
        Ok(JsValue::Null) => Answer::Result(JsValue::Undefined),
        Ok(value) => Answer::Result(value),
        Err(why) => Answer::Fault(why),
    }
}

/// A result whose `None` is `null`, for a function the TypeScript types `… | null`.
pub fn nullable<R: Serialize>(result: R) -> Answer {
    encode(&result).map_or_else(Answer::Fault, Answer::Result)
}

/// A result or what the TypeScript throws.
pub fn fallible<R: Serialize, E: Display>(result: Result<R, E>) -> Answer {
    match result {
        Ok(value) => ok(value),
        Err(error) => Answer::Throws(error.to_string()),
    }
}

/// The result of an async function that settles without waiting on a port: polled once, as the
/// recorded call held no port to wait on; a future still pending is a fault, never an answer.
pub fn awaited<F: Future<Output: Serialize>>(future: F) -> Answer {
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    match std::pin::pin!(future).poll(&mut context) {
        std::task::Poll::Ready(result) => ok(result),
        std::task::Poll::Pending => Answer::Fault("the future waits on a port".to_owned()),
    }
}

/// An order as JavaScript's comparators answer it: `-1`, `0` or `1`.
#[must_use]
pub const fn sign(order: std::cmp::Ordering) -> i8 {
    match order {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}
