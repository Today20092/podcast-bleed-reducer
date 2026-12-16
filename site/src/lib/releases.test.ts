import assert from 'node:assert/strict';
import { test } from 'node:test';
import { downloadsFor, latestStableDesktop, toReleases, type ApiRelease } from './releases.ts';

const asset = (name: string) => ({ name, browser_download_url: `https://example.test/${name}`, size: 52_000_000 });

const raw: ApiRelease[] = [
  { tag_name: 'v1.1.0', name: 'Draft', body: '', draft: true, prerelease: false, published_at: null, html_url: '', assets: [] },
  {
    tag_name: 'smart-gate-v0.1.0', name: 'Smart Gate', body: 'Gate.', draft: false, prerelease: true,
    published_at: '2026-11-01T00:00:00Z', html_url: 'g', assets: [],
  },
  {
    tag_name: 'v1.0.0', name: 'CleanSlate v1.0.0', draft: false, prerelease: false, published_at: '2026-10-22T00:00:00Z', html_url: 'r',
    body: '# CleanSlate 1.0.0\r\n\r\nFirst [stable](https://x.test) `release`.\r\n\r\n## Changes\r\n\r\n- Fixed a thing.',
    assets: [asset('CleanSlate-1.0.0-windows-x64.zip'), asset('CleanSlate-1.0.0-windows-x64.zip.sha256'), asset('CleanSlate-1.0.0-linux-x64.AppImage')],
  },
  { tag_name: 'v0.1.0-alpha.8', name: null, body: null, draft: false, prerelease: true, published_at: '2026-10-21T00:00:00Z', html_url: 'a', assets: [] },
];

test('drops drafts, sorts newest first and classifies product and channel', () => {
  const releases = toReleases(raw);
  assert.deepEqual(releases.map((r) => r.tag), ['smart-gate-v0.1.0', 'v1.0.0', 'v0.1.0-alpha.8']);
  assert.equal(releases[0].product, 'Smart Gate');
  assert.equal(releases[1].channel, 'Stable');
  assert.equal(releases[2].title, 'v0.1.0-alpha.8');
});

test('strips the body title, demotes headings and summarizes the first paragraph', () => {
  const [, stable] = toReleases(raw);
  assert.equal(stable.summary, 'First stable release.');
  assert.doesNotMatch(stable.notesHtml, /CleanSlate 1\.0\.0|First/);
  assert.match(stable.notesHtml, /<h4>Changes<\/h4>/);
});

test('picks the latest stable desktop release and maps its downloads', () => {
  const stable = latestStableDesktop(toReleases(raw));
  assert.equal(stable?.tag, 'v1.0.0');
  const downloads = downloadsFor(stable!);
  assert.deepEqual(downloads.map((d) => d.os), ['windows', 'linux']);
  assert.match(downloads[0].sha256Url!, /windows-x64\.zip\.sha256$/);
  assert.equal(downloads[1].sha256Url, undefined);
});
