#!/usr/bin/env node

import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const scriptDirectory = path.dirname(fileURLToPath(import.meta.url));
const repositoryRoot = path.resolve(scriptDirectory, "..");

function option(name, fallback) {
  const prefix = `--${name}=`;
  const inline = process.argv.slice(2).find((argument) => argument.startsWith(prefix));
  if (inline) {
    return inline.slice(prefix.length);
  }
  const index = process.argv.indexOf(`--${name}`);
  return index >= 0 ? process.argv[index + 1] : fallback;
}

function median(values) {
  const sorted = values.filter(Number.isFinite).sort((left, right) => left - right);
  if (sorted.length === 0) {
    return null;
  }
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1
    ? sorted[middle]
    : (sorted[middle - 1] + sorted[middle]) / 2;
}

function parseReport(stdout) {
  const start = stdout.indexOf("{");
  const end = stdout.lastIndexOf("}");
  if (start < 0 || end < start) {
    throw new Error(`benchmark did not return JSON:\n${stdout}`);
  }
  return JSON.parse(stdout.slice(start, end + 1));
}

const defaultDirectory = [
  path.join(os.homedir(), "图片"),
  path.join(os.homedir(), "Pictures"),
].find((candidate) => existsSync(candidate));
const directory = path.resolve(
  option("directory", defaultDirectory ?? path.join(os.homedir(), "Pictures")),
);
const executable = process.platform === "win32" ? "lumia-app.exe" : "lumia-app";
const binary = path.resolve(
  option("binary", path.join(repositoryRoot, "target", "release", executable)),
);
const runs = Number.parseInt(option("runs", "3"), 10);
const output = option("output", null);
const includeGuiStartup = process.argv.includes("--include-gui-startup");

if (!Number.isInteger(runs) || runs < 1) {
  throw new Error("--runs must be a positive integer");
}
if (!existsSync(directory)) {
  throw new Error(`benchmark directory does not exist: ${directory}`);
}
if (!existsSync(binary)) {
  throw new Error(
    `benchmark binary does not exist: ${binary}\n` +
      "Build it first with: cargo build --release -p lumia-app",
  );
}

const reports = [];
for (let run = 0; run < runs; run += 1) {
  const started = performance.now();
  const child = spawnSync(binary, ["--benchmark-images", directory], {
    cwd: repositoryRoot,
    encoding: "utf8",
    maxBuffer: 4 * 1024 * 1024,
  });
  const wallTime = performance.now() - started;
  if (child.error) {
    throw child.error;
  }
  if (child.status !== 0) {
    throw new Error(
      `benchmark run ${run + 1} failed with exit code ${child.status}\n` +
        `${child.stdout}\n${child.stderr}`,
    );
  }
  reports.push({ ...parseReport(child.stdout), wall_time_ms: wallTime });
}

let guiStartup = null;
if (includeGuiStartup) {
  const startupImage =
    option("startup-image", null) ??
    reports[0].largest_image?.path;
  const guiReports = [];
  for (let run = 0; run < runs; run += 1) {
    const child = spawnSync(binary, ["--benchmark-startup", startupImage], {
      cwd: repositoryRoot,
      encoding: "utf8",
      maxBuffer: 1024 * 1024,
    });
    if (child.error) {
      throw child.error;
    }
    if (child.status !== 0) {
      throw new Error(
        `GUI startup run ${run + 1} failed with exit code ${child.status}\n` +
          `${child.stdout}\n${child.stderr}`,
      );
    }
    guiReports.push(parseReport(child.stdout));
  }
  guiStartup = {
    image: path.resolve(startupImage),
    runs,
    median_first_image_layout_ms: median(
      guiReports.map((report) => report.first_image_layout_ms),
    ),
    samples: guiReports,
  };
}

const numericFields = [
  "process_startup_ms",
  "folder_scan_ms",
  "first_image_ms",
  "continuous_navigation_avg_ms",
  "long_browse_avg_ms",
  "peak_rss_bytes",
  "wall_time_ms",
];
const medians = Object.fromEntries(
  numericFields.map((field) => [field, median(reports.map((report) => report[field]))]),
);
const aggregate = {
  schema_version: 1,
  generated_at: new Date().toISOString(),
  executable: binary,
  directory,
  runs,
  medians,
  samples: reports,
  gui_startup: guiStartup,
};

if (output) {
  const destination = path.resolve(output);
  mkdirSync(path.dirname(destination), { recursive: true });
  writeFileSync(destination, `${JSON.stringify(aggregate, null, 2)}\n`);
}
console.log(JSON.stringify(aggregate, null, 2));
