// Tests for lint-issue.mjs, the files that carry its format, and the workflow that runs it.
// Run with `node --test scripts/`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { MAX_WORDS, MERGE_LINES, SECTIONS, lintIssue } from './lint-issue.mjs';

const SCRIPT = fileURLToPath(new URL('./lint-issue.mjs', import.meta.url));
const ROOT = fileURLToPath(new URL('..', import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), 'utf8');

// Built from pieces so that the floor guard does not read a made-up fixture as a real
// machine's path or as unfinished work.
const MAC_PATH = '/Us' + 'ers/someone/notes';
const LINUX_PATH = '/ho' + 'me/someone';
const MARKERS = ['TB' + 'D', 'TO' + 'DO'];

const GOOD = {
  'What needs to happen': 'Add a flag.',
  Why: 'It is needed.',
  Where: '`src/a.rs`.',
  'Out of scope': '- Anything else.',
  Requirements: '1. It adds the flag.\n2. It documents it.',
  'Acceptance criteria': '- [ ] `make check-task` passes.',
  'Tests to write': '- The flag.',
  'Merge criteria': MERGE_LINES.join('\n'),
  'Blocked by / blocks': 'Blocked by: none. Blocks: none.',
  'If stuck': 'Stop and comment.',
};
const render = (sections, level = '##') => sections.map(([name, text]) => `${level} ${name}\n${text}\n`).join('\n');
const body = (changes = {}) => render(Object.entries({ ...GOOD, ...changes }));
const only = (input, pattern) => {
  const problems = lintIssue(input);
  assert.equal(problems.length, 1, problems.join('\n'));
  assert.match(problems[0], pattern);
};
const passes = (input) => assert.deepEqual(lintIssue(input), []);
const run = (input) => spawnSync('node', [SCRIPT], { input, encoding: 'utf8', timeout: 20_000, maxBuffer: 1 << 26 });

test('a valid body passes, with or without a draft title and labels', () => {
  passes(body());
  passes('# Add a flag\n\nLabels: `keeper`\n\n' + body());
});

test('a body as the web form posts it passes', () => {
  passes(render(Object.entries(GOOD), '###').replaceAll('\n', '\r\n'));
});

test('each missing section is reported alone', () => {
  for (const name of SECTIONS) {
    only(render(Object.entries(GOOD).filter(([n]) => n !== name)), new RegExp(`^${name}: section is missing$`));
  }
});

test('an empty section fails, and a comment or the form blank answer is empty', () => {
  for (const text of ['', '<!-- later -->', '_No response_', '<!-- a -->\n\n<!-- b -->']) {
    for (const name of SECTIONS) only(body({ [name]: text }), new RegExp(`^${name}: section is empty$`));
  }
  passes(body({ Why: '<!-- note --> Because.' }));
  passes(body({ Why: 'An unclosed <!-- is text.' }));
});

test('sections out of order fail', () => {
  const entries = Object.entries(GOOD);
  [entries[1], entries[2]] = [entries[2], entries[1]];
  only(render(entries), /^Why: out of order, it comes after Where$/);
});

test('a section given twice fails', () => {
  only(body() + '\n## If stuck\nAgain.\n', /^If stuck: section appears more than once$/);
});

test('subheadings stay in their section and fenced headings are not headings', () => {
  passes(body({ Where: '### Details\n```\n## Why\n```\n~~~~\n~~~\n## Where\n~~~~' }));
  passes(body({ Where: '```a``` at the start of a line opens no block.' }));
});

test('requirements must be numbered', () => {
  only(body({ Requirements: 'It adds the flag.' }), /^Requirements: not a numbered list$/);
  only(body({ Requirements: '1. One.\n- Two.' }), /^Requirements: line \d+ is a bullet/);
  passes(body({ Requirements: 'In short:\n1) One.\n   - a detail' }));
});

test('acceptance criteria need an open checkbox', () => {
  only(body({ 'Acceptance criteria': 'The tests pass.' }), /^Acceptance criteria: no "- \[ \]" item$/);
  only(body({ 'Acceptance criteria': '- [x] The tests pass.' }), /no "- \[ \]" item/);
});

test('each acceptance item names a command, a path, a test or CI', () => {
  for (const item of ['`ls docs`', 'a test', 'Tests pass', 'CI is green', 'the run:\n  - `make docs`']) {
    passes(body({ 'Acceptance criteria': `- [ ] ${item}` }));
  }
  for (const item of ['It works.', 'The latest build.', 'The ci is green.', '']) {
    only(body({ 'Acceptance criteria': `- [ ] \`a\`\n- [ ] ${item}` }), /^Acceptance criteria: line \d+ names no/);
  }
  only(body({ 'Acceptance criteria': '- [ ] It works.\n\nSee the `a` test.' }), /names no/);
});

test('each standard merge line is required, unaltered', () => {
  for (const line of MERGE_LINES) {
    const without = MERGE_LINES.filter((l) => l !== line);
    for (const lines of [without, [...without, line.replace('- [ ]', '- [x]')], [...without, line + ' Mostly.']]) {
      only(body({ 'Merge criteria': lines.join('\n') }), /^Merge criteria: missing or altered standard line/);
    }
  }
  passes(body({ 'Merge criteria': MERGE_LINES.map((l) => `  ${l}  `).join('\n') + '\n- [ ] One more.' }));
});

test('a Blocked by line is required', () => {
  only(body({ 'Blocked by / blocks': 'none' }), /^Blocked by \/ blocks: no "Blocked by:" line$/);
});

test('placeholders and issue numbers are both accepted', () => {
  passes(body({ 'Blocked by / blocks': 'Blocked by: {{K1}}, {{K10}}. Blocks: {{K7}}.', Why: 'See {{K2}}.' }));
  passes(body({ 'Blocked by / blocks': 'Blocked by: #1, #22. Blocks: #7.', Why: 'See #2.' }));
});

test('the word limit counts everything but the merge criteria', () => {
  const count = (text) => text.split(/\s+/).filter(Boolean).length;
  const merge = ['## Merge criteria', ...MERGE_LINES].join('\n');
  const spare = MAX_WORDS - (count(body()) - count(merge));
  const padded = (n) => body({ Why: 'w '.repeat(n) + 'It is needed.' });
  assert.equal(MAX_WORDS, 900);
  passes(padded(spare));
  only(padded(spare + 1), /^Length: 901 words outside Merge criteria, the limit is 900$/);
  passes(body({ 'Merge criteria': GOOD['Merge criteria'] + '\n' + 'w '.repeat(1000) }));
});

test('a home-directory path fails, in a code span or a fence too', () => {
  for (const text of [MAC_PATH, LINUX_PATH, `\`${MAC_PATH}\``, `\`\`\`\n${LINUX_PATH}\n\`\`\``]) {
    only(body({ Why: text }), /^Private data: a home-directory path on line \d+$/);
  }
  passes(body({ Why: "`grep -E '/Users/|/home/' docs` finds nothing." }));
  const problem = lintIssue(body({ Why: MAC_PATH }))[0];
  assert.doesNotMatch(problem, /someone/);
});

test('an email address fails, in a code span too', () => {
  for (const text of ['someone@example.com', '`a.b+c@mail.example.org`']) {
    only(body({ Why: text }), /^Private data: an email address on line \d+$/);
  }
  passes(body({ Why: '`kitten @ launch`, `@reviewer`, cargo-mutants@27.1.0.' }));
});

test('an undecided marker fails outside code and passes inside it', () => {
  for (const marker of MARKERS) {
    for (const text of [`${marker}: choose.`, `\`a\` ${marker} \`b\``, `An unmatched \` then ${marker}.`]) {
      only(body({ Why: text }), /^Unfinished: an undecided-work marker outside a code span on line \d+$/);
    }
    passes(body({ Why: `\`${marker}\`, \`\`a ${marker} \` b\`\`, \`over\n${marker} lines\`.` }));
    passes(body({ Why: `\`\`\`\n${marker}\n\`\`\`` }));
  }
});

test('many offending lines are named up to ten', () => {
  const [problem] = lintIssue(body({ Why: Array(12).fill(LINUX_PATH).join('\n') }));
  assert.match(problem, /on line (\d+, ){9}\d+ and 2 more$/);
});

test('the command exits 0 or 1 and prints one line per problem', () => {
  const good = run(body());
  assert.deepEqual([good.status, good.stdout], [0, '']);
  const bad = run(body({ Why: '', Requirements: 'none' }));
  assert.equal(bad.status, 1);
  assert.equal(bad.stdout, 'Why: section is empty\nRequirements: not a numbered list\n');
});

test('empty, binary and very large input exit 1 without crashing', () => {
  const huge = [
    '',
    Buffer.from(Array.from({ length: 4096 }, (_, i) => (i * 37) % 256)),
    'a'.repeat(1 << 20),
    'w '.repeat(1 << 19),
    '<!--'.repeat(1 << 18),
    '`a '.repeat(1 << 18),
    'a@a.'.repeat(1 << 18),
    'a@' + 'a.'.repeat(1 << 19),
    '## ' + ' '.repeat(1 << 20) + 'a',
    body({ 'Acceptance criteria': '- [ ] x\n'.repeat(1 << 17) }),
    body({ Why: 'w\n'.repeat(1 << 19) }),
  ];
  for (const input of huge) {
    const r = run(input);
    assert.equal(r.status, 1, `${r.error ?? r.stderr}`);
    assert.equal(r.stderr, '');
    assert.notEqual(r.stdout, '');
  }
});

test('the issue form has the sections as labels, in order, and the merge lines', () => {
  const form = read('.github/ISSUE_TEMPLATE/task.yml');
  const labels = [...form.matchAll(/^ +label: (.*)$/gm)].map((m) => m[1]);
  assert.deepEqual(labels, SECTIONS);
  const lines = new Set(form.split('\n').map((l) => l.trim()));
  for (const line of MERGE_LINES) assert.ok(lines.has(line), line);
});

test('the pull request template has the merge lines', () => {
  const lines = new Set(read('.github/pull_request_template.md').split('\n').map((l) => l.trim()));
  for (const line of MERGE_LINES) assert.ok(lines.has(line), line);
});

const WORKFLOW = read('.github/workflows/issue-lint.yml');

// Runs the workflow's own shell script with a `gh` that records its calls and answers a
// comment listing by applying the script's filter to `comments`.
const workflow = (issueBody, comments = []) => {
  const dir = mkdtempSync(join(tmpdir(), 'issue-lint-'));
  const script = WORKFLOW.split('run: |\n')[1].replaceAll(/^ {10}/gm, '');
  const gh = `#!/bin/sh
echo "$*" >>"$DIR/calls"
for a in "$@"; do
  case "$a" in body=@*) cp "\${a#body=@}" "$DIR/posted" ;; esac
  if [ "$last" = --jq ]; then jq -r "$a" "$DIR/comments.json"; fi
  last="$a"
done
`;
  writeFileSync(join(dir, 'gh'), gh, { mode: 0o755 });
  writeFileSync(join(dir, 'comments.json'), JSON.stringify(comments));
  writeFileSync(join(dir, 'event.json'), JSON.stringify({ issue: { body: issueBody(dir) } }));
  const r = spawnSync('bash', ['-e', '-c', script], {
    cwd: ROOT,
    encoding: 'utf8',
    env: {
      ...process.env,
      PATH: dir + delimiter + process.env.PATH,
      DIR: dir,
      RUNNER_TEMP: dir,
      GITHUB_EVENT_PATH: join(dir, 'event.json'),
      GITHUB_REPOSITORY: 'o/r',
      ISSUE: '7',
    },
  });
  const file = (name) => (existsSync(join(dir, name)) ? readFileSync(join(dir, name), 'utf8') : '');
  const result = { status: r.status, stderr: r.stderr, calls: file('calls'), posted: file('posted'), ran: existsSync(join(dir, 'ran')) };
  rmSync(dir, { recursive: true, force: true });
  return result;
};
const hostile = (dir) => `$(touch ${dir}/ran) \`touch ${dir}/ran\` "; touch ${dir}/ran; '`;
const comment = (id, login) => ({ id, user: { login }, body: '<!-- lint-issue -->\nold' });

test('the workflow labels a bad body, comments once and runs nothing from it', () => {
  const r = workflow(hostile, [comment(1, 'someone')]);
  assert.equal(r.status, 0, r.stderr);
  assert.equal(r.ran, false);
  assert.match(r.calls, /^issue edit 7 --add-label needs-spec --repo o\/r$/m);
  assert.match(r.calls, /--method POST repos\/o\/r\/issues\/7\/comments /);
  assert.doesNotMatch(r.calls, /PATCH/);
  assert.match(r.posted, /^<!-- lint-issue -->\n/);
  assert.match(r.posted, /Why: section is missing/);
  assert.doesNotMatch(r.posted, /touch/);
});

test('the workflow replaces its own earlier comment', () => {
  const r = workflow(() => '', [comment(1, 'someone'), comment(2, 'github-actions[bot]'), comment(3, 'github-actions[bot]')]);
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.calls, /--method PATCH repos\/o\/r\/issues\/comments\/2 /);
  assert.doesNotMatch(r.calls, /POST/);
});

test('the workflow only removes the label from a good body', () => {
  const r = workflow((dir) => body({ Why: '`' + hostile(dir).replaceAll('`', '') + '`' }));
  assert.equal(r.status, 0, r.stderr);
  assert.equal(r.ran, false);
  assert.equal(r.calls, 'issue edit 7 --remove-label needs-spec --repo o/r\n');
});

test('the workflow keeps the body out of its source and asks for no more than it needs', () => {
  assert.doesNotMatch(WORKFLOW, /github\.event\.issue\.(body|title)/);
  assert.match(WORKFLOW, /^permissions:\n  contents: read\n  issues: write\n\n/m);
  assert.equal(WORKFLOW.match(/permissions:/g).length, 1);
  assert.match(WORKFLOW, /types: \[opened, edited\]/);
  assert.match(WORKFLOW, /ref: \$\{\{ github\.event\.repository\.default_branch \}\}/);
  assert.match(WORKFLOW, /!contains\(github\.event\.issue\.labels\.\*\.name, 'tracking'\)/);
});
