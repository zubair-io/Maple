/** Owned RAW + sidecar fixtures for the Hosted editor workflow suite (#6301). */
import { mkdtemp, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { callNative, shutdownMaplePool } from '../../../maple/src/index';

interface FixtureRequest {
  xml: string | null;
  workflow?: unknown;
  futureSchema?: boolean;
  synthetic?: boolean;
  camera?: boolean;
  camera100mp?: boolean;
}

const repoRoot = join(import.meta.dir, '../../../..');
const root = await mkdtemp(join(tmpdir(), 'maple-workflow-fixtures-'));
const fixtures = new Map<string, string>();

function fixturePixels(body: FixtureRequest): Promise<Uint8Array> {
  if (body.camera100mp) return readFile(join(repoRoot, 'test-fixtures/raws/test_0000.DNG'));
  if (body.camera) return readFile(join(repoRoot, 'test-fixtures/raws/test_0017.dng'));
  if (body.synthetic)
    return readFile(join(repoRoot, 'src/apple/MapleUITests/Fixtures/synthetic/grey-l018-rggb.dng'));
  return Promise.resolve(new Uint8Array([1, 0, 255, 42]));
}

async function fixtureXml(body: FixtureRequest): Promise<string | null> {
  if (body.workflow === undefined || body.xml === null) return body.xml;
  const embedded = await callNative('workflowEmbedXmp', [JSON.stringify(body.workflow), body.xml]);
  if (!embedded.ok) throw Error(embedded.error);
  return body.futureSchema
    ? embedded.value.replace('<papp:SchemaVersion>2', '<papp:SchemaVersion>3')
    : embedded.value;
}

async function create(body: FixtureRequest) {
  const key = crypto.randomUUID();
  const directory = join(root, key);
  await mkdir(directory);
  const path = join(directory, 'photo.dng');
  await writeFile(path, await fixturePixels(body));
  const input = await fixtureXml(body);
  if (input !== null) await writeFile(join(directory, 'photo.xmp'), input);
  fixtures.set(key, path);
  return { key, input };
}

async function describe(path: string, includeOriginal: boolean) {
  const xml = await readFile(path.replace(/\.dng$/, '.xmp'), 'utf8').catch(() => null);
  const workflow = xml === null ? null : await callNative('workflowReadXmp', [xml]);
  return {
    xml,
    workflow: workflow?.ok ? JSON.parse(workflow.value) : null,
    original: includeOriginal ? [...(await readFile(path))] : null,
  };
}

async function route(request: Request): Promise<Response> {
  const url = new URL(request.url);
  const [, prefix, key, raw] = url.pathname.split('/');
  if (prefix !== 'workflow-fixture') return new Response('Not found', { status: 404 });
  if (key === 'health') return Response.json({ ready: true });
  if (key === undefined && request.method === 'POST')
    return Response.json(await create((await request.json()) as FixtureRequest));
  const path = key === undefined ? undefined : fixtures.get(key);
  if (!path) return new Response('Unknown owned fixture', { status: 404 });
  if (raw === 'raw') return new Response(Bun.file(path));
  return Response.json(await describe(path, url.searchParams.get('original') !== 'false'));
}

const server = Bun.serve({
  port: 4519,
  hostname: '127.0.0.1',
  fetch: (request) =>
    route(request).catch((error: unknown) => new Response(String(error), { status: 500 })),
});

async function close() {
  await server.stop(true);
  shutdownMaplePool();
  await rm(root, { recursive: true, force: true });
  process.exit(0);
}
process.once('SIGTERM', () => void close());
process.once('SIGINT', () => void close());
