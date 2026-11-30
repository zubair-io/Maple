import { resolve } from 'node:path';
import {
  cleanupProductionFixtures,
  stageProductionFixtures,
  verifyOriginalRawHashes,
  verifyStagedRawHashes,
  type ProductionFixtureManifest,
} from '../e2e/support/production-fixtures';
import { prepareHostedUpdateFixtures } from './production-update-fixtures';

const WEB_ROOT = resolve(import.meta.dirname, '..');
const HOSTED_PORT = process.env.MAPLE_E2E_HOSTED_PORT ?? '4400';
const children: Bun.Subprocess[] = [];
let manifest: ProductionFixtureManifest | undefined;
let shutdown: Promise<never> | null = null;

async function run(command: string[], env: Record<string, string | undefined> = {}): Promise<void> {
  const process = Bun.spawn(command, {
    cwd: WEB_ROOT,
    stdout: 'inherit',
    stderr: 'inherit',
    env: { ...globalThis.process.env, ...env },
  });
  if ((await process.exited) !== 0) throw new Error(`${command.join(' ')} failed`);
}

async function waitFor(url: string, child: Bun.Subprocess): Promise<void> {
  const deadline = Date.now() + 60_000;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) throw new Error(`${url} server exited before becoming ready`);
    if (await endpointIsReady(url)) return;
    await Bun.sleep(200);
  }
  throw new Error(`Timed out waiting for ${url}`);
}

async function endpointIsReady(url: string): Promise<boolean> {
  try {
    return (await fetch(url, { signal: AbortSignal.timeout(1000) })).ok;
  } catch {
    return false;
  }
}

async function verifyAndCleanupFixtures(value: ProductionFixtureManifest): Promise<boolean> {
  let valid = true;
  try {
    await verifyOriginalRawHashes(value);
    await verifyStagedRawHashes(value);
  } catch (error) {
    console.error('Production Chrome tests failed RAW immutability verification', error);
    valid = false;
  }
  try {
    await cleanupProductionFixtures(value);
  } catch (error) {
    console.error('Production Chrome fixture cleanup failed', error);
    valid = false;
  }
  return valid;
}

function killActiveChildren(signal: NodeJS.Signals): void {
  children.filter((child) => child.exitCode === null).forEach((child) => child.kill(signal));
}

async function terminateChildren(): Promise<void> {
  killActiveChildren('SIGTERM');
  const exited = Promise.allSettled(children.map((child) => child.exited));
  const timedOut = await Promise.race([exited.then(() => false), Bun.sleep(5000).then(() => true)]);
  if (timedOut) {
    killActiveChildren('SIGKILL');
    await exited;
  }
}

async function finalExitCode(exitCode: number): Promise<number> {
  if (!manifest) return exitCode;
  return (await verifyAndCleanupFixtures(manifest)) ? exitCode : 1;
}

async function performStop(exitCode: number): Promise<never> {
  await terminateChildren();
  process.exit(await finalExitCode(exitCode));
}

function stop(exitCode: number): Promise<never> {
  shutdown ??= performStop(exitCode);
  return shutdown;
}

process.on('SIGINT', () => void stop(0));
process.on('SIGTERM', () => void stop(0));

try {
  manifest = await stageProductionFixtures();
  // Build the shared WASM once, then build the Angular surface directly: the
  // package prebuild hook would rebuild WASM, the release gate's most
  // expensive compile.
  await run(['bun', 'run', 'raw-wasm'], { FORCE_WASM_REBUILD: '1' });
  await run(['bun', 'x', 'ng', 'build', 'maple-syrup', '--configuration', 'production']);
  await run(['bun', 'run', 'check:hosted-artifact']);
  const hostedUpdate = await prepareHostedUpdateFixtures();

  const hosted = Bun.spawn(['bun', 'scripts/serve-dist-coep.mjs'], {
    cwd: WEB_ROOT,
    stdout: 'inherit',
    stderr: 'inherit',
    env: {
      ...process.env,
      DIST: hostedUpdate.v1,
      MAPLE_E2E_UPDATE_DIST: hostedUpdate.v2,
      PORT: HOSTED_PORT,
    },
  });
  children.push(hosted);
  await waitFor(`http://127.0.0.1:${HOSTED_PORT}`, hosted);

  console.log(`production Chrome surface ready: hosted=${HOSTED_PORT}`);
  await Promise.race(children.map((child) => child.exited));
  await stop(1);
} catch (error) {
  console.error(error);
  await stop(1);
}
