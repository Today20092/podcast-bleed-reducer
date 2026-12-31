import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import {
  AREA_BY_STAGE,
  DUPLICATE_CRASH_LABEL,
  DUPLICATE_CRASH_MARKER,
  NEEDS_INFO_MARKER,
  PRIVACY_NOTE,
  crashSignatureFromIssue,
  planCrashDuplicate,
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
  for (const label of [
    'needs-triage',
    'needs-info',
    'ready-for-agent',
    'ready-for-human',
    'duplicate-crash',
    'wontfix',
  ]) {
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

const SIGNATURE = 'a'.repeat(64);
const OTHER_SIGNATURE = 'b'.repeat(64);
const CRASH_TAG = `[crash:${SIGNATURE}]`;

function crashBody(signature = SIGNATURE) {
  return `${body()}\n\n### Crash signature (optional)\n\n[crash:${signature}]`;
}

test('crash signature is read from title tag, body tag or the signature field', () => {
  assert.equal(planTriage({ title: `${CRASH_TAG} App closes`, body: body() }).crashSignature, SIGNATURE);
  assert.equal(planTriage({ body: `${body()}\n\n${CRASH_TAG}` }).crashSignature, SIGNATURE);
  assert.equal(planTriage({ body: crashBody() }).crashSignature, SIGNATURE);
  assert.equal(
    planTriage({
      body: `${body()}\n\n### Crash signature (optional)\n\n${SIGNATURE}`,
    }).crashSignature,
    SIGNATURE,
  );
  assert.equal(planTriage({ title: 'App closes', body: body() }).crashSignature, null);
  assert.equal(crashSignatureFromIssue({ title: CRASH_TAG.toUpperCase(), body: '' }), SIGNATURE);
  assert.equal(crashSignatureFromIssue({ title: 'x', body: '[crash:nothex]' }), null);
});

test('duplicate crash plan links the lowest open issue and never closes', () => {
  const openIssues = [
    { number: 12, title: `${CRASH_TAG} second`, body: '', state: 'open' },
    { number: 8, title: 'same crash', body: crashBody(), state: 'open' },
    { number: 3, title: 'other crash', body: crashBody(OTHER_SIGNATURE), state: 'open' },
    { number: 5, title: CRASH_TAG, body: '', state: 'open', pull_request: {} },
    { number: 2, title: CRASH_TAG, body: '', state: 'closed' },
    { number: 20, title: 'this issue', body: crashBody(), state: 'open' },
  ];
  const plan = planCrashDuplicate({
    signature: SIGNATURE,
    issueNumber: 20,
    openIssues,
    labels: [],
    comments: [],
  });
  assert.equal(plan.duplicateOf, 8);
  assert.deepEqual(plan.addLabels, [DUPLICATE_CRASH_LABEL]);
  assert.ok(plan.comment.startsWith(DUPLICATE_CRASH_MARKER));
  assert.ok(plan.comment.includes('#8'));
  assert.ok(plan.comment.includes('stays open'));
  assert.ok(!plan.comment.includes('#12'));
  assert.equal(plan.closed, undefined);

  const novel = planCrashDuplicate({
    signature: OTHER_SIGNATURE,
    issueNumber: 20,
    openIssues: [{ number: 8, title: CRASH_TAG, body: crashBody(), state: 'open' }],
  });
  assert.equal(novel.duplicateOf, null);
  assert.equal(novel.comment, null);
  assert.deepEqual(novel.addLabels, []);

  const repeated = planCrashDuplicate({
    signature: SIGNATURE,
    issueNumber: 20,
    openIssues,
    comments: [{ body: `${DUPLICATE_CRASH_MARKER}\nold duplicate comment` }],
  });
  assert.equal(repeated.duplicateOf, null);
  assert.equal(repeated.comment, null);
  assert.deepEqual(repeated.addLabels, []);
});

function mockGitHub({
  issueTitle = 'App closes',
  issueBody,
  issueLabels = [],
  comments = [],
  openIssues = [],
  searchStatus = 200,
  listStatus = 200,
}) {
  const state = {
    title: issueTitle,
    body: issueBody,
    state: 'open',
    labels: [...issueLabels],
    comments: [...comments],
    openIssues,
    calls: [],
  };
  const fetchImpl = async (url, options = {}) => {
    const method = options.method ?? 'GET';
    const parsed = new URL(url);
    const path = parsed.pathname;
    const parsedBody = options.body ? JSON.parse(options.body) : null;
    state.calls.push({ method, path, query: parsed.search, body: parsedBody });
    let result = null;
    let status = 200;

    if (method === 'GET' && path.endsWith('/search/issues')) {
      if (searchStatus >= 400) {
        status = searchStatus;
        result = { message: 'rate limited' };
      } else {
        result = { total_count: state.openIssues.length, items: state.openIssues };
      }
    } else if (method === 'GET' && path.endsWith('/issues') && !path.endsWith('/issues/7')) {
      if (listStatus >= 400) {
        status = listStatus;
        result = { message: 'server error' };
      } else {
        result = state.openIssues;
      }
    } else if (method === 'GET' && path.endsWith('/issues/7')) {
      result = {
        title: state.title,
        body: state.body,
        state: state.state,
        labels: state.labels.map((name) => ({ name })),
      };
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

test('runner links a duplicate crash once and leaves the issue open', async () => {
  const { state, fetchImpl } = mockGitHub({
    issueTitle: `${CRASH_TAG} App closes on export`,
    issueBody: crashBody(),
    openIssues: [
      { number: 4, title: 'Export crash', body: crashBody(), state: 'open' },
      { number: 2, title: 'Different crash', body: crashBody(OTHER_SIGNATURE), state: 'open' },
      { number: 7, title: `${CRASH_TAG} App closes on export`, body: crashBody(), state: 'open' },
    ],
  });
  const args = {
    token: 'test-token',
    repo: 'Today20092/podcast-bleed-reducer',
    issueNumber: 7,
    fetchImpl,
  };

  const first = await runTriage(args);
  assert.equal(first.crashSignature, SIGNATURE);
  assert.equal(first.duplicateOf, 4);
  assert.ok(state.labels.includes('area:playback'));
  assert.ok(state.labels.includes(DUPLICATE_CRASH_LABEL));
  assert.equal(state.comments.length, 1);
  assert.ok(state.comments[0].startsWith(DUPLICATE_CRASH_MARKER));
  assert.ok(state.comments[0].includes('#4'));
  assert.equal(state.state, 'open');
  const searchCall = state.calls.find((call) => call.path.endsWith('/search/issues'));
  assert.ok(searchCall, 'expected search API call');
  assert.ok(searchCall.query.includes(encodeURIComponent(`"${SIGNATURE}"`)));
  assert.ok(
    !state.calls.some((call) => call.method === 'PATCH'),
    'must not close or edit issue state',
  );

  const edit = await runTriage(args);
  assert.equal(edit.duplicateComment, null);
  assert.equal(state.comments.length, 1, 'second edit must not repeat duplicate comment');
  assert.equal(
    state.calls.filter((call) => call.method === 'POST' && call.path.endsWith('/labels')).length,
    1,
  );
  assert.equal(
    state.calls.filter((call) => call.path.endsWith('/search/issues')).length,
    1,
    'skip search once duplicate comment exists',
  );
});

test('runner falls back to listing open issues when search fails', async () => {
  const { state, fetchImpl } = mockGitHub({
    issueBody: crashBody(),
    openIssues: [
      { number: 9, title: CRASH_TAG, body: crashBody(), state: 'open' },
      { number: 3, title: CRASH_TAG, body: '', state: 'open' },
      { number: 7, title: 'this', body: crashBody(), state: 'open' },
    ],
    searchStatus: 403,
  });
  const warnings = [];
  const previousWarn = console.warn;
  console.warn = (message) => warnings.push(message);
  try {
    const plan = await runTriage({
      token: 'test-token',
      repo: 'Today20092/podcast-bleed-reducer',
      issueNumber: 7,
      fetchImpl,
    });
    assert.equal(plan.duplicateOf, 3);
    assert.ok(state.labels.includes(DUPLICATE_CRASH_LABEL));
    assert.equal(state.comments.length, 1);
    assert.ok(state.comments[0].includes('#3'));
    assert.ok(state.calls.some((call) => call.path.endsWith('/search/issues')));
    assert.ok(
      state.calls.some((call) => call.method === 'GET' && call.path.endsWith('/issues')),
      'expected open issue list fallback',
    );
    assert.ok(warnings.some((message) => message.includes('listing open issues')));
  } finally {
    console.warn = previousWarn;
  }
});

test('runner does nothing for a novel crash signature', async () => {
  const { state, fetchImpl } = mockGitHub({
    issueBody: crashBody(OTHER_SIGNATURE),
    openIssues: [{ number: 4, title: CRASH_TAG, body: crashBody(), state: 'open' }],
  });
  const plan = await runTriage({
    token: 'test-token',
    repo: 'Today20092/podcast-bleed-reducer',
    issueNumber: 7,
    fetchImpl,
  });
  assert.equal(plan.duplicateOf, null);
  assert.ok(!state.labels.includes(DUPLICATE_CRASH_LABEL));
  assert.equal(state.comments.length, 0);
});
