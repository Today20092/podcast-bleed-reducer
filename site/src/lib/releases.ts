import { Marked } from 'marked';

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
  os: 'windows' | 'mac-arm' | 'mac-intel' | 'linux';
  file: string;
  url: string;
  sha256Url: string | undefined;
  sizeMb: number;
  howTo: string;
}

const PLATFORMS: Omit<Download, 'file' | 'url' | 'sha256Url' | 'sizeMb'>[] = [
  { os: 'windows', platform: 'Windows', requirement: 'Windows 11, 64-bit', howTo: 'Extract the whole ZIP, then open CleanSlate.exe. Keep the support files together.' },
  { os: 'mac-arm', platform: 'Mac, Apple silicon', requirement: 'macOS 13 or later', howTo: 'Open the DMG and drag CleanSlate.app to Applications.' },
  { os: 'mac-intel', platform: 'Mac, Intel', requirement: 'macOS 13 or later', howTo: 'Open the DMG and drag CleanSlate.app to Applications.' },
  { os: 'linux', platform: 'Linux', requirement: 'x86-64, glibc 2.35+ (Ubuntu 22.04 or newer)', howTo: 'Allow the AppImage to run as a program, then open it.' },
];

const SUFFIX: Record<Download['os'], string> = {
  windows: '-windows-x64.zip',
  'mac-arm': '-macos-arm64.dmg',
  'mac-intel': '-macos-x64.dmg',
  linux: '-linux-x64.AppImage',
};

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

function stripTitle(body: string): string {
  return body.replace(/^\s*#\s[^\n]*\n+/, '');
}

// The first plain paragraph becomes the summary; the notes start after it.
function splitSummary(body: string): { summary: string; rest: string } {
  const blocks = stripTitle(body).split(/\n\s*\n/);
  const i = blocks.findIndex((b) => {
    const t = b.trim();
    return t && !t.startsWith('#') && !t.startsWith('|') && !t.startsWith('-');
  });
  if (i < 0) return { summary: '', rest: blocks.join('\n\n') };
  // Plain text for the summary line: drop Markdown links, code ticks and emphasis.
  const summary = blocks[i]
    .trim()
    .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
    .replace(/[`*_]/g, '')
    .replace(/\s+/g, ' ');
  return { summary, rest: blocks.filter((_, j) => j !== i).join('\n\n') };
}

export function toReleases(raw: ApiRelease[]): Release[] {
  return raw
    .filter((r) => !r.draft && r.published_at)
    .sort((a, b) => Date.parse(b.published_at!) - Date.parse(a.published_at!))
    .map((r) => {
      const { summary, rest } = splitSummary((r.body ?? '').replace(/\r\n/g, '\n'));
      return {
        tag: r.tag_name,
        title: r.name?.trim() || r.tag_name,
        product: r.tag_name.startsWith('smart-gate') ? 'Smart Gate' : 'Desktop',
        channel: r.prerelease ? 'Pre-release' : 'Stable',
        date: r.published_at!,
        url: r.html_url,
        summary,
        notesHtml: markdown.parse(rest, { async: false }),
        assets: r.assets,
      };
    });
}

export function latestStableDesktop(releases: Release[]): Release | undefined {
  return releases.find((r) => r.product === 'Desktop' && r.channel === 'Stable');
}

export function downloadsFor(release: Release): Download[] {
  return PLATFORMS.flatMap((p) => {
    const asset = release.assets.find((a) => a.name.endsWith(SUFFIX[p.os]));
    if (!asset) return [];
    const sha = release.assets.find((a) => a.name === `${asset.name}.sha256`);
    return [
      {
        ...p,
        file: asset.name,
        url: asset.browser_download_url,
        sha256Url: sha?.browser_download_url,
        sizeMb: Math.round(asset.size / 1e6),
      },
    ];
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
    const res = await fetch(`https://api.github.com/repos/${repo}/releases?per_page=100`, { headers });
    if (!res.ok) throw new Error(`GitHub releases request failed: ${res.status} ${res.statusText}`);
    const releases = toReleases((await res.json()) as ApiRelease[]);
    if (releases.length === 0) throw new Error('GitHub returned no published releases');
    return releases;
  })();
  return cached;
}
