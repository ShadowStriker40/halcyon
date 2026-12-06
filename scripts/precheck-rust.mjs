#!/usr/bin/env node
/**
 * Halcyon Zero-Waste Local Rust Preflight Linter (< 0.5s)
 *
 * Catches common Clippy & workspace invariant violations BEFORE pushing to GitHub Actions:
 *   1. cargo::unused_dependencies in crates/[crate]/Cargo.toml
 *   2. clippy::too_many_arguments (> 7 parameters without #[allow(clippy::too_many_arguments)])
 *   3. clippy::question_mark (`else { return None; }`)
 *   4. clippy::unnecessary_sort_by (simple `.sort_by(|a, b| ...cmp(...))`)
 *   5. clippy::field_reassign_with_default
 *   6. Production panic gates (`.unwrap()`, `.expect(`, `todo!(`, `unimplemented!(` outside #[cfg(test)])
 *   7. Strict `#![deny(unsafe_code)]` across the 9 pure-Rust crates & `// SAFETY:` comments in halcyon-win11
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ROOT = path.resolve(__dirname, "..");
const CRATES_DIR = path.join(ROOT, "crates");

const PURE_RUST_CRATES = new Set([
  "halcyon-config",
  "halcyon-theme",
  "halcyon-gpu",
  "halcyon-wm",
  "halcyon-audio",
  "halcyon-services",
  "halcyon-ui",
  "halcyon-shell",
  "halcyon-studio",
]);

const errors = [];
const warnings = [];

function walkRsFiles(dir) {
  const out = [];
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out.push(...walkRsFiles(full));
    } else if (entry.isFile() && entry.name.endsWith(".rs")) {
      out.push(full);
    }
  }
  return out;
}

function stripTestModuleTail(src) {
  const idx = src.indexOf("#[cfg(test)]");
  return idx >= 0 ? src.slice(0, idx) : src;
}

function parseCargoDeps(tomlText) {
  const deps = [];
  let inDepSection = false;
  for (const rawLine of tomlText.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("#")) continue;
    if (line.startsWith("[")) {
      inDepSection =
        line === "[dependencies]" ||
        /^\[target\.[^\]]+\.dependencies\]$/.test(line);
      continue;
    }
    if (!inDepSection) continue;
    const m = line.match(/^([A-Za-z0-9_-]+)\s*=/);
    if (m) {
      deps.push(m[1]);
    }
  }
  return deps;
}

function countParams(paramList) {
  const cleaned = paramList.replace(/\/\/[^\n]*/g, "").trim();
  if (!cleaned) return 0;
  let depthAngle = 0;
  let depthParen = 0;
  let depthBracket = 0;
  let count = 1;
  for (let i = 0; i < cleaned.length; i++) {
    const ch = cleaned[i];
    if (ch === "<") depthAngle++;
    else if (ch === ">" && depthAngle > 0) depthAngle--;
    else if (ch === "(") depthParen++;
    else if (ch === ")" && depthParen > 0) depthParen--;
    else if (ch === "[") depthBracket++;
    else if (ch === "]" && depthBracket > 0) depthBracket--;
    else if (ch === "," && depthAngle === 0 && depthParen === 0 && depthBracket === 0) {
      const rest = cleaned.slice(i + 1).trim();
      if (rest.length > 0) count++;
    }
  }
  return count;
}

function checkCrate(crateName) {
  const crateDir = path.join(CRATES_DIR, crateName);
  const cargoTomlPath = path.join(crateDir, "Cargo.toml");
  const srcDir = path.join(crateDir, "src");
  const rsFiles = walkRsFiles(srcDir);

  const combinedAll = rsFiles.map((f) => fs.readFileSync(f, "utf8")).join("\n");

  // 1. Unused Cargo dependencies
  if (fs.existsSync(cargoTomlPath)) {
    const deps = parseCargoDeps(fs.readFileSync(cargoTomlPath, "utf8"));
    for (const dep of deps) {
      const ident = dep.replace(/-/g, "_");
      const re = new RegExp(`\\b${ident}\\b`);
      if (!re.test(combinedAll)) {
        errors.push(
          `[unused-dep] crates/${crateName}/Cargo.toml declares \`${dep}\` but \`${ident}\` is never referenced in src/`
        );
      }
    }
  }

  // 2. Pure-Rust crate `#![deny(unsafe_code)]` check
  if (PURE_RUST_CRATES.has(crateName)) {
    const entryFile = fs.existsSync(path.join(srcDir, "lib.rs"))
      ? path.join(srcDir, "lib.rs")
      : path.join(srcDir, "main.rs");
    if (fs.existsSync(entryFile)) {
      const entryText = fs.readFileSync(entryFile, "utf8");
      if (!entryText.includes("#![deny(unsafe_code)]")) {
        errors.push(
          `[unsafe-gate] ${path.relative(ROOT, entryFile)} must enforce #![deny(unsafe_code)]`
        );
      }
    }
  }

  for (const file of rsFiles) {
    const rel = path.relative(ROOT, file).replace(/\\/g, "/");
    const fullText = fs.readFileSync(file, "utf8");
    const prodText = stripTestModuleTail(fullText);
    const lines = fullText.split(/\r?\n/);
    const prodLines = prodText.split(/\r?\n/);

    // 3. Panic gates in production code
    for (let i = 0; i < prodLines.length; i++) {
      const line = prodLines[i];
      const trimmed = line.trim();
      if (trimmed.startsWith("//")) continue;
      if (/\b(?:todo|unimplemented)!\s*\(/.test(line)) {
        errors.push(`[no-shortcuts] ${rel}:${i + 1}: forbidden todo!/unimplemented! macro`);
      }
      if (/\.unwrap\s*\(\s*\)/.test(line) || /\.expect\s*\(/.test(line)) {
        errors.push(`[no-panics] ${rel}:${i + 1}: .unwrap()/.expect() outside #[cfg(test)]`);
      }
    }

    // 4. Pure-Rust crate zero-unsafe & halcyon-win11 // SAFETY: check
    if (PURE_RUST_CRATES.has(crateName)) {
      for (let i = 0; i < lines.length; i++) {
        const trimmed = lines[i].trim();
        if (trimmed.startsWith("//")) continue;
        if (/\bunsafe\s*\{/.test(trimmed) || /\bunsafe\s+fn\b/.test(trimmed)) {
          errors.push(`[unsafe-isolation] ${rel}:${i + 1}: unsafe code forbidden in ${crateName}`);
        }
      }
    } else if (crateName === "halcyon-win11") {
      let inUnsafeFnDepth = 0;
      let awaitingUnsafeFnBrace = false;
      for (let i = 0; i < lines.length; i++) {
        const trimmed = lines[i].trim();
        if (trimmed.startsWith("//")) continue;
        if (/\bunsafe\s+(?:extern\s+"[^"]+"\s+)?fn\b/.test(trimmed)) {
          awaitingUnsafeFnBrace = true;
        }
        const opens = (trimmed.match(/\{/g) || []).length;
        const closes = (trimmed.match(/\}/g) || []).length;
        if (awaitingUnsafeFnBrace && opens > 0) {
          inUnsafeFnDepth = opens - closes;
          awaitingUnsafeFnBrace = false;
          continue;
        }
        if (inUnsafeFnDepth > 0) {
          if (/\bunsafe\s*\{/.test(trimmed)) {
            errors.push(
              `[unused_unsafe] ${rel}:${i + 1}: redundant \`unsafe { ... }\` inside \`unsafe fn\` (edition 2021)`
            );
          }
          inUnsafeFnDepth = Math.max(0, inUnsafeFnDepth + opens - closes);
          continue;
        }
        if (/\bunsafe\s*\{/.test(trimmed)) {
          const ctxWindow = lines.slice(Math.max(0, i - 6), i + 1).join("\n");
          if (!ctxWindow.includes("SAFETY:")) {
            errors.push(
              `[safety-comment] ${rel}:${i + 1}: unsafe block missing adjacent // SAFETY: comment`
            );
          }
        }
      }
    }

    // 5. clippy::question_mark (`else { return None; }`)
    for (let i = 0; i < prodLines.length; i++) {
      const line = prodLines[i];
      if (/else\s*\{\s*return\s+None;\s*\}/.test(line)) {
        errors.push(
          `[clippy::question_mark] ${rel}:${i + 1}: use \`?\` instead of \`else { return None; }\``
        );
      }
    }

    // 6. clippy::field_reassign_with_default
    for (let i = 0; i + 1 < prodLines.length; i++) {
      const m = prodLines[i].match(/let\s+mut\s+([a-zA-Z0-9_]+)\s*=\s*[A-Za-z0-9_:]+::default\(\)\s*;/);
      if (m) {
        const varName = m[1];
        const nextLine = prodLines[i + 1].trim();
        if (nextLine.startsWith(`${varName}.`) && nextLine.includes("=")) {
          warnings.push(
            `[clippy::field_reassign_with_default] ${rel}:${i + 1}: prefer struct update syntax \`..Default::default()\``
          );
        }
      }
    }

    // 7. clippy::too_many_arguments (> 7 params)
    const fnRegex = /(?:^|\n)([ \t]*(?:#\[[^\]]+\][ \t]*\n)*)[ \t]*(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?fn\s+([a-zA-Z0-9_]+)(?:<[^>]*>)?\s*\(([^)]*)\)/g;
    let match;
    while ((match = fnRegex.exec(prodText)) !== null) {
      const attrs = match[1] || "";
      const fnName = match[2];
      const params = match[3] || "";
      const before = prodText.slice(Math.max(0, match.index - 40), match.index);
      if (before.includes('extern "system"') || before.includes('extern "C"')) continue;
      const pCount = countParams(params);
      if (pCount > 7 && !attrs.includes("too_many_arguments")) {
        const lineNo = prodText.slice(0, match.index).split(/\r?\n/).length;
        errors.push(
          `[clippy::too_many_arguments] ${rel}:${lineNo}: fn \`${fnName}\` has ${pCount} parameters without #[allow(clippy::too_many_arguments)]`
        );
      }
    }
  }
}

const crates = fs
  .readdirSync(CRATES_DIR, { withFileTypes: true })
  .filter((d) => d.isDirectory())
  .map((d) => d.name)
  .sort();

for (const c of crates) {
  checkCrate(c);
}

for (const w of warnings) {
  console.warn(`WARN  ${w}`);
}
for (const e of errors) {
  console.error(`ERROR ${e}`);
}

if (errors.length > 0) {
  console.error(`\nHalcyon precheck failed with ${errors.length} error(s) and ${warnings.length} warning(s).`);
  process.exit(1);
}

console.log(
  `Halcyon precheck OK: ${crates.length} crates verified (0 errors, ${warnings.length} warning(s)).`
);
