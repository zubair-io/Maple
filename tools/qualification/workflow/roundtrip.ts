// #4035: exercise both generated Web and package records, with strict wire parsing.
import { parseSidecarWorkflow as web } from '../../../src/web/projects/maple-common/src/lib/generated/workflow.generated';
import { parseSidecarWorkflow as pkg } from '../../../src/maple/src/generated/workflow.generated';

const input = await Bun.stdin.text();
const records: unknown = JSON.parse(input);
if (!Array.isArray(records)) throw new Error('Expected workflow record set');
process.stdout.write(JSON.stringify(records.map((record) => pkg(web(record)))));
