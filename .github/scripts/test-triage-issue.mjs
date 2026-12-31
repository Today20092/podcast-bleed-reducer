import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import {
  AREA_BY_STAGE,
  NEEDS_INFO_MARKER,
  PRIVACY_NOTE,
  planTriage,
  runTriage,
} from './triage-issue.mjs';

const template = readFileSync(new URL('../ISSUE_TEMPLATE/bug-report.yml', import.meta.url), 'utf8');
const labels = JSON.parse(readFileSync(new URL('../labels.json', import.meta.url), 'utf8')).map(
  (label) => label.name,
);

function body({
  steps = 'Open the app.',
  expected = 'It starts.',
  actual = 'It closes.',
  stage = 'Playback',
  bundle = '- [x] I attached the diagnostic bundle zip.',
} = {}) {
  return [
    '### Steps to reproduce',
    '',
    steps,
    '',
    '### Expected behavior',
    '',
    expected,
    '',
    '### Actual behavior',
    '',
    actual,
    '',
    '### Where does the problem occur?',
    '',
    stage,
    '',
    '### Diagnostic bundle',
    '',
    bundle,
  ].join('\n');
}

test('form keeps reproduction fields first and documents labels', () => {
  const steps = template.indexOf('id: steps');
  const expected = template.indexOf('id: expected');
  const actual = template.indexOf('id: actual');
  const bundle = template.indexOf('id: bundle');
  const signature = template.indexOf('id: crash_signature');
  assert.ok(steps > 0 && steps < expected && expected < actual && actual < bundle);
  assert.ok(bundle < signature);
  for (const id of ['steps', 'expected', 'actual']) {
    assert.match(template, new RegExp(`id: ${id}[\\s\\S]*?required: true`));
  }
  assert.match(template, /docs\/support-intake\.md/);
  assert.match(template, /text-only and redacted/);
  for (const stage of Object.keys(AREA_BY_STAGE)) {
    assert.ok(template.includes(`- ${stage}`), `form is missing stage ${stage}`);
  }
  for (const label of new Set(Object.values(AREA_BY_STAGE).filter(Boolean))) {
    assert.ok(labels.includes(label), `labels.json is missing ${label}`);
  }
  for (const label of ['needs-triage', 'needs-info', 'ready-for-agent', 'ready-for-human', 'wontfix']) {
    assert.ok(labels.includes(label), `labels.json is missing triage label ${label}`);
  }
});

test('complete bug report gets its area label and no needs-info', () => {
  const plan = planTriage({ body: body(), labels: [] });
  assert.equal(plan.isBugReport, true);
  assert.deepEqual(plan.missing, []);
  assert.equal(plan.areaLabel, 'area:playback');
  assert.deepEqual(plan.addLabels, ['area:playback']);
  assert.deepEqual(plan.removeLabels, []);
  assert.equal(plan.comment, null);
});

test('each stage maps to the expected area label', () => {
  for (const [stage, expected] of Object.entries(AREA_BY_STAGE)) {
    const plan = planTriage({ body: body({ stage }), labels: [] });
    assert.equal(plan.areaLabel, expected, stage);
  }
});

test('changed stage replaces the old area label', () => {
  const plan = planTriage({
    body: body({ stage: 'Export' }),
    labels: ['area:playback'],
  });
  assert.deepEqual(plan.addLabels, ['area:export']);
  assert.deepEqual(plan.removeLabels, ['area:playback']);
});

test('missing fields and bundle confirmation add needs-info and one comment', () => {
  const plan = planTriage({
    body: body({ steps: '_No response_', bundle: '- [ ] I attached the diagnostic bundle zip.' }),
    labels: [],
  });
  assert.deepEqual(plan.missing, ['steps', 'bundle']);
  assert.deepEqual(plan.addLabels, ['area:playback', 'needs-info']);
  assert.ok(plan.comment.startsWith(NEEDS_INFO_MARKER));
  assert.ok(plan.comment.includes(PRIVACY_NOTE));
  assert.ok(plan.comment.includes('docs/support-intake.md'));
  assert.ok(plan.comment.includes('Steps to reproduce'));
  assert.ok(!plan.comment.includes('Expected behavior'));
});

test('existing needs-info comment is not repeated on later edits', () => {
  const plan = planTriage({
    body: body({ expected: '' }),
    labels: ['area:playback', 'needs-info'],
    comments: [{ body: `${NEEDS_INFO_MARKER}\nold checklist` }],
  });
  assert.deepEqual(plan.missing, ['expected']);
  assert.deepEqual(plan.addLabels, []);
  assert.deepEqual(plan.removeLabels, []);
  assert.equal(plan.comment, null);
});

test('filled bug report removes needs-info', () => {
  const plan = planTriage({
    body: body(),
    labels: ['area:playback', 'needs-info'],
    comments: [{ body: `${NEEDS_INFO_MARKER}\nold checklist` }],
  });
  assert.deepEqual(plan.addLabels, []);
  assert.deepEqual(plan.removeLabels, ['needs-info']);
  assert.equal(plan.comment, null);
});

test('blank issues and other templates are left alone', () => {
  for (const other of ['', '### What were you trying to do?\n\nEdit audio.', 'plain text']) {
    const plan = planTriage({ body: other, labels: [] });
    assert.equal(plan.isBugReport, false);
    assert.deepEqual(plan.addLabels, []);
    assert.deepEqual(plan.removeLabels, []);
    assert.equal(plan.comment, null);
  }
});

function mockGitHub({ issueBody, issueLabels = [], comments = [] }) {
  const state = {
    body: issueBody,
    labels: [...issueLabels],
    comments: [...comments],
    calls: [],
  };
  const fetchImpl = async (url, options = {}) => {
    const method = options.method ?? 'GET';
    const path = new URL(url).pathname;
    const parsedBody = options.body ? JSON.parse(options.body) : null;
    state.calls.push({ method, path, body: parsedBody });
    let result = null;
    let status = 200;

    if (method === 'GET' && path.endsWith('/issues/7')) {
      result = { body: state.body, labels: state.labels.map((name) => ({ name })) };
    } else if (method === 'GET' && path.endsWith('/issues/7/comments')) {
      result = state.comments.map((comment) => ({ body: comment }));
    } else if (method === 'POST' && path.endsWith('/issues/7/labels')) {
      for (const name of parsedBody.labels) {
        if (!state.labels.includes(name)) state.labels.push(name);
      }
      result = state.labels.map((name) => ({ name }));
    } else if (method === 'DELETE' && path.includes('/labels/')) {
      const name = decodeURIComponent(path.split('/labels/')[1]);
      state.labels = state.labels.filter((label) => label !== name);
      result = state.labels.map((label) => ({ name: label }));
    } else if (method === 'POST' && path.endsWith('/issues/7/comments')) {
      state.comments.push(parsedBody.body);
      result = { id: state.comments.length };
      status = 201;
    } else {
      throw new Error(`unexpected ${method} ${path}`);
    }

    return {
      ok: status < 400,
      status,
      json: async () => result,
      text: async () => (result === null ? '' : JSON.stringify(result)),
    };
  };
  return { state, fetchImpl };
}

test('runner labels, comments once, and clears needs-info after edit', async () => {
  const { state, fetchImpl } = mockGitHub({
    issueBody: body({ bundle: '- [ ] I attached the diagnostic bundle zip.' }),
  });
  const args = {
    token: 'test-token',
    repo: 'Today20092/podcast-bleed-reducer',
    issueNumber: 7,
    fetchImpl,
  };

  await runTriage(args);
  assert.deepEqual(state.labels, ['area:playback', 'needs-info']);
  assert.equal(state.comments.length, 1);

  await runTriage(args);
  assert.equal(state.comments.length, 1, 'second edit must not repeat the comment');

  state.body = body();
  await runTriage(args);
  assert.deepEqual(state.labels, ['area:playback']);
  assert.equal(state.comments.length, 1);
  assert.equal(
    state.calls.filter((call) => call.method === 'POST' && call.path.endsWith('/comments')).length,
    1,
  );
});
