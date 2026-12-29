import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import {
  Decimal,
  Float64,
  Int32,
  Table,
  Utf8,
  makeBuilder,
  tableToIPC,
} from "apache-arrow";

const outDir = process.argv[2];
if (!outDir) {
  console.error("Usage: node generate.mjs <output_dir>");
  process.exit(2);
}

fs.mkdirSync(outDir, { recursive: true });

const rowCounts = [1, 2, 3, 4, 5, 7, 9, 16, 17];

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

function writeTable(name, table) {
  if (table.batches.length !== 1) {
    throw new Error(`Expected 1 batch for ${name}, got ${table.batches.length}`);
  }
  const bytes = tableToIPC(table, "stream");
  const filePath = path.join(outDir, `${name}.arrow`);
  fs.writeFileSync(filePath, bytes);
  const hash = crypto.createHash("sha256").update(bytes).digest("hex");
  return { name: `${name}.arrow`, bytes: bytes.length, sha256: hash };
}

const manifest = [];

for (const n of rowCounts) {
  // Shape 1: Decimal128 only
  {
    const dec = buildDecimalVector(n);
    const table = new Table({ dec });
    manifest.push(writeTable(`s1_rows${String(n).padStart(2, "0")}`, table));
  }
  // Shape 2: Int32 + Decimal128
  {
    const i32 = buildInt32Vector(n);
    const dec = buildDecimalVector(n);
    const table = new Table({ i32, dec });
    manifest.push(writeTable(`s2_rows${String(n).padStart(2, "0")}`, table));
  }
  // Shape 3: Utf8 + Decimal128
  {
    const utf8 = buildUtf8Vector(n);
    const dec = buildDecimalVector(n);
    const table = new Table({ utf8, dec });
    manifest.push(writeTable(`s3_rows${String(n).padStart(2, "0")}`, table));
  }
}

// Extra table without a decimal column: Utf8, Float64, Int32 with some nulls (6 rows)
{
  const utf8B = makeBuilder({ type: new Utf8(), nullValues: [null] });
  for (const v of ["a", null, "cc", "ddd", null, "fffff"]) {
    utf8B.append(v);
  }
  const f64B = makeBuilder({ type: new Float64(), nullValues: [null] });
  for (const v of [1.5, 2.5, null, 4.5, 5.5, null]) {
    f64B.append(v);
  }
  const i32B = makeBuilder({ type: new Int32(), nullValues: [null] });
  for (const v of [10, 20, 30, null, 50, 60]) {
    i32B.append(v);
  }
  const table = new Table({
    utf8: utf8B.finish().toVector(),
    f64: f64B.finish().toVector(),
    i32: i32B.finish().toVector(),
  });
  manifest.push(writeTable("no_decimal_rows06", table));
}

const lines = manifest.map((m) => `${m.sha256}  ${m.name}`).join("\n") + "\n";
fs.writeFileSync(path.join(outDir, "sha256sums.txt"), lines);

console.log(`Generated ${manifest.length} Arrow IPC streams in ${outDir}`);
for (const m of manifest) {
  console.log(`  ${m.name} bytes=${m.bytes} sha256=${m.sha256}`);
}
