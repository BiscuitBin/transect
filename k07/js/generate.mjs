import { createHash } from 'node:crypto';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  Decimal,
  Float64,
  Int32,
  Table,
  Utf8,
  makeBuilder,
  tableFromIPC,
  tableToIPC,
} from 'apache-arrow';

const outDir = process.argv[2] ?? fileURLToPath(new URL('../streams', import.meta.url));
mkdirSync(outDir, { recursive: true });

const ROW_COUNTS = [1, 2, 3, 4, 5, 7, 9, 16, 17];

function buildDecimalVector(n) {
  const b = makeBuilder({
    type: new Decimal(2, 20, 128),
    nullValues: [null],
  });
  for (let i = 0; i < n; i++) {
    if ((i + 1) % 4 === 0) {
      b.append(null);
    } else {
      b.append(new Uint32Array([100 * i + 25, 0, 0, 0]));
    }
  }
  return b.finish().toVector();
}

function buildInt32Vector(n) {
  const b = makeBuilder({
    type: new Int32(),
    nullValues: [null],
  });
  for (let i = 0; i < n; i++) {
    b.append(i);
  }
  return b.finish().toVector();
}

function buildUtf8Vector(n) {
  const b = makeBuilder({
    type: new Utf8(),
    nullValues: [null],
  });
  for (let i = 0; i < n; i++) {
    b.append(`row-${i}`);
  }
  return b.finish().toVector();
}

function buildNoDecimalTable() {
  const sB = makeBuilder({ type: new Utf8(), nullValues: [null] });
  const fB = makeBuilder({ type: new Float64(), nullValues: [null] });
  const iB = makeBuilder({ type: new Int32(), nullValues: [null] });

  const sVals = ['row-0', null, 'row-2', 'row-3', null];
  const fVals = [1.5, 2.5, null, 4.5, 5.5];
  const iVals = [10, null, 30, 40, 50];

  for (let i = 0; i < sVals.length; i++) {
    sB.append(sVals[i]);
    fB.append(fVals[i]);
    iB.append(iVals[i]);
  }

  return new Table({
    s: sB.finish().toVector(),
    f: fB.finish().toVector(),
    i: iB.finish().toVector(),
  });
}

function verifyRoundTrip(name, table, bytes) {
  const rt = tableFromIPC(bytes);
  if (rt.numRows !== table.numRows) {
    throw new Error(`${name}: row count mismatch ${rt.numRows} != ${table.numRows}`);
  }
  if (rt.batches.length !== 1) {
    throw new Error(`${name}: expected 1 batch, got ${rt.batches.length}`);
  }
  if (rt.numCols !== table.numCols) {
    throw new Error(`${name}: col count mismatch ${rt.numCols} != ${table.numCols}`);
  }
  // Verify decimal column values when present
  const lastCol = rt.getChildAt(rt.numCols - 1);
  if (name !== 'no_decimal') {
    for (let i = 0; i < rt.numRows; i++) {
      const val = lastCol.get(i);
      if ((i + 1) % 4 === 0) {
        if (val !== null) {
          throw new Error(`${name}: row ${i} expected null, got ${val}`);
        }
      } else {
        if (val === null || val[0] !== 100 * i + 25 || val[1] !== 0 || val[2] !== 0 || val[3] !== 0) {
          throw new Error(`${name}: row ${i} unexpected decimal value ${val}`);
        }
      }
    }
  }
}

const manifest = [];

for (const shape of [1, 2, 3]) {
  for (const n of ROW_COUNTS) {
    const dec = buildDecimalVector(n);
    let table;
    if (shape === 1) {
      table = new Table({ dec });
    } else if (shape === 2) {
      table = new Table({ idx: buildInt32Vector(n), dec });
    } else {
      table = new Table({ label: buildUtf8Vector(n), dec });
    }

    const bytes = tableToIPC(table, 'stream');
    const name = `shape${shape}_rows${String(n).padStart(2, '0')}`;
    verifyRoundTrip(name, table, bytes);

    const filename = `${name}.ipc`;
    writeFileSync(join(outDir, filename), bytes);
    const sha256 = createHash('sha256').update(bytes).digest('hex');
    manifest.push({
      name,
      file: filename,
      shape,
      rows: n,
      byte_len: bytes.byteLength,
      sha256,
    });
    console.log(`${name}: len=${bytes.byteLength} sha256=${sha256}`);
  }
}

{
  const table = buildNoDecimalTable();
  const bytes = tableToIPC(table, 'stream');
  const name = 'no_decimal';
  verifyRoundTrip(name, table, bytes);

  const filename = `${name}.ipc`;
  writeFileSync(join(outDir, filename), bytes);
  const sha256 = createHash('sha256').update(bytes).digest('hex');
  manifest.push({
    name,
    file: filename,
    shape: 0,
    rows: 5,
    byte_len: bytes.byteLength,
    sha256,
  });
  console.log(`${name}: len=${bytes.byteLength} sha256=${sha256}`);
}

writeFileSync(join(outDir, 'manifest.json'), JSON.stringify(manifest, null, 2) + '\n');
console.log(`Generated ${manifest.length} streams in ${outDir}`);
