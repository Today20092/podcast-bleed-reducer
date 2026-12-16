// Synthetic three-microphone conversation for the hero illustration.
// Each lane has its own speech plus quieter bleed of whoever else is talking.

export const COLUMNS = 160;
const ATTENUATION = 0.14; // linear gain for reduced sections (about -17 dB)
const FADE = 4; // columns of S-shaped fade

// [start, end) in columns, per speaker; speakers 1 and 2 overlap briefly.
const TURNS: [number, number][][] = [
  [[0, 38], [122, 160]],
  [[42, 78], [104, 112]],
  [[72, 120]],
];

export interface Lane {
  speech: string; // SVG path data, mirrored bars around y = 50
  bleed: string;
  bleedProcessed: string; // bleed times the gain curve
  bleedRemoved: string; // bleed times (1 - gain): what Removed plays
  gain: string; // polyline points, y = 6 at full volume
  reduced: [number, number][]; // column ranges below full volume
}

function rng(seed: number) {
  return () => {
    seed = (seed * 1664525 + 1013904223) % 4294967296;
    return seed / 4294967296;
  };
}

function speaking(lane: number, col: number) {
  return TURNS[lane].some(([s, e]) => col >= s && col < e);
}

function envelope(lane: number): number[] {
  const rand = rng(lane * 7919 + 17);
  return Array.from({ length: COLUMNS }, (_, col) => {
    if (!speaking(lane, col)) return 0;
    // Syllable-like modulation with short pauses.
    const syllable = 0.55 + 0.45 * Math.abs(Math.sin(col * 0.9 + lane));
    return rand() < 0.08 ? 0.06 : Math.min(1, syllable * (0.55 + rand() * 0.5));
  });
}

const smooth = (t: number) => t * t * (3 - 2 * t);

function gainCurve(lane: number): number[] {
  // Distance in columns to the nearest own-speech column, then an S-shaped fade.
  return Array.from({ length: COLUMNS }, (_, col) => {
    let distance = FADE + 1;
    for (let d = 0; d <= FADE; d++) {
      if (speaking(lane, col - d) || speaking(lane, col + d)) {
        distance = d;
        break;
      }
    }
    if (distance === 0) return 1;
    if (distance > FADE) return ATTENUATION;
    return ATTENUATION + (1 - ATTENUATION) * smooth(1 - distance / (FADE + 1));
  });
}

function bars(amps: number[]): string {
  return amps
    .map((a, col) => (a > 0.01 ? `M${col + 0.5} ${(50 - a * 40).toFixed(1)}V${(50 + a * 40).toFixed(1)}` : ''))
    .join('');
}

export function buildLanes(): Lane[] {
  const envelopes = TURNS.map((_, lane) => envelope(lane));
  const noise = rng(4242);
  return TURNS.map((_, lane) => {
    const bleed = Array.from({ length: COLUMNS }, (_, col) => {
      const others = envelopes.filter((_, i) => i !== lane).map((e) => e[col]);
      return Math.max(...others) * 0.22 + noise() * 0.025;
    });
    const gain = gainCurve(lane);
    const reduced: [number, number][] = [];
    gain.forEach((g, col) => {
      const last = reduced.at(-1);
      if (g < 1) last && last[1] === col ? (last[1] = col + 1) : reduced.push([col, col + 1]);
    });
    // Bleed hidden under the lane's own speech is not drawn.
    const visible = bleed.map((b, col) => (envelopes[lane][col] > 0 ? 0 : b));
    return {
      speech: bars(envelopes[lane]),
      bleed: bars(visible),
      bleedProcessed: bars(visible.map((b, col) => b * gain[col])),
      bleedRemoved: bars(visible.map((b, col) => b * (1 - gain[col]))),
      gain: gain.map((g, col) => `${col + 0.5},${(6 + (1 - g) * 14).toFixed(2)}`).join(' '),
      reduced,
    };
  });
}
