/**
 * Rule S1: no source file exceeds 300 lines. A long file is split by responsibility, never moved
 * into an ignored or generated folder. A TypeScript or JavaScript file counts every line; a Rust
 * file counts its working code (docs/RUST.md, RS5): blank lines, comments and an inline
 * `#[cfg(test)]` module are left out, so documentation and tests never push code apart.
 */
import { join } from 'node:path';
import { ROOT } from './docs/location.ts';
import { finish, repositoryFiles } from './lib/files.ts';

const MAX_LINES = 300;

/** The lines of a Rust file that are code: not blank, not a comment, not in a test module. */
function rustCodeLines(text: string): number {
  const lines = text.split('\n');
  let count = 0;
  let inTests = false;
  for (const [index, line] of lines.entries()) {
    const trimmed = line.trim();
    if (inTests) {
      inTests = line !== '}';
      continue;
    }
    if (trimmed === '#[cfg(test)]' && /^mod \w+ \{$/.test(lines[index + 1] ?? '')) {
      inTests = true;
      continue;
    }
    if (trimmed !== '' && !trimmed.startsWith('//')) count += 1;
  }
  return count;
}

function lineCount(path: string, text: string): number {
  return path.endsWith('.rs') ? rustCodeLines(text) : text.split('\n').length;
}

const files = repositoryFiles().filter((path) => /\.(ts|js|rs)$/.test(path));
const problems: string[] = [];
for (const path of files) {
  const file = Bun.file(join(ROOT, path));
  if (!(await file.exists())) continue;
  const lines = lineCount(path, await file.text());
  if (lines > MAX_LINES) problems.push(`${path}: ${lines} lines (max ${MAX_LINES})`);
}
finish('S1 file budget', problems, `${files.length} files within ${MAX_LINES} lines`);
