import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('./coverage-parts.mjs', import.meta.url));
const read = (path) => readFileSync(fileURLToPath(new URL('../' + path, import.meta.url)), 'utf8');

const run = (...args) => spawnSync(process.execPath, [script, ...args], { encoding: 'utf8' });
const filterset = (part) => {
  const result = run(part);
  assert.equal(result.status, 0, result.stderr);
  return result.stdout.trimEnd();
};

const PARTS = ['1/3', '2/3', '3/3'];
const PREDICATE = /test\(\/(.*?)\/\)/g;

// Whether a filterset selects a test, given what each test() predicate in it says of the test.
// `not`, `and` and `or` bind in nextest as `!`, `&&` and `||` do here. Anything else left in the
// expression is a predicate this cannot judge, and fails.
const selects = (expression, matches) => {
  const code = expression
    .replace(PREDICATE, (_, regex) => String(matches(regex)))
    .replaceAll('all()', 'true')
    .replace(/\bnot\b/g, '!')
    .replace(/\band\b/g, '&&')
    .replace(/\bor\b/g, '||');
  assert.match(code, /^(true|false|&&|\|\||[!() ])+$/, `cannot judge ${expression}`);
  return Function(`return ${code};`)();
};

const partsOf = (name) => PARTS.filter((part) => selects(filterset(part), (regex) => new RegExp(regex).test(name)));

test('every test is in exactly one part, whatever its predicates say of it', () => {
  const expressions = PARTS.map(filterset);
  const predicates = [...new Set(expressions.flatMap((e) => [...e.matchAll(PREDICATE)].map((m) => m[1])))];
  assert.ok(predicates.length > 0);
  for (let row = 0; row < 2 ** predicates.length; row++) {
    const matches = (regex) => Boolean(row & (1 << predicates.indexOf(regex)));
    const taken = expressions.filter((e) => selects(e, matches));
    assert.equal(taken.length, 1, `predicates ${row.toString(2)}: ${taken.length} parts`);
  }
});

test('a test goes by the first module of its name, and an unlisted one to the last part', () => {
  for (const [name, part] of [
    ['bench::a', '1/3'],
    ['commands::tests::a', '1/3'],
    ['ui::a', '1/3'],
    ['keys::a', '1/3'],
    ['world::tests::a', '2/3'],
    ['case::a', '2/3'],
    ['drawn::a', '2/3'],
    ['gallery::sheets::a', '3/3'],
    ['model::a', '3/3'],
    ['a_test_at_the_root_of_its_binary', '3/3'],
    ['a_module_nobody_has_written_yet::a', '3/3'],
    ['model::world::a', '3/3'],
    ['worlds::a', '3/3'],
  ]) {
    assert.deepEqual(partsOf(name), [part], name);
  }
});

test('one part of one is the whole suite', () => {
  assert.equal(filterset('1/1'), 'all()');
});

for (const args of [[], [''], ['3'], ['0/3'], ['4/3'], ['1/2'], ['2/1'], ['constructor'], ['1/3', '2/3']]) {
  test(`refuses ${JSON.stringify(args)} rather than print a filterset`, () => {
    const result = run(...args);
    assert.equal(result.status, 2);
    assert.equal(result.stdout, '');
    assert.match(result.stderr, /expected one of/);
  });
}

test('the coverage part runs the filterset, and CI asks only for parts there are', () => {
  const recipe = read('Makefile').split(/^coverage-part:\n/m)[1].split('\n\n')[0];
  assert.match(recipe, /filter="\$\$\(node scripts\/coverage-parts\.mjs \$\(COVERAGE_PART\)\)" && /);
  assert.match(recipe, /--filterset="\$\$filter"/);
  assert.doesNotMatch(recipe, /--partition/);

  const matrix = /part: \$\{\{ fromJSON\(github\.event_name == 'push' && '(.*?)' \|\| '(.*?)'\) \}\}/.exec(read('.github/workflows/ci.yml'));
  assert.ok(matrix, 'the matrix of full-checks');
  for (const list of matrix.slice(1)) {
    const parts = JSON.parse(list);
    assert.deepEqual(parts, parts.map((_, i) => i + 1));
    for (const k of parts) filterset(`${k}/${parts.length}`);
  }
});
