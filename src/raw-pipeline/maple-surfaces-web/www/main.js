import init, { createGrid, airportCss } from './pkg/maple_surfaces_web.js';

const RAW = new Set([
  'dng',
  'cr2',
  'cr3',
  'crw',
  'nef',
  'nrw',
  'arw',
  'srf',
  'sr2',
  'raf',
  'orf',
  'rw2',
  'rwl',
  'pef',
  'srw',
  'x3f',
  'fff',
  '3fr',
  'iiq',
  'erf',
  'mos',
  'mrw',
  'dcr',
  'kdc',
  'raw',
]);
const RASTER = new Set([
  'jpg',
  'jpeg',
  'png',
  'webp',
  'gif',
  'avif',
  'heic',
  'heif',
  'tif',
  'tiff',
  'bmp',
]);
const DEMO_COUNT = 20000;

const $ = (id) => document.getElementById(id);
const stage = $('stage');
const canvas = $('grid');
const scroller = $('scroller');
const spacer = $('spacer');
const statsLine = $('stats');
const selectionLine = $('selection');

{
  await init();
  document.documentElement.style.cssText += airportCss();

  let grid;
  try {
    grid = await createGrid(canvas, screen.width, screen.height);
  } catch (error) {
    $('empty').innerHTML = '';
    const message = document.createElement('p');
    message.className = 'error';
    message.textContent = `The grid could not start: ${error.message ?? error}`;
    $('empty').append(message);
    throw error;
  }
  $('backend').textContent = grid.backend === 'Gl' ? 'WebGL2' : 'WebGPU';

  const workerCount = Math.max(2, Math.min(8, (navigator.hardwareConcurrency || 4) - 1));
  const workers = Array.from({ length: workerCount }, () => {
    const worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
    worker.busy = false;
    worker.onmessage = ({ data }) => finished(worker, data);
    return worker;
  });

  let items = [];
  let demo = false;
  let generation = 0;
  let thumbModule = null;
  const decodeTimes = [];
  const frameGaps = [];
  let lastFrame = 0;
  let lastScrollTop = -1;
  let scrolling = 0;

  function resize() {
    const { height } = stage.getBoundingClientRect();
    const width = scroller.clientWidth;
    const scale = window.devicePixelRatio || 1;
    canvas.style.width = `${width}px`;
    canvas.width = Math.max(1, Math.round(width * scale));
    canvas.height = Math.max(1, Math.round(height * scale));
    grid.resize(width, height, scale);
    spacer.style.height = `${grid.contentHeight()}px`;
  }
  const resizer = new ResizeObserver(resize);
  resizer.observe(stage);
  resizer.observe(spacer);
  resize();

  function load(list, isDemo) {
    generation += 1;
    items = list;
    demo = isDemo;
    decodeTimes.length = 0;
    grid.setItems(0, isDemo ? DEMO_COUNT : list.length);
    spacer.style.height = `${grid.contentHeight()}px`;
    scroller.scrollTop = 0;
    $('empty').hidden = true;
    selectionLine.textContent = isDemo
      ? `${DEMO_COUNT.toLocaleString()} demo tiles`
      : `${list.length.toLocaleString()} photos`;
    scroller.focus();
  }

  $('demo').addEventListener('click', () => load([], true));

  $('folder').addEventListener('change', async (event) => {
    const files = [...event.target.files]
      .map((file) => ({ file, ext: file.name.split('.').pop().toLowerCase() }))
      .filter(({ ext }) => RAW.has(ext) || RASTER.has(ext))
      .sort((a, b) =>
        (a.file.webkitRelativePath || a.file.name).localeCompare(
          b.file.webkitRelativePath || b.file.name,
          undefined,
          { numeric: true },
        ),
      );
    if (files.some(({ ext }) => RAW.has(ext)) && !thumbModule) {
      selectionLine.textContent = 'Loading the RAW decoder…';
      const response = await fetch(new URL('./pkg/maple_thumb_web_bg.wasm', import.meta.url));
      thumbModule = await WebAssembly.compile(await response.arrayBuffer());
    }
    if (files.length === 0) {
      selectionLine.textContent = 'No photos in that folder';
      return;
    }
    load(files, false);
  });

  function pump() {
    for (const worker of workers) {
      if (worker.busy) continue;
      const id = grid.nextRequest();
      if (id < 0) return;
      worker.busy = true;
      const job = demo
        ? { id, generation, kind: 'demo', cell: grid.cell }
        : {
            id,
            generation,
            kind: 'file',
            file: items[id].file,
            ext: items[id].ext,
            raw: RAW.has(items[id].ext),
            module: thumbModule,
            cell: grid.cell,
          };
      worker.postMessage(job);
    }
  }

  function finished(worker, data) {
    worker.busy = false;
    if (data.generation !== generation) return;
    decodeTimes.push(data.ms);
    if (decodeTimes.length > 200) decodeTimes.shift();
    if (data.rgba) grid.deliver(data.id, data.rgba);
    else grid.fail(data.id);
  }

  scroller.addEventListener('click', (event) => {
    const box = stage.getBoundingClientRect();
    const id = grid.click(event.clientX - box.left, event.clientY - box.top);
    describe(id);
  });

  const KEYS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
  scroller.addEventListener('keydown', (event) => {
    const move = KEYS[event.key];
    if (!move) return;
    event.preventDefault();
    describe(grid.moveSelection(move[0], move[1]));
    scroller.scrollTop = grid.scroll;
  });

  function describe(id) {
    if (id < 0) return;
    const name = demo
      ? `Demo tile ${id + 1}`
      : items[id].file.webkitRelativePath || items[id].file.name;
    selectionLine.textContent = `${name} (${id + 1} of ${(demo ? DEMO_COUNT : items.length).toLocaleString()})`;
    scroller.setAttribute('aria-activedescendant', '');
    scroller.setAttribute('aria-label', `Photos, ${name} selected`);
  }

  function percentile(values, p) {
    if (values.length === 0) return 0;
    const sorted = [...values].sort((a, b) => a - b);
    return sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))];
  }

  let statsAt = 0;
  function frame(now) {
    const top = scroller.scrollTop;
    if (top !== lastScrollTop) {
      lastScrollTop = top;
      scrolling = now;
      grid.setScroll(top);
    }
    pump();
    grid.render();
    if (lastFrame && now - scrolling < 250) {
      frameGaps.push(now - lastFrame);
      if (frameGaps.length > 600) frameGaps.shift();
    }
    lastFrame = now;
    if (now - statsAt > 500) {
      statsAt = now;
      const stats = JSON.parse(grid.stats());
      const median = percentile(frameGaps, 0.5);
      const refresh = median > 0 ? median : 16.7;
      const dropped = frameGaps.filter((gap) => gap > refresh * 1.5).length;
      statsLine.textContent = [
        `${$('backend').textContent}`,
        `scroll frames p50 ${median.toFixed(1)} ms, p95 ${percentile(frameGaps, 0.95).toFixed(1)} ms, ${dropped} of ${frameGaps.length} late`,
        `tiles ${stats.loaded}/${grid.capacity} in GPU, ${stats.inFlight} decoding, ${stats.failed} failed`,
        `decode p50 ${percentile(decodeTimes, 0.5).toFixed(0)} ms on ${workerCount} workers`,
      ].join(' · ');
    }
    requestAnimationFrame(frame);
  }
  requestAnimationFrame(frame);
}
