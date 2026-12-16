// Hero lanes from a real recording: 16 seconds of a three-microphone podcast and the
// CleanSlate export of it. src/data/hero-clip.json holds per-column levels; docs/website.md
// says how it and public/clip/*.m4a were made.
import clip from '@/data/hero-clip.json';

export const COLUMNS = clip.columns;
export const SECONDS = clip.seconds;

export interface Lane {
  speech: string; // SVG path data, mirrored bars around y = 50: what the export kept
  bleed: string; // what CleanSlate removed, drawn where it is louder than what was kept
  removed: string; // everything CleanSlate removed: what Removed plays
  gain: string; // polyline points, y = 6 at full volume
  reduced: [number, number][]; // column ranges turned down
}

const REDUCED_BELOW = 0.9;

function bars(amps: number[]): string {
  return amps
    .map((a, col) => (a > 0.02 ? `M${col + 0.5} ${(50 - a * 40).toFixed(1)}V${(50 + a * 40).toFixed(1)}` : ''))
    .join('');
}

// Three-column moving average, so the curve reads like the editor's fades rather than raw ratios.
const smooth = (v: number[]) => v.map((_, i) => (v[Math.max(i - 1, 0)] + v[i] + v[Math.min(i + 1, v.length - 1)]) / 3);

export function buildLanes(): Lane[] {
  return clip.lanes.map((lane) => {
    const gain = smooth(lane.gain);
    const reduced: [number, number][] = [];
    gain.forEach((g, col) => {
      const last = reduced.at(-1);
      if (g < REDUCED_BELOW) last && last[1] === col ? (last[1] = col + 1) : reduced.push([col, col + 1]);
    });
    return {
      speech: bars(lane.speech),
      bleed: bars(lane.removed.map((r, col) => (r > lane.speech[col] ? r : 0))),
      removed: bars(lane.removed),
      gain: gain.map((g, col) => `${col + 0.5},${(6 + (1 - g) * 14).toFixed(2)}`).join(' '),
      reduced,
    };
  });
}
