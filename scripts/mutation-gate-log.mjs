// mutation-gate-log.mjs: what the output of a test run says: which test failed or passed, and
// which test caught each mutant, read from cargo-mutants' log of it. It runs nothing and writes no
// file, and must not know about shard records, scores or how the tests were started.

import { readFileSync } from 'node:fs';
import { join } from 'node:path';

// The colour codes in the output of cargo, to strip before reading it.
export const ANSI = /\x1b\[[0-9;]*m/g;
// The status line of a failed test, as nextest prints it and then as cargo test does.
const FAILING_TEST = [
  /^ +(?:FAIL(?: \+ LEAK)?|LEAK-FAIL|TIMEOUT|ABORT|SIG[A-Z0-9]+) +\[ *[\d.]+s\] +(?:\( *\d+\/\d+\) +)?(\S+) +(\S+)$/m,
  /^test (.+) \.\.\. FAILED$/m,
];
// The status line of each test nextest saw pass: its binary and its name.
export const PASSED_TEST = /^ +(?:PASS|LEAK) +\[ *[\d.]+s\] +(?:\( *\d+\/\d+\) +)?(\S+) +(\S+)$/gm;
// The first failed test the output of a test run names; cargo test names no binary.
export const failedTest = (output) => {
  const [nextest, plain] = FAILING_TEST;
  const found = nextest.exec(output);
  if (found) return { binary: found[1], name: found[2] };
  const named = plain.exec(output);
  return named ? { name: named[1] } : null;
};
// A test as the gate prints it: its binary, where one is known, and its name.
export const shown = ({ binary, name }) => (binary ? `${binary} ${name}` : name);

// cargo-mutants keeps each mutant's output in a log of its own, which CI neither prints nor
// uploads, so the test that caught it is read from there: the `test`, or `why` none can be named.
const catchingTest = (logPath) => {
  let log;
  try {
    log = readFileSync(join('target/mutants.out', logPath), 'utf8').replace(ANSI, '');
  } catch {
    return { why: 'no log to read' };
  }
  // The mutant's diff and its build come before the first result line, and the diff is source code
  // that may quote a status line.
  const built = /^\*\*\* result: .*$/m.exec(log);
  const test = built ? failedTest(log.slice(built.index + built[0].length)) : null;
  return test ? { test } : { why: 'no failing test named in its log' };
};
// Only a report: nothing found or missing here changes a count or the verdict. No more lines than
// CATCHERS_SHOWN, which is above PER_SHARD, so the shards of a change of up to about 1,440 mutants
// name every catch.
const CATCHERS_SHOWN = 40;
export const reportCatchers = (mutants) => {
  if (!Array.isArray(mutants)) return;
  const all = mutants.filter((m) => m?.summary === 'CaughtMutant');
  for (const m of all.slice(0, CATCHERS_SHOWN)) {
    const { test, why } = catchingTest(m.log_path);
    console.log(`CAUGHT BY ${test ? shown(test) : `(${why})`}: ${m.scenario?.Mutant?.name ?? '(unnamed mutant)'}`);
  }
  if (all.length > CATCHERS_SHOWN) console.log(`mutation-gate: ${all.length - CATCHERS_SHOWN} more caught mutants are not listed`);
};

// The names a nextest filterset holds without quoting.
const BINARY_ID = /^[\w./:-]+$/;
const TEST_NAME = /^[\w:]+$/;
// The tests that caught a mutant of this run, by package, or `unknown`: why they cannot all be
// named. A mutant whose whole run timed out has none: its log names whichever tests were running
// when the run was killed.
export const caughtBy = ({ outcomes, caught, timeout }) => {
  const counted = Array.isArray(outcomes) ? outcomes.filter((m) => ['CaughtMutant', 'Timeout'].includes(m?.summary)) : [];
  if (counted.length !== caught + timeout) return { unknown: `the report describes ${counted.length} of the ${caught + timeout} mutants counted as caught` };
  const stopped = counted.find((m) => m.summary === 'Timeout');
  if (stopped) return { unknown: `the whole run of ${stopped.scenario?.Mutant?.name ?? 'a mutant'} timed out` };
  const tests = new Map();
  for (const m of counted) {
    const { test } = catchingTest(m.log_path);
    if (!BINARY_ID.test(test?.binary ?? '') || !TEST_NAME.test(test.name)) {
      return { unknown: `no test can be named for ${m.scenario?.Mutant?.name ?? 'a caught mutant'}` };
    }
    const name = test.binary.split('::')[0];
    if (!tests.has(name)) tests.set(name, new Map());
    tests.get(name).set(shown(test), test);
  }
  return { tests };
};
