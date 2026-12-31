import assert from 'node:assert/strict';
import { test } from 'node:test';
import { downloadsFor, latestStableDesktop, toReleases, type ApiRelease } from './releases.ts';

const asset = (name: string) => ({ name, browser_download_url: `https://example.test/${name}`, size: 52_000_000 });
const release = (tag_name: string, published_at: string | null, extra: Partial<ApiRelease> = {}): ApiRelease => ({
  tag_name, name: null, body: null, draft: false, prerelease: false, published_at, html_url: tag_name, assets: [], ...extra,
});

const raw: ApiRelease[] = [
  release('v0.1.0-alpha.8', '2026-10-21T00:00:00Z', { prerelease: true, body: '1. Listed first.\n\nThen a paragraph.' }),
  release('v1.1.0', null, { draft: true }),
  release('podcast-v1.0.0', '2026-12-01T00:00:00Z'),
  release('smart-gate-v0.1.0', '2026-11-01T00:00:00Z', { prerelease: true, name: 'Smart Gate' }),
  release('v1.0.0', '2026-10-22T00:00:00Z', {
    name: 'CleanSlate v1.0.0',
    body: '# CleanSlate 1.0.0\r\n\r\nFirst [stable](https://x.test) `release`.\r\n\r\n## Changes\r\n\r\n- Fixed a thing. See [the guide](editor-workflow.md#export), [above](#changes) and [broken](https://).',
    assets: [
      asset('CleanSlate-1.0.0-windows-x64.zip'),
      asset('CleanSlate-1.0.0-windows-x64.zip.sha256'),
      asset('CleanSlate-1.0.0-linux-x64.AppImage'),
      asset('Other-1.0.0-macos-arm64.dmg'),
      asset('Other-1.0.0-macos-arm64.dmg.sha256'),
    ],
  }),
];

test('keeps desktop releases newest first, then Smart Gate, without drafts', () => {
  const releases = toReleases(raw);
  // The Smart Gate preview is newer than every desktop release but still sorts last.
  assert.deepEqual(releases.map((r) => r.tag), ['v1.0.0', 'v0.1.0-alpha.8', 'smart-gate-v0.1.0']);
  assert.deepEqual(releases.map((r) => r.product), ['Desktop', 'Desktop', 'Smart Gate']);
  assert.equal(releases[0].channel, 'Stable');
  assert.equal(releases[1].title, 'v0.1.0-alpha.8');
});

test('summarizes the first paragraph and keeps everything else in the notes', () => {
  const [stable, alpha] = toReleases(raw);
  assert.equal(stable.summary, 'First stable release.');
  assert.doesNotMatch(stable.notesHtml, /CleanSlate 1\.0\.0|First/);
  assert.match(stable.notesHtml, /<h4>Changes<\/h4>/);
  const docs = 'https://github.com/Today20092/podcast-bleed-reducer/blob/v1.0.0/docs/';
  assert.ok(stable.notesHtml.includes(`href="${docs}editor-workflow.md#export"`));
  assert.ok(stable.notesHtml.includes(`href="${docs}release-notes.md#changes"`));
  assert.ok(stable.notesHtml.includes('href="https://"'));
  assert.equal(alpha.summary, 'Then a paragraph.');
  assert.match(alpha.notesHtml, /<ol>\s*<li>Listed first\.<\/li>/);
});

test('lists a download only for an exact package with its checksum', () => {
  const stable = latestStableDesktop(toReleases(raw));
  assert.equal(stable?.tag, 'v1.0.0');
  const downloads = downloadsFor(toReleases(raw));
  assert.deepEqual(downloads.map((d) => d.os), ['windows']);
  assert.match(downloads[0].sha256Url, /windows-x64\.zip\.sha256$/);
});

test('a platform the newest release leaves out keeps its older package', () => {
  const pair = (name: string) => [asset(name), asset(`${name}.sha256`)];
  const downloads = downloadsFor(
    toReleases([
      release('v2.0.0', '2026-12-31T00:00:00Z', { assets: pair('CleanSlate-2.0.0-windows-x64.zip') }),
      release('v1.0.0', '2026-10-22T00:00:00Z', {
        assets: [...pair('CleanSlate-1.0.0-windows-x64.zip'), ...pair('CleanSlate-1.0.0-macos-arm64.dmg')],
      }),
    ]),
  );
  assert.deepEqual(downloads.map((d) => `${d.os} ${d.version}`), ['windows 2.0.0', 'mac-arm 1.0.0']);
});
