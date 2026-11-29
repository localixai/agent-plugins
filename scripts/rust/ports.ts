/**
 * Which Rust files are ports of which TypeScript files, and whether each is current
 * (docs/RUST.md, RS9). A port's first line names its source and the hash of the source's text the
 * port answers as, which the recorded vectors (crates/agent-plugins/tests/vectors/) hold it to:
 *
 *   //! Ported from `src/format/messages.ts` at sha256:0123456789ab, held to its vectors.
 *
 * When the TypeScript file changes (a spec revision synced, a fix), the hash no longer matches and
 * the port is stale: the check names it, and the TypeScript diff since that hash is what the port
 * has to take (E7: both move together). A stamp means the port answers as that text does: stamp a
 * port only after its vectors are recorded again from the new text and replayed green.
 *
 *   bun scripts/rust/ports.ts                 list every port and whether it is current
 *   bun scripts/rust/ports.ts --check         fail on a stale port or a source that is gone
 *   bun scripts/rust/ports.ts --stamp <rs>…   write the current hash into each port's header
 *   bun scripts/rust/ports.ts --diff <rs>     the source's diff since the revision the port
 *                                             was made from: what the port has to take
 */
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';

const root = join(import.meta.dir, '..', '..');
const crate = join(root, 'crates', 'agent-plugins');
const HEADER =
  /^\/\/! Ported from `(src\/[^`]+\.ts)` at sha256:([0-9a-f]{12}), held to its vectors\.$/u;

/** The first 12 hex digits of a source file's SHA-256: enough to tell two revisions apart. */
export function sourceHash(path: string): string {
  return createHash('sha256')
    .update(readFileSync(join(root, path)))
    .digest('hex')
    .slice(0, 12);
}

interface Port {
  readonly file: string;
  readonly source: string;
  readonly stamped: string;
}

function rustFiles(): string[] {
  return readdirSync(join(crate, 'src'), { recursive: true, encoding: 'utf8' })
    .filter((name) => name.endsWith('.rs'))
    .map((name) => join(crate, 'src', name))
    .toSorted();
}

function portOf(file: string): Port | undefined {
  const first = readFileSync(file, 'utf8').split('\n', 1)[0] ?? '';
  const match = HEADER.exec(first);
  if (match?.[1] === undefined || match[2] === undefined) return undefined;
  return { file: relative(root, file), source: match[1], stamped: match[2] };
}

/** A first line that names a source but not in the header's form. */
const malformed = (file: string): boolean => {
  const first = readFileSync(file, 'utf8').split('\n', 1)[0] ?? '';
  return (
    /^\/\/! (?:Port of|Ported from|The core's counterpart)/u.test(first) && !HEADER.test(first)
  );
};

function problems(): string[] {
  const found: string[] = [];
  for (const file of rustFiles()) {
    if (malformed(file))
      found.push(`${relative(root, file)}: a source in the first line, not a port header`);
    const port = portOf(file);
    if (port === undefined) continue;
    if (!existsSync(join(root, port.source))) {
      found.push(`${port.file}: its source ${port.source} no longer exists`);
    } else if (port.stamped !== sourceHash(port.source)) {
      found.push(`${port.file}: stale, ${port.source} changed since sha256:${port.stamped}`);
    }
  }
  return found;
}

const hashOfBytes = (bytes: Uint8Array): string =>
  createHash('sha256').update(bytes).digest('hex').slice(0, 12);

function git(args: readonly string[]): { readonly ok: boolean; readonly out: Uint8Array } {
  const done = Bun.spawnSync(['git', ...args], { cwd: root, stdout: 'pipe', stderr: 'pipe' });
  return { ok: done.exitCode === 0, out: done.stdout };
}

/** The newest commit whose copy of `source` has the hash `stamped`, if git has one. */
function commitWith(source: string, stamped: string): string | undefined {
  const commits = new TextDecoder().decode(git(['log', '--format=%H', '--', source]).out);
  for (const commit of commits.split('\n').filter((line) => line !== '')) {
    const shown = git(['show', `${commit}:${source}`]);
    if (shown.ok && hashOfBytes(shown.out) === stamped) return commit;
  }
  return undefined;
}

function diff(file: string): void {
  const port = portOf(file);
  if (port === undefined) throw new Error(`${file}: no port header`);
  if (port.stamped === sourceHash(port.source)) {
    console.log(`${port.file} is current with ${port.source}`);
    return;
  }
  const commit = commitWith(port.source, port.stamped);
  if (commit === undefined) {
    throw new Error(
      `${port.source} at sha256:${port.stamped} is in no commit: it was ported from uncommitted work`,
    );
  }
  Bun.spawnSync(['git', 'diff', commit, '--', port.source], {
    cwd: root,
    stdout: 'inherit',
    stderr: 'inherit',
  });
}

function stamp(files: readonly string[]): void {
  for (const file of files) {
    const text = readFileSync(file, 'utf8');
    const [first = '', ...rest] = text.split('\n');
    const match = HEADER.exec(first);
    if (match?.[1] === undefined) throw new Error(`${file}: the first line is no port header`);
    const line = first.replace(/at sha256:[0-9a-f]{12}/u, `at sha256:${sourceHash(match[1])}`);
    writeFileSync(file, [line, ...rest].join('\n'));
    console.log(line);
  }
}

function list(): void {
  for (const port of rustFiles().flatMap((file) => portOf(file) ?? [])) {
    const current = existsSync(join(root, port.source)) && port.stamped === sourceHash(port.source);
    console.log(`${current ? 'current' : 'STALE  '}  ${port.file}  ←  ${port.source}`);
  }
}

if (import.meta.main) {
  const [mode, ...files] = process.argv.slice(2);
  if (mode === '--stamp') stamp(files);
  else if (mode === '--diff') for (const file of files) diff(file);
  else if (mode === '--check') {
    const found = problems();
    for (const line of found) console.error(line);
    if (found.length > 0) process.exitCode = 1;
  } else list();
}
