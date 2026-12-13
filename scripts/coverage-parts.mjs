#!/usr/bin/env node
//! Says which tests a part of CI's coverage run takes, as a nextest filterset, with the parts
//! balanced by measured test time (docs/decisions/0139, 0140). Every test is in exactly one part,
//! whatever the lists below name: the second part leaves out the first, and the last is whatever
//! the others are not. It must not know how the tests are run or how the reports are merged.
//!
//!   node scripts/coverage-parts.mjs <k>/<n>      n is 1 (the whole suite) or 3

// The first module of a test's name. A name that matches no test any more, and a new module,
// put their tests in the last part: slower, never left out. The first part is the lightest
// because its runner also runs the node tests and check-static, about 30 s.
const FIRST = ['bench', 'commands', 'keys', 'ui'];
const SECOND = ['case', 'drawn', 'world'];

// test() only: nextest refuses a binary or package predicate that matches nothing, so renaming
// a test binary would fail the run.
const named = (modules) => `test(/^(${modules.join('|')})::/)`;
const first = named(FIRST);
const second = named(SECOND);

const filtersets = {
  '1/1': 'all()',
  '1/3': first,
  '2/3': `${second} and not ${first}`,
  '3/3': `not (${first} or ${second})`,
};

const args = process.argv.slice(2);
if (args.length !== 1 || !Object.hasOwn(filtersets, args[0])) {
  console.error(`coverage-parts: expected one of ${Object.keys(filtersets).join(', ')}, got "${args.join(' ')}"`);
  process.exit(2);
}
console.log(filtersets[args[0]]);
