const toLinear = (encoded: number): number => {
  const c = encoded / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
};

const labF = (t: number): number =>
  t > 216 / 24389 ? Math.cbrt(t) : ((24389 / 27) * t + 16) / 116;

function srgbToLab(r: number, g: number, b: number): [number, number, number] {
  const [lr, lg, lb] = [toLinear(r), toLinear(g), toLinear(b)];
  const x = labF((0.4124564 * lr + 0.3575761 * lg + 0.1804375 * lb) / 0.95047);
  const y = labF(0.2126729 * lr + 0.7151522 * lg + 0.072175 * lb);
  const z = labF((0.0193339 * lr + 0.119192 * lg + 0.9503041 * lb) / 1.08883);
  return [116 * y - 16, 500 * (x - y), 200 * (y - z)];
}

const degrees = (radians: number): number => (radians * 180) / Math.PI;
const radians = (deg: number): number => (deg * Math.PI) / 180;
const hueDegrees = (b: number, a: number): number =>
  a === 0 && b === 0 ? 0 : (degrees(Math.atan2(b, a)) + 360) % 360;

/** Sharma, Wu and Dalal's CIEDE2000, with kL = kC = kH = 1. */
function deltaE2000(
  [l1, a1, b1]: [number, number, number],
  [l2, a2, b2]: [number, number, number],
): number {
  const meanC = (Math.hypot(a1, b1) + Math.hypot(a2, b2)) / 2;
  const g = 0.5 * (1 - Math.sqrt(meanC ** 7 / (meanC ** 7 + 25 ** 7)));
  const [ap1, ap2] = [(1 + g) * a1, (1 + g) * a2];
  const [cp1, cp2] = [Math.hypot(ap1, b1), Math.hypot(ap2, b2)];
  const [hp1, hp2] = [hueDegrees(b1, ap1), hueDegrees(b2, ap2)];
  const hueGap = hp2 - hp1;
  const dhp =
    cp1 * cp2 === 0
      ? 0
      : Math.abs(hueGap) <= 180
        ? hueGap
        : hueGap > 180
          ? hueGap - 360
          : hueGap + 360;
  const dH = 2 * Math.sqrt(cp1 * cp2) * Math.sin(radians(dhp / 2));
  const meanL = (l1 + l2) / 2;
  const meanCp = (cp1 + cp2) / 2;
  const hueSum = hp1 + hp2;
  const meanH =
    cp1 * cp2 === 0
      ? hueSum
      : Math.abs(hp1 - hp2) <= 180
        ? hueSum / 2
        : hueSum < 360
          ? (hueSum + 360) / 2
          : (hueSum - 360) / 2;
  const t =
    1 -
    0.17 * Math.cos(radians(meanH - 30)) +
    0.24 * Math.cos(radians(2 * meanH)) +
    0.32 * Math.cos(radians(3 * meanH + 6)) -
    0.2 * Math.cos(radians(4 * meanH - 63));
  const sL = 1 + (0.015 * (meanL - 50) ** 2) / Math.sqrt(20 + (meanL - 50) ** 2);
  const sC = 1 + 0.045 * meanCp;
  const sH = 1 + 0.015 * meanCp * t;
  const rT =
    -2 *
    Math.sqrt(meanCp ** 7 / (meanCp ** 7 + 25 ** 7)) *
    Math.sin(radians(60 * Math.exp(-(((meanH - 275) / 25) ** 2))));
  const [tl, tc, th] = [(l2 - l1) / sL, (cp2 - cp1) / sC, dH / sH];
  return Math.sqrt(tl ** 2 + tc ** 2 + th ** 2 + rT * tc * th);
}

/** Per-pixel CIEDE2000 between two equally sized sRGB buffers, as mean and 95th percentile. */
export function deltaE2000Stats(
  a: Uint8Array,
  b: Uint8Array,
  channels: number,
): { mean: number; p95: number } {
  if (a.length !== b.length) throw new Error(`buffer sizes differ: ${a.length} vs ${b.length}`);
  const pixels = a.length / channels;
  const deltas = Float64Array.from({ length: pixels }, (_, i) => {
    const o = i * channels;
    return deltaE2000(srgbToLab(a[o], a[o + 1], a[o + 2]), srgbToLab(b[o], b[o + 1], b[o + 2]));
  }).sort();
  return {
    mean: deltas.reduce((sum, d) => sum + d, 0) / pixels,
    p95: deltas[Math.min(pixels - 1, Math.floor(0.95 * pixels))],
  };
}
