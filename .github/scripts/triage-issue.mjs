import { pathToFileURL } from 'node:url';

export const NEEDS_INFO_MARKER = '<!-- cleanslate-triage:needs-info -->';
export const DUPLICATE_CRASH_MARKER = '<!-- cleanslate-triage:duplicate-crash -->';
export const DUPLICATE_CRASH_LABEL = 'duplicate-crash';
export const PRIVACY_NOTE =
  'The diagnostic bundle is text-only and redacted before saving; it never contains audio, project or recording names, usernames, home or project paths, or file contents. Review the preview before attaching it.';
export const SUPPORT_INTAKE_URL =
  'https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/support-intake.md';

export const AREA_BY_STAGE = {
  'Installation or startup': 'area:import-startup',
  'Import or project loading': 'area:import-startup',
  Playback: 'area:playback',
  'Speaker examples or analysis': 'area:analysis',
  'Gain curve or other UI': 'area:editing-ui',
  'Project saving': 'area:saving',
  Export: 'area:export',
  'Diagnostics, crash report or bundle': 'area:diagnostics',
  'Other or unknown': null,
};

const AREA_BY_STAGE_LOWER = new Map(
  Object.entries(AREA_BY_STAGE).map(([stage, label]) => [stage.toLowerCase(), label]),
);

const FIELD = {
  steps: 'Steps to reproduce',
  expected: 'Expected behavior',
  actual: 'Actual behavior',
  stage: 'Where does the problem occur?',
  bundle: 'Diagnostic bundle',
};

const REQUEST_TEXT = {
  steps: 'Steps to reproduce: what you did and how often it happens.',
  expected: 'Expected behavior.',
  actual: 'Actual behavior, with private details removed.',
  bundle:
    'Diagnostic bundle: attach the zip saved from Help → Report a problem → Save bundle, or say why you could not make one.',
};

function normalizeHeading(text) {
  return text.trim().replace(/\s+/g, ' ').toLowerCase();
}

export function fieldsFromBody(body) {
  const fields = new Map();
  if (typeof body !== 'string') return fields;

  let heading = null;
  let buffer = [];
  const flush = () => {
    if (heading !== null) fields.set(normalizeHeading(heading), buffer.join('\n').trim());
  };

  for (const line of body.split(/\r?\n/)) {
    const match = /^#{2,3}\s+(.*?)\s*#*\s*$/.exec(line);
    if (match) {
      flush();
      heading = match[1];
      buffer = [];
    } else if (heading !== null) {
      buffer.push(line);
    }
  }
  flush();
  return fields;
}

function field(fields, heading) {
  return fields.get(normalizeHeading(heading)) ?? '';
}

function isAnswered(value) {
  const trimmed = value.trim();
  return trimmed.length > 0 && !/^_No response_$/i.test(trimmed);
}

function hasCheckedBox(value) {
  return /^\s*[-*]\s*\[[xX]\]/m.test(value);
}

function resolveArea(stage) {
  return AREA_BY_STAGE_LOWER.get(stage.trim().replace(/\s+/g, ' ').toLowerCase()) ?? null;
}

export function hasNeedsInfoComment(comments) {
  return comments.some((comment) => {
    const body = typeof comment === 'string' ? comment : comment?.body ?? '';
    return body.includes(NEEDS_INFO_MARKER);
  });
}

export function hasDuplicateCrashComment(comments) {
  return comments.some((comment) => {
    const body = typeof comment === 'string' ? comment : comment?.body ?? '';
    return body.includes(DUPLICATE_CRASH_MARKER);
  });
}

const CRASH_TAG = /\[crash:([0-9a-f]{64})\]/i;
const RAW_SIGNATURE = /\b([0-9a-f]{64})\b/i;

function signatureFromText(text) {
  if (typeof text !== 'string') return null;
  const match = CRASH_TAG.exec(text) ?? RAW_SIGNATURE.exec(text);
  return match ? match[1].toLowerCase() : null;
}

export function crashSignatureFromIssue({ title = '', body = '' } = {}) {
  const tagged = CRASH_TAG.exec(typeof title === 'string' ? title : '');
  if (tagged) return tagged[1].toLowerCase();
  if (typeof body === 'string') {
    const bodyTag = CRASH_TAG.exec(body);
    if (bodyTag) return bodyTag[1].toLowerCase();
  }
  const fields = fieldsFromBody(body);
  const value =
    field(fields, 'Crash signature (optional)') || field(fields, 'Crash signature');
  return signatureFromText(value);
}

function buildDuplicateCrashComment(targetNumber) {
  return [
    DUPLICATE_CRASH_MARKER,
    `This crash signature already has an open report: #${targetNumber}. Please add new details there instead.`,
    '',
    'This issue stays open; the maintainer decides whether to close it as a duplicate.',
  ].join('\n');
}

export function planCrashDuplicate({
  signature,
  issueNumber,
  openIssues = [],
  labels = [],
  comments = [],
}) {
  const empty = { signature: signature ?? null, duplicateOf: null, addLabels: [], comment: null };
  if (!signature || hasDuplicateCrashComment(comments)) return empty;
  const first = openIssues
    .filter(
      (issue) =>
        Number.isInteger(issue?.number) &&
        issue.number !== issueNumber &&
        !issue.pull_request &&
        (issue.state === undefined || issue.state === 'open'),
    )
    .filter(
      (issue) =>
        crashSignatureFromIssue({ title: issue.title ?? '', body: issue.body ?? '' }) ===
        signature,
    )
    .sort((a, b) => a.number - b.number)[0];
  if (!first) return empty;
  return {
    signature,
    duplicateOf: first.number,
    addLabels: labels.includes(DUPLICATE_CRASH_LABEL) ? [] : [DUPLICATE_CRASH_LABEL],
    comment: buildDuplicateCrashComment(first.number),
  };
}

async function searchOpenIssuesForSignature({ request, repo, signature }) {
  const query = `repo:${repo} is:issue is:open in:title,body "${signature}"`;
  const items = [];
  for (let page = 1; page <= 5; page += 1) {
    const result = await request(
      'GET',
      `/search/issues?q=${encodeURIComponent(query)}&per_page=100&page=${page}`,
    );
    const batch = result?.items ?? [];
    items.push(...batch);
    if (batch.length < 100) break;
  }
  return items;
}

async function listOpenIssues({ request, repo }) {
  const items = [];
  for (let page = 1; page <= 10; page += 1) {
    const batch = await request('GET', `/repos/${repo}/issues?state=open&per_page=100&page=${page}`);
    if (!Array.isArray(batch)) break;
    items.push(...batch);
    if (batch.length < 100) break;
  }
  return items;
}

async function findOpenIssuesForSignature({ request, repo, signature, warn }) {
  try {
    return await searchOpenIssuesForSignature({ request, repo, signature });
  } catch (error) {
    warn(`Crash signature search failed; listing open issues instead: ${error.message}`);
  }
  try {
    return await listOpenIssues({ request, repo });
  } catch (error) {
    warn(`Could not list open issues for crash grouping: ${error.message}`);
    return [];
  }
}

function buildNeedsInfoComment(missing) {
  const items = missing.map((key) => `- [ ] ${REQUEST_TEXT[key]}`).join('\n');
  return [
    NEEDS_INFO_MARKER,
    'Thanks for the report. Could you edit this issue to add the missing details?',
    '',
    items,
    '',
    PRIVACY_NOTE,
    `If startup fails, see [support intake](${SUPPORT_INTAKE_URL}) for the diagnostic folder and engine CLI fallback.`,
    '',
    'This checklist is posted once; further edits will not add another comment.',
  ].join('\n');
}

export function planTriage({ title = '', body, labels = [], comments = [] }) {
  const fields = fieldsFromBody(body);
  const crashSignature = crashSignatureFromIssue({ title, body });
  const isBugReport = [
    FIELD.steps,
    FIELD.expected,
    FIELD.actual,
    FIELD.stage,
    FIELD.bundle,
  ].some((heading) => fields.has(normalizeHeading(heading)));

  if (!isBugReport) {
    return {
      isBugReport: false,
      missing: [],
      areaLabel: null,
      addLabels: [],
      removeLabels: [],
      comment: null,
      crashSignature,
    };
  }

  const missing = [];
  if (!isAnswered(field(fields, FIELD.steps))) missing.push('steps');
  if (!isAnswered(field(fields, FIELD.expected))) missing.push('expected');
  if (!isAnswered(field(fields, FIELD.actual))) missing.push('actual');
  if (!hasCheckedBox(field(fields, FIELD.bundle))) missing.push('bundle');

  const areaLabel = resolveArea(field(fields, FIELD.stage));
  const current = new Set(labels);
  const add = new Set();
  const remove = new Set();

  if (areaLabel) {
    if (!current.has(areaLabel)) add.add(areaLabel);
    for (const label of labels) {
      if (label.startsWith('area:') && label !== areaLabel) remove.add(label);
    }
  }

  if (missing.length > 0) {
    if (!current.has('needs-info')) add.add('needs-info');
  } else if (current.has('needs-info')) {
    remove.add('needs-info');
  }

  const comment =
    missing.length > 0 && !hasNeedsInfoComment(comments)
      ? buildNeedsInfoComment(missing)
      : null;

  return {
    isBugReport: true,
    missing,
    areaLabel,
    addLabels: [...add].filter((label) => !remove.has(label)),
    removeLabels: [...remove],
    comment,
    crashSignature,
  };
}

export async function runTriage({
  token,
  repo,
  issueNumber,
  apiUrl = process.env.GITHUB_API_URL || 'https://api.github.com',
  fetchImpl = fetch,
}) {
  if (!token) throw new Error('GITHUB_TOKEN is required');
  if (!repo || !/^[^/]+\/[^/]+$/.test(repo)) throw new Error('GITHUB_REPOSITORY must be owner/name');
  if (!Number.isInteger(issueNumber) || issueNumber <= 0) throw new Error('ISSUE_NUMBER must be a positive integer');

  const headers = {
    Authorization: `Bearer ${token}`,
    Accept: 'application/vnd.github+json',
    'X-GitHub-Api-Version': '2022-11-28',
    'Content-Type': 'application/json',
    'User-Agent': 'cleanslate-issue-triage',
  };

  const request = async (method, path, body) => {
    const response = await fetchImpl(`${apiUrl}${path}`, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    if (!response.ok) {
      throw new Error(`${method} ${path} failed: ${response.status} ${await response.text()}`);
    }
    if (response.status === 204) return null;
    const text = await response.text();
    return text ? JSON.parse(text) : null;
  };

  const issue = await request('GET', `/repos/${repo}/issues/${issueNumber}`);
  const comments = [];
  for (let page = 1; ; page += 1) {
    const batch = await request(
      'GET',
      `/repos/${repo}/issues/${issueNumber}/comments?per_page=100&page=${page}`,
    );
    comments.push(...batch);
    if (batch.length < 100) break;
  }

  const labels = (issue.labels ?? []).map((label) =>
    typeof label === 'string' ? label : label.name,
  );
  const plan = planTriage({ title: issue.title ?? '', body: issue.body ?? '', labels, comments });

  let duplicate = {
    signature: plan.crashSignature,
    duplicateOf: null,
    addLabels: [],
    comment: null,
  };
  if (plan.crashSignature && issue.state !== 'closed' && !hasDuplicateCrashComment(comments)) {
    const openIssues = await findOpenIssuesForSignature({
      request,
      repo,
      signature: plan.crashSignature,
      warn: (message) => console.warn(message),
    });
    duplicate = planCrashDuplicate({
      signature: plan.crashSignature,
      issueNumber,
      openIssues,
      labels,
      comments,
    });
  }

  const addLabels = [...new Set([...plan.addLabels, ...duplicate.addLabels])].filter(
    (label) => !plan.removeLabels.includes(label),
  );
  if (addLabels.length > 0) {
    await request('POST', `/repos/${repo}/issues/${issueNumber}/labels`, {
      labels: addLabels,
    });
  }
  for (const label of plan.removeLabels) {
    await request(
      'DELETE',
      `/repos/${repo}/issues/${issueNumber}/labels/${encodeURIComponent(label)}`,
    );
  }
  if (plan.comment) {
    await request('POST', `/repos/${repo}/issues/${issueNumber}/comments`, {
      body: plan.comment,
    });
  }
  if (duplicate.comment) {
    await request('POST', `/repos/${repo}/issues/${issueNumber}/comments`, {
      body: duplicate.comment,
    });
  }

  console.log(
    JSON.stringify({
      issue: issueNumber,
      areaLabel: plan.areaLabel,
      missing: plan.missing,
      addLabels,
      removeLabels: plan.removeLabels,
      commented: Boolean(plan.comment || duplicate.comment),
      crashSignature: plan.crashSignature,
      duplicateOf: duplicate.duplicateOf,
    }),
  );
  return { ...plan, addLabels, duplicateOf: duplicate.duplicateOf, duplicateComment: duplicate.comment };
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  runTriage({
    token: process.env.GITHUB_TOKEN,
    repo: process.env.GITHUB_REPOSITORY,
    issueNumber: Number(process.env.ISSUE_NUMBER),
  }).catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
