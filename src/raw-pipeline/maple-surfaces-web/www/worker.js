// Decodes one grid tile per job. RAW files go through Maple's Rust core
// (embedded preview, upright, centre square); other images use the browser's decoder.
import init, { rawTile } from './pkg/maple_thumb_web.js';

let ready = null;

self.onmessage = async ({ data }) => {
  const started = performance.now();
  try {
    const rgba = await decode(data);
    self.postMessage(
      { id: data.id, generation: data.generation, rgba, ms: performance.now() - started },
      [rgba.buffer],
    );
  } catch (error) {
    self.postMessage({
      id: data.id,
      generation: data.generation,
      error: String(error?.message ?? error),
      ms: performance.now() - started,
    });
  }
};

async function decode(job) {
  if (job.kind === 'demo') return demoTile(job.id, job.cell);
  if (job.raw) {
    ready ??= init({ module_or_path: job.module });
    await ready;
    const bytes = new Uint8Array(await job.file.arrayBuffer());
    return rawTile(bytes, job.ext, job.cell);
  }
  const bitmap = await createImageBitmap(job.file);
  const side = Math.min(bitmap.width, bitmap.height);
  const canvas = new OffscreenCanvas(job.cell, job.cell);
  const context = canvas.getContext('2d');
  context.drawImage(
    bitmap,
    (bitmap.width - side) / 2,
    (bitmap.height - side) / 2,
    side,
    side,
    0,
    0,
    job.cell,
    job.cell,
  );
  bitmap.close();
  return new Uint8Array(context.getImageData(0, 0, job.cell, job.cell).data.buffer);
}

function demoTile(id, cell) {
  const canvas = new OffscreenCanvas(cell, cell);
  const context = canvas.getContext('2d');
  const hue = (id * 137.508) % 360;
  const sky = context.createLinearGradient(0, 0, 0, cell);
  sky.addColorStop(0, `hsl(${hue} 45% 62%)`);
  sky.addColorStop(1, `hsl(${(hue + 40) % 360} 35% 22%)`);
  context.fillStyle = sky;
  context.fillRect(0, 0, cell, cell);
  context.fillStyle = `hsl(${(hue + 180) % 360} 30% 16% / .85)`;
  context.beginPath();
  context.moveTo(0, cell * 0.78);
  for (let x = 0; x <= cell; x += cell / 8)
    context.lineTo(x, cell * (0.62 + 0.14 * Math.sin(id + x / 37)));
  context.lineTo(cell, cell);
  context.lineTo(0, cell);
  context.fill();
  context.fillStyle = 'rgba(255,255,255,.92)';
  context.font = `300 ${cell / 6}px Lato, system-ui, sans-serif`;
  context.fillText(String(id + 1), cell * 0.07, cell * 0.2);
  return new Uint8Array(context.getImageData(0, 0, cell, cell).data.buffer);
}
