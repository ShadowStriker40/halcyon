#!/usr/bin/env node
/**
 * Halcyon Cortex — Zero-Dependency Rust & WGSL AST/Symbol Indexer
 *
 * Scans `halcyon/crates/*`, extracts exact public Rust & WGSL API signatures,
 * module trees, LOC counts, and cross-crate dependency edges, and generates:
 *   - `.wiki/CODE_GRAPH.md`
 *   - `.wiki/crates/<crate-name>.md`
 *
 * Usage:
 *   node scripts/sync-cortex.mjs           # Regenerate Cortex API cards
 *   node scripts/sync-cortex.mjs --check   # Exit 1 if cards are stale (CI gate)
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ROOT = path.resolve(__dirname, "..");
const CRATES_DIR = path.join(ROOT, "crates");
const WIKI_DIR = path.join(ROOT, ".wiki");
const WIKI_CRATES_DIR = path.join(WIKI_DIR, "crates");
const CHECK_MODE = process.argv.includes("--check");

function walkFiles(dir, exts) {
  const results = [];
  if (!fs.existsSync(dir)) return results;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "target" || entry.name === ".git") continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      results.push(...walkFiles(full, exts));
    } else if (exts.some((ext) => entry.name.endsWith(ext))) {
      results.push(full);
    }
  }
  return results.sort((a, b) => a.localeCompare(b));
}

function parseCargoDeps(cargoTomlPath) {
  const content = fs.readFileSync(cargoTomlPath, "utf8");
  const nameMatch = content.match(/^name\s*=\s*"([^"]+)"/m);
  const descMatch = content.match(/^description\s*=\s*"([^"]+)"/m);
  const internalDeps = new Set();
  const externalDeps = new Set();

  let inDeps = false;
  for (const rawLine of content.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (line.startsWith("[")) {
      inDeps = /^\[(.*dependencies)\]$/.test(line);
      continue;
    }
    if (!inDeps || !line || line.startsWith("#")) continue;
    const depMatch = line.match(/^([a-zA-Z0-9_-]+)(?:\.[a-zA-Z0-9_-]+)?\s*=/);
    if (!depMatch) continue;
    const dep = depMatch[1];
    if (dep.startsWith("halcyon-")) {
      internalDeps.add(dep);
    } else {
      externalDeps.add(dep);
    }
  }

  return {
    name: nameMatch ? nameMatch[1] : path.basename(path.dirname(cargoTomlPath)),
    description: descMatch ? descMatch[1] : "",
    internalDeps: [...internalDeps].sort(),
    externalDeps: [...externalDeps].sort(),
  };
}

function extractRustApi(filePath, relPath) {
  const content = fs.readFileSync(filePath, "utf8");
  const lines = content.split(/\r?\n/);
  const items = [];
  let inTestMod = false;

  for (let i = 0; i < lines.length; i++) {
    const trimmed = lines[i].trim();
    if (trimmed.startsWith("#[cfg(test)]")) {
      inTestMod = true;
      continue;
    }
    if (inTestMod && /^mod\s+tests\b/.test(trimmed)) {
      break;
    }

    if (/^pub\s+mod\s+[a-zA-Z0-9_]+/.test(trimmed)) {
      items.push({ kind: "mod", line: i + 1, sig: trimmed.replace(/\{.*$/, "").trim() });
      continue;
    }

    if (/^pub(\([^)]+\))?\s+(struct|enum|trait|type|const)\s+/.test(trimmed)) {
      const sigLines = [trimmed];
      if (trimmed.includes("{") && !trimmed.includes("}")) {
        let depth = (trimmed.match(/\{/g) || []).length - (trimmed.match(/\}/g) || []).length;
        let j = i + 1;
        let capturedFields = 0;
        while (j < lines.length && depth > 0 && capturedFields < 24) {
          const fl = lines[j].trim();
          depth += (fl.match(/\{/g) || []).length - (fl.match(/\}/g) || []).length;
          if (
            fl &&
            !fl.startsWith("//") &&
            !fl.startsWith("#[") &&
            depth > 0
          ) {
            sigLines.push("  " + fl);
            capturedFields++;
          }
          j++;
        }
        sigLines.push(depth > 0 ? "  // ... }" : "}");
      }
      items.push({ kind: "type", line: i + 1, sig: sigLines.join("\n") });
      continue;
    }

    if (/^pub(\([^)]+\))?\s+(async\s+)?(unsafe\s+)?fn\s+/.test(trimmed)) {
      let sig = trimmed;
      let j = i + 1;
      while (!sig.includes("{") && !sig.includes(";") && j < lines.length && j < i + 8) {
        sig += " " + lines[j].trim();
        j++;
      }
      sig = sig.replace(/\s*\{[\s\S]*$/, "").replace(/\s+/g, " ").trim();
      items.push({ kind: "fn", line: i + 1, sig });
    }
  }

  return { relPath, loc: lines.length, items };
}

function extractWgslApi(filePath, relPath) {
  const content = fs.readFileSync(filePath, "utf8");
  const lines = content.split(/\r?\n/);
  const items = [];

  for (let i = 0; i < lines.length; i++) {
    const trimmed = lines[i].trim();
    if (/^struct\s+[a-zA-Z0-9_]+/.test(trimmed)) {
      const sigLines = [trimmed];
      let j = i + 1;
      while (j < lines.length && !lines[j].includes("}")) {
        const fl = lines[j].trim();
        if (fl && !fl.startsWith("//")) sigLines.push("  " + fl);
        j++;
      }
      sigLines.push("}");
      items.push({ kind: "wgsl-struct", line: i + 1, sig: sigLines.join("\n") });
    } else if (/^@(vertex|fragment|compute)/.test(trimmed)) {
      const nextLine = (lines[i + 1] || "").trim().replace(/\{.*$/, "").trim();
      items.push({ kind: "wgsl-entry", line: i + 1, sig: `${trimmed} ${nextLine}` });
    } else if (/^fn\s+[a-zA-Z0-9_]+/.test(trimmed)) {
      items.push({ kind: "wgsl-fn", line: i + 1, sig: trimmed.replace(/\{.*$/, "").trim() });
    }
  }

  return { relPath, loc: lines.length, items };
}

function writeOrCheck(targetPath, nextContent, driftList) {
  const normalized = nextContent.replace(/\r\n/g, "\n");
  if (CHECK_MODE) {
    if (!fs.existsSync(targetPath)) {
      driftList.push(`MISSING: ${path.relative(ROOT, targetPath)}`);
      return;
    }
    const existing = fs.readFileSync(targetPath, "utf8").replace(/\r\n/g, "\n");
    if (existing !== normalized) {
      driftList.push(`STALE: ${path.relative(ROOT, targetPath)}`);
    }
    return;
  }
  fs.mkdirSync(path.dirname(targetPath), { recursive: true });
  fs.writeFileSync(targetPath, normalized, "utf8");
}

function main() {
  const driftList = [];
  if (!fs.existsSync(CRATES_DIR)) {
    console.error("No crates/ directory found at", CRATES_DIR);
    process.exit(1);
  }

  const crateDirs = fs
    .readdirSync(CRATES_DIR, { withFileTypes: true })
    .filter((d) => d.isDirectory() && fs.existsSync(path.join(CRATES_DIR, d.name, "Cargo.toml")))
    .map((d) => d.name)
    .sort();

  const crateSummaries = [];
  let grandTotalLoc = 0;
  let grandTotalFiles = 0;

  for (const dirName of crateDirs) {
    const cratePath = path.join(CRATES_DIR, dirName);
    const meta = parseCargoDeps(path.join(cratePath, "Cargo.toml"));
    const rsFiles = walkFiles(path.join(cratePath, "src"), [".rs"]);
    const wgslFiles = walkFiles(cratePath, [".wgsl"]);

    const parsedFiles = [
      ...rsFiles.map((f) => extractRustApi(f, path.relative(cratePath, f).replace(/\\/g, "/"))),
      ...wgslFiles.map((f) => extractWgslApi(f, path.relative(cratePath, f).replace(/\\/g, "/"))),
    ];

    const crateLoc = parsedFiles.reduce((acc, f) => acc + f.loc, 0);
    grandTotalLoc += crateLoc;
    grandTotalFiles += parsedFiles.length;

    crateSummaries.push({
      ...meta,
      dirName,
      fileCount: parsedFiles.length,
      loc: crateLoc,
      parsedFiles,
    });

    const depLinks = meta.internalDeps.length
      ? meta.internalDeps.map((d) => `[[${d}]]`).join(", ")
      : "None (leaf crate)";

    const cardLines = [
      "---",
      `title: "${meta.name} API Card"`,
      "type: crate-api",
      "generated_by: scripts/sync-cortex.mjs",
      `crate: ${meta.name}`,
      `files: ${parsedFiles.length}`,
      `loc: ${crateLoc}`,
      "---",
      "",
      `# \`${meta.name}\` — Public API & Symbol Card`,
      "",
      `> ${meta.description || "Halcyon workspace crate."}`,
      `> **Internal Dependencies:** ${depLinks}`,
      `> **External Dependencies:** ${meta.externalDeps.length ? meta.externalDeps.map((d) => `\`${d}\``).join(", ") : "None"}`,
      `> **Size:** ${parsedFiles.length} files, ${crateLoc} LOC | Back to [[CODE_GRAPH]] & [[index]]`,
      "",
      "## File & Public Symbol Inventory",
      "",
    ];

    for (const pf of parsedFiles) {
      cardLines.push(`### \`crates/${dirName}/${pf.relPath}\` (${pf.loc} LOC)`);
      if (pf.items.length === 0) {
        cardLines.push("- *(No top-level public items exported)*", "");
        continue;
      }
      const codeLang = pf.relPath.endsWith(".wgsl") ? "wgsl" : "rust";
      cardLines.push("```" + codeLang);
      for (const item of pf.items) {
        cardLines.push(`// L${item.line}`);
        cardLines.push(item.sig);
      }
      cardLines.push("```", "");
    }

    writeOrCheck(path.join(WIKI_CRATES_DIR, `${meta.name}.md`), cardLines.join("\n"), driftList);
  }

  const graphLines = [
    "---",
    'title: "Halcyon Code Graph & LOC Ledger"',
    "type: summary",
    "generated_by: scripts/sync-cortex.mjs",
    `total_crates: ${crateSummaries.length}`,
    `total_files: ${grandTotalFiles}`,
    `total_loc: ${grandTotalLoc}`,
    "---",
    "",
    "# Halcyon Code Graph & Workspace Ledger",
    "",
    "> Auto-generated by `node scripts/sync-cortex.mjs`. Read this + the relevant `crates/<name>.md` API card before reading raw `.rs` files.",
    `> **Workspace Totals:** **${crateSummaries.length} crates** | **${grandTotalFiles} source/shader files** | **${grandTotalLoc} LOC**`,
    "",
    "## Crate Matrix",
    "",
    "| Crate | API Card | Files | LOC | Internal Dependencies | Role |",
    "| --- | --- | ---: | ---: | --- | --- |",
  ];

  for (const c of crateSummaries) {
    const deps = c.internalDeps.length ? c.internalDeps.map((d) => `\`${d}\``).join(", ") : "—";
    graphLines.push(
      `| \`${c.name}\` | [[${c.name}]] | ${c.fileCount} | ${c.loc} | ${deps} | ${c.description} |`
    );
  }

  graphLines.push("", "## Crate Dependency Graph", "", "```mermaid", "flowchart LR");
  for (const c of crateSummaries) {
    const id = c.name.replace(/-/g, "_");
    graphLines.push(`    ${id}["${c.name} (${c.loc} LOC)"]`);
  }
  for (const c of crateSummaries) {
    const fromId = c.name.replace(/-/g, "_");
    for (const dep of c.internalDeps) {
      const toId = dep.replace(/-/g, "_");
      graphLines.push(`    ${fromId} --> ${toId}`);
    }
  }
  graphLines.push("```", "");

  writeOrCheck(path.join(WIKI_DIR, "CODE_GRAPH.md"), graphLines.join("\n"), driftList);

  if (CHECK_MODE) {
    if (driftList.length > 0) {
      console.error("Cortex drift detected! Run `node scripts/sync-cortex.mjs`:\n" + driftList.join("\n"));
      process.exit(1);
    }
    console.log(`Cortex check passed: ${crateSummaries.length} crates, ${grandTotalFiles} files, ${grandTotalLoc} LOC.`);
  } else {
    console.log(`Synced Halcyon Cortex: ${crateSummaries.length} crates, ${grandTotalFiles} files, ${grandTotalLoc} LOC.`);
  }
}

main();
