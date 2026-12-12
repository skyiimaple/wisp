#!/usr/bin/env node
/**
 * Download pinned Mihomo (Clash Meta) core binaries for Tauri sidecar bundling
 * and the lightweight GeoIP database (`Country.mmdb`).
 *
 * Usage:
 *   node scripts/download-mihomo.mjs [--target current|darwin-arm64|windows-amd64|all] [--version v1.19.34] [--force]
 */

import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import zlib from 'node:zlib';

const DEFAULT_VERSION = 'v1.19.34';
const COUNTRY_MMDB_URL =
  'https://github.com/MetaCubeX/meta-rules-dat/releases/latest/download/country-lite.mmdb';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT_DIR = path.resolve(__dirname, '..');
const BINARIES_DIR = path.join(ROOT_DIR, 'src-tauri', 'binaries');
const RESOURCES_DIR = path.join(ROOT_DIR, 'src-tauri', 'resources');

function parseArgs(argv) {
  let target = 'current';
  let version = process.env.MIHOMO_VERSION || DEFAULT_VERSION;
  let force = false;

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--force' || arg === '-f') {
      force = true;
    } else if (arg === '--target' && argv[i + 1]) {
      target = argv[i + 1];
      i += 1;
    } else if (arg.startsWith('--target=')) {
      target = arg.slice('--target='.length);
    } else if (arg === '--version' && argv[i + 1]) {
      version = argv[i + 1];
      i += 1;
    } else if (arg.startsWith('--version=')) {
      version = arg.slice('--version='.length);
    }
  }

  return { target, version, force };
}

function resolveCurrentTarget() {
  if (process.platform === 'darwin' && process.arch === 'arm64') return 'darwin-arm64';
  if (process.platform === 'win32' && (process.arch === 'x64' || process.arch === 'arm64')) {
    return 'windows-amd64';
  }
  throw new Error(
    `Unsupported current host (${process.platform}/${process.arch}). Supported bundled targets: darwin-arm64, windows-amd64.`,
  );
}

async function fetchBuffer(url) {
  const res = await fetch(url, {
    headers: { 'User-Agent': 'Wisp-Build-Script/0.1' },
    redirect: 'follow',
  });
  if (!res.ok) {
    throw new Error(`HTTP ${res.status} downloading ${url}`);
  }
  const ab = await res.arrayBuffer();
  return Buffer.from(ab);
}

/**
 * Extract the first `.exe` entry from a standard ZIP buffer using its Central Directory
 * (handles ZIP data descriptors reliably without external unzip binaries).
 */
function extractExeFromZip(zipBuf) {
  const EOCD_SIG = 0x06054b50;
  let eocdOffset = -1;
  const minOffset = Math.max(0, zipBuf.length - 65557);
  for (let i = zipBuf.length - 22; i >= minOffset; i -= 1) {
    if (zipBuf.readUInt32LE(i) === EOCD_SIG) {
      eocdOffset = i;
      break;
    }
  }
  if (eocdOffset === -1) {
    throw new Error('Invalid ZIP archive: EOCD signature not found');
  }

  const cdCount = zipBuf.readUInt16LE(eocdOffset + 10);
  let cursor = zipBuf.readUInt32LE(eocdOffset + 16);

  for (let idx = 0; idx < cdCount; idx += 1) {
    if (zipBuf.readUInt32LE(cursor) !== 0x02014b50) {
      throw new Error('Invalid ZIP central directory header');
    }
    const method = zipBuf.readUInt16LE(cursor + 10);
    const compressedSize = zipBuf.readUInt32LE(cursor + 20);
    const nameLen = zipBuf.readUInt16LE(cursor + 28);
    const extraLen = zipBuf.readUInt16LE(cursor + 30);
    const commentLen = zipBuf.readUInt16LE(cursor + 32);
    const localOffset = zipBuf.readUInt32LE(cursor + 42);
    const fileName = zipBuf.toString('utf8', cursor + 46, cursor + 46 + nameLen);

    if (fileName.toLowerCase().endsWith('.exe')) {
      if (zipBuf.readUInt32LE(localOffset) !== 0x04034b50) {
        throw new Error(`Invalid local file header for ${fileName}`);
      }
      const localNameLen = zipBuf.readUInt16LE(localOffset + 26);
      const localExtraLen = zipBuf.readUInt16LE(localOffset + 28);
      const dataStart = localOffset + 30 + localNameLen + localExtraLen;
      const compressedData = zipBuf.subarray(dataStart, dataStart + compressedSize);
      if (method === 0) return compressedData;
      if (method === 8) return zlib.inflateRawSync(compressedData);
      throw new Error(`Unsupported ZIP compression method (${method}) for ${fileName}`);
    }

    cursor += 46 + nameLen + extraLen + commentLen;
  }

  throw new Error('No .exe executable found inside ZIP archive');
}

function validateBinary(target, buf) {
  if (!buf || buf.length < 1_000_000) {
    throw new Error(
      `Downloaded binary for ${target} is unexpectedly small (${buf?.length ?? 0} bytes)`,
    );
  }
  if (target === 'darwin-arm64') {
    const magic = buf.readUInt32BE(0);
    // Mach-O 64-bit LE/BE or Universal fat binary
    if (magic !== 0xcffaedfe && magic !== 0xfeedfacf && magic !== 0xcafebabe) {
      throw new Error(`Unexpected Mach-O header 0x${magic.toString(16)} for ${target}`);
    }
  } else if (target === 'windows-amd64') {
    if (buf.toString('ascii', 0, 2) !== 'MZ') {
      throw new Error(`Unexpected PE header for ${target}`);
    }
  }
}

async function ensureBinary(target, version, force) {
  const specs = {
    'darwin-arm64': {
      url: `https://github.com/MetaCubeX/mihomo/releases/download/${version}/mihomo-darwin-arm64-${version}.gz`,
      outFile: path.join(BINARIES_DIR, 'mihomo-aarch64-apple-darwin'),
      kind: 'gz',
      mode: 0o755,
    },
    'windows-amd64': {
      url: `https://github.com/MetaCubeX/mihomo/releases/download/${version}/mihomo-windows-amd64-compatible-${version}.zip`,
      outFile: path.join(BINARIES_DIR, 'mihomo-x86_64-pc-windows-msvc.exe'),
      kind: 'zip',
      mode: 0o644,
    },
  };

  const spec = specs[target];
  if (!spec) {
    throw new Error(`Unknown target "${target}". Valid: darwin-arm64, windows-amd64, current, all`);
  }

  if (!force && fs.existsSync(spec.outFile) && fs.statSync(spec.outFile).size > 1_000_000) {
    console.log(`[skip] ${path.relative(ROOT_DIR, spec.outFile)} already exists`);
    return;
  }

  console.log(`[download] ${spec.url}`);
  const archive = await fetchBuffer(spec.url);
  const binary = spec.kind === 'gz' ? zlib.gunzipSync(archive) : extractExeFromZip(archive);
  validateBinary(target, binary);

  fs.mkdirSync(BINARIES_DIR, { recursive: true });
  fs.writeFileSync(spec.outFile, binary);
  fs.chmodSync(spec.outFile, spec.mode);
  console.log(
    `[ready] ${path.relative(ROOT_DIR, spec.outFile)} (${(binary.length / 1048576).toFixed(1)} MB)`,
  );
}

async function ensureGeoDb(force) {
  const outFile = path.join(RESOURCES_DIR, 'Country.mmdb');
  if (!force && fs.existsSync(outFile) && fs.statSync(outFile).size > 100_000) {
    console.log(`[skip] ${path.relative(ROOT_DIR, outFile)} already exists`);
    return;
  }

  console.log(`[download] ${COUNTRY_MMDB_URL}`);
  const buf = await fetchBuffer(COUNTRY_MMDB_URL);
  if (buf.length < 100_000) {
    throw new Error(`Downloaded Country.mmdb is unexpectedly small (${buf.length} bytes)`);
  }
  fs.mkdirSync(RESOURCES_DIR, { recursive: true });
  fs.writeFileSync(outFile, buf);
  console.log(`[ready] ${path.relative(ROOT_DIR, outFile)} (${(buf.length / 1024).toFixed(0)} KB)`);
}

async function main() {
  const { target, version, force } = parseArgs(process.argv.slice(2));
  const targets =
    target === 'all'
      ? ['darwin-arm64', 'windows-amd64']
      : [target === 'current' ? resolveCurrentTarget() : target];

  for (const item of targets) {
    await ensureBinary(item, version, force);
  }
  await ensureGeoDb(force);
}

main().catch((err) => {
  console.error('[prepare:core failed]', err);
  process.exit(1);
});
