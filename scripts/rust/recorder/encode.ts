/**
 * A value as the vectors hold it: JSON, with the few JavaScript values JSON lacks spelled as
 * tagged objects the Rust side reads back (`crates/agent-plugins/tests/support/vectors.rs`).
 * Anything that is not plain data (a function, a class instance, a promise, a cycle, an object
 * the package knows by its identity) makes the whole call unrecordable: `encode` returns
 * `UNRECORDABLE` and the call is skipped.
 *
 * Arguments that hold one object at two places (a shared sub-structure, or the same object given
 * twice) are not plain data either: the vectors would hold two copies, and a function that counts
 * a shared container once (`walkPlainData`) answers a tree of copies differently. A Rust value
 * owns its parts and cannot share one, so such a call is skipped too. A result may share: it is
 * compared as text, where a copy reads the same.
 */

import { createRequire } from 'node:module';

export const UNRECORDABLE: unique symbol = Symbol('unrecordable');
type Encoded = null | boolean | number | string | Encoded[] | { [key: string]: Encoded };
type Result = Encoded | typeof UNRECORDABLE;

const MAX_DEPTH = 64;

/** Whether an object met again away from its own ancestors is written again or refused. */
type Sharing = 'copy' | 'refuse';

/** The objects being written (with `copy`, only the current one's ancestors). */
interface Seen {
  readonly objects: Set<object>;
  readonly sharing: Sharing;
}

function isPlainObject(value: object): boolean {
  const prototype: unknown = Object.getPrototypeOf(value);
  return prototype === Object.prototype || prototype === null;
}

const require = createRequire(import.meta.url);
let probing = false;

/** Whether `carriesIdentity` is asking the package: its calls then are not recorded. */
export const isProbing = (): boolean => probing;

/**
 * Whether the package knows `value` by its identity, which JSON cannot carry: a core package's
 * plugin view (`coreOf`, src/host/core-view.ts), which reads as a plain `Plugin` but is answered
 * as the package it is the view of. Loaded at the first call, after the recorder's loader is in
 * place, so it is the instance the tests use.
 */
function carriesIdentity(value: object): boolean {
  const { coreOf } = require('../../../src/host/core-view.ts') as {
    coreOf: (plugin: object) => unknown;
  };
  probing = true;
  try {
    return coreOf(value) !== undefined;
  } finally {
    probing = false;
  }
}

function encodeNumber(value: number): Encoded {
  if (Number.isFinite(value)) return Object.is(value, -0) ? { $number: '-0' } : value;
  return { $number: String(value) };
}

function encodeList(values: readonly unknown[], seen: Seen, depth: number): Result {
  const out: Encoded[] = [];
  for (const item of values) {
    const encoded = encodeAt(item, seen, depth + 1);
    if (encoded === UNRECORDABLE) return UNRECORDABLE;
    out.push(encoded);
  }
  return out;
}

/** A getter is never called: reading it could count as a read the test then checks. */
function encodeRecord(value: object, seen: Seen, depth: number): Result {
  const out: { [key: string]: Encoded } = {};
  for (const [key, descriptor] of Object.entries(Object.getOwnPropertyDescriptors(value))) {
    if (!descriptor.enumerable) continue;
    if (!('value' in descriptor)) return UNRECORDABLE;
    // A member set to `undefined` is kept (`{"$undefined": true}`), as the bridge's wire keeps
    // it: `{description: undefined}` asks to remove a key, which `{}` does not.
    const item: unknown = descriptor.value;
    const encoded = encodeAt(item, seen, depth + 1);
    if (encoded === UNRECORDABLE) return UNRECORDABLE;
    // Defined, not assigned: `out['__proto__'] = …` would set the prototype and lose the member.
    Object.defineProperty(out, key, {
      value: encoded,
      enumerable: true,
      writable: true,
      configurable: true,
    });
  }
  return out;
}

function encodeObject(value: object, seen: Seen, depth: number): Result {
  if (Array.isArray(value)) {
    return Object.getPrototypeOf(value) === Array.prototype
      ? encodeList(value, seen, depth)
      : UNRECORDABLE;
  }
  if (value instanceof Map) {
    const entries = encodeList([...value.entries()], seen, depth);
    return entries === UNRECORDABLE ? entries : { $map: entries };
  }
  if (value instanceof Set) {
    const items = encodeList([...value.values()], seen, depth);
    return items === UNRECORDABLE ? items : { $set: items };
  }
  if (value instanceof RegExp) return { $regexp: value.source, flags: value.flags };
  if (value instanceof Uint8Array) return { $bytes: Buffer.from(value).toString('base64') };
  if (!isPlainObject(value) || carriesIdentity(value)) return UNRECORDABLE;
  return encodeRecord(value, seen, depth);
}

function encodeAt(value: unknown, seen: Seen, depth: number): Result {
  if (depth > MAX_DEPTH) return UNRECORDABLE;
  if (value === undefined) return { $undefined: true };
  if (value === null || typeof value === 'boolean' || typeof value === 'string') return value;
  if (typeof value === 'number') return encodeNumber(value);
  if (typeof value !== 'object') return UNRECORDABLE;
  if (seen.objects.has(value)) return UNRECORDABLE;
  seen.objects.add(value);
  const encoded = encodeObject(value, seen, depth);
  if (seen.sharing === 'copy') seen.objects.delete(value);
  return encoded;
}

export function encode(value: unknown, sharing: Sharing = 'copy'): Result {
  return encodeAt(value, { objects: new Set(), sharing }, 0);
}
