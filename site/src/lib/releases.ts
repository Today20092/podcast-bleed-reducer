import { Marked } from 'marked';
import { site } from '../data/site.ts';

// The subset of the GitHub Releases API response the site uses.
export interface ApiRelease {
  tag_name: string;
  name: string | null;
  body: string | null;
  draft: boolean;
  prerelease: boolean;
  published_at: string | null;
  html_url: string;
  assets: { name: string; browser_download_url: string; size: number }[];
}

export interface Release {
  tag: string;
  title: string;
  product: 'Desktop' | 'Smart Gate';
  channel: 'Stable' | 'Pre-release';
  date: string;
  url: string;
  summary: string;
  notesHtml: string;
  assets: ApiRelease['assets'];
}

export interface Download {
  platform: string;
  requirement: string;
  os: 'windows' | 'mac-arm' | 'linux';
  version: string;
  file: string;
  url: string;
  sha256Url: string;
  sizeMb: number;
  howTo: string;
  blocked: string; // what to do when the OS refuses to open an unsigned build
}

const PLATFORMS: Omit<Download, 'version' | 'file' | 'url' | 'sha256Url' | 'sizeMb'>[] = [
  { os: 'windows', platform: 'Windows', requirement: 'Windows 11, 64-bit', howTo: 'Unzip all files, then open CleanSlate.exe.', blocked: 'On “Windows protected your PC”, choose More info, then Run anyway.' },
  { os: 'mac-arm', platform: 'Mac, Apple silicon', requirement: 'macOS 13 or later', howTo: 'Drag CleanSlate.app to Applications.', blocked: 'Right-click CleanSlate.app and choose Open.' },
  { os: 'linux', platform: 'Linux', requirement: 'x86-64, glibc 2.39+ (Ubuntu 24.04+)', howTo: 'Make the AppImage executable, then open it.', blocked: 'Run it with --appimage-extract-and-run.' },
];

const SUFFIX: Record<Download['os'], string> = {
  windows: 'windows-x64.zip',
  'mac-arm': 'macos-arm64.dmg',
  linux: 'linux-x64.AppImage',
};

// Same tag rules as scripts/update-downloads.ps1; other tags are not shown.
const DESKTOP_TAG = /^v\d+\.\d+\.\d+(?:-[0-9A-Za-z]+(?:\.[0-9A-Za-z]+)*)?$/;
const SMART_GATE_TAG = /^smart-gate-v\d/;

// Release bodies start with their own "# CleanSlate x.y.z" title, and their
// headings start at h1/h2: shift them below the page's h3 release titles.
const markdown = new Marked({
  renderer: {
    heading({ tokens, depth }) {
      const level = Math.min(depth + 2, 6);
      return `<h${level}>${this.parser.parseInline(tokens)}</h${level}>\n`;
    },
  },
});

// The first top-level paragraph becomes the summary; the notes are the rest.
// Relative links are written from docs/release-notes.md, so they resolve there.
function render(body: string, tag: string): { summary: string; notesHtml: string } {
  const tokens = markdown.lexer(body.replace(/\r\n/g, '\n').replace(/^\s*#\s[^\n]*\n+/, ''));
  const i = tokens.findIndex((t) => t.type === 'paragraph');
  let summary = '';
  if (i >= 0) {
    // Plain text: drop Markdown links, code ticks and emphasis.
    summary = tokens[i].raw
      .trim()
      .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
      .replace(/[`*_]/g, '')
      .replace(/\s+/g, ' ');
    tokens.splice(i, 1);
  }
  // Resolving against the file itself also sends bare #fragments to it.
  const base = `${site.repoUrl}/blob/${tag}/docs/release-notes.md`;
  markdown.walkTokens(tokens, (t) => {
    if (t.type !== 'link' && t.type !== 'image') return;
    if (!URL.canParse(t.href, base)) return; // leave a malformed link as written rather than fail the build
    const url = new URL(t.href, base);
    if (t.type === 'image' && url.href.startsWith(`${site.repoUrl}/blob/`)) url.searchParams.set('raw', '1');
    t.href = url.href;
  });
  return { summary, notesHtml: markdown.parser(tokens) };
}

export function toReleases(raw: ApiRelease[]): Release[] {
  return raw
    .filter((r) => !r.draft && r.published_at && (DESKTOP_TAG.test(r.tag_name) || SMART_GATE_TAG.test(r.tag_name)))
    // Desktop releases first, then the paused Smart Gate previews; each newest first.
    .sort(
      (a, b) =>
        Number(SMART_GATE_TAG.test(a.tag_name)) - Number(SMART_GATE_TAG.test(b.tag_name)) ||
        Date.parse(b.published_at!) - Date.parse(a.published_at!),
    )
    .map((r) => ({
      tag: r.tag_name,
      title: r.name?.trim() || r.tag_name,
      product: DESKTOP_TAG.test(r.tag_name) ? 'Desktop' : 'Smart Gate',
      channel: r.prerelease ? 'Pre-release' : 'Stable',
      date: r.published_at!,
      url: r.html_url,
      ...render(r.body ?? '', r.tag_name),
      assets: r.assets,
    }));
}

export function latestStableDesktop(releases: Release[]): Release | undefined {
  return releases.find((r) => r.product === 'Desktop' && r.channel === 'Stable');
}

// Each platform's newest stable package. One counts only when its checksum is published too.
export function downloadsFor(releases: Release[]): Download[] {
  const stable = releases.filter((r) => r.product === 'Desktop' && r.channel === 'Stable');
  return PLATFORMS.flatMap((p) => {
    for (const release of stable) {
      const version = release.tag.slice(1);
      const name = `CleanSlate-${version}-${SUFFIX[p.os]}`;
      const asset = release.assets.find((a) => a.name === name);
      const sha = release.assets.find((a) => a.name === `${name}.sha256`);
      if (!asset || !sha) continue;
      return [
        {
          ...p,
          version,
          file: asset.name,
          url: asset.browser_download_url,
          sha256Url: sha.browser_download_url,
          sizeMb: Math.round(asset.size / 1e6),
        },
      ];
    }
    return [];
  });
}

let cached: Promise<Release[]> | undefined;

// Fetched once per build. A failed fetch fails the build rather than shipping
// an empty release list.
export function loadReleases(repo: string): Promise<Release[]> {
  cached ??= (async () => {
    const headers: Record<string, string> = { Accept: 'application/vnd.github+json' };
    const token = process.env.GITHUB_TOKEN;
    if (token) headers.Authorization = `Bearer ${token}`;
    const raw: ApiRelease[] = [];
    for (let page = 1; ; page++) {
      const res = await fetch(`https://api.github.com/repos/${repo}/releases?per_page=100&page=${page}`, { headers });
      if (!res.ok) throw new Error(`GitHub releases request failed: ${res.status} ${res.statusText}`);
      const batch = (await res.json()) as ApiRelease[];
      raw.push(...batch);
      if (batch.length < 100) break;
    }
    return toReleases(raw);
  })();
  return cached;
}
