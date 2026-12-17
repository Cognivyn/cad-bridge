// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.
//
// Install the lefthook git hooks (run automatically by `bun install`).
// If a global core.hooksPath is configured, lefthook refuses to install by
// default; pin this repository to `.git/hooks` locally and force-install there
// so the global hook directory is never modified.

import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { join } from "node:path";

function git(args: string[]): { ok: boolean; out: string } {
  const result = spawnSync("git", args, { encoding: "utf8" });
  return { ok: result.status === 0, out: (result.stdout ?? "").trim() };
}

if (git(["rev-parse", "--is-inside-work-tree"]).out !== "true") {
  process.exit(0);
}

const root = git(["rev-parse", "--show-toplevel"]).out;
const effective = git(["config", "--get", "core.hooksPath"]).out;
const custom = effective !== "" && effective !== ".git/hooks";
if (custom) {
  git(["config", "--local", "core.hooksPath", ".git/hooks"]);
}

const binName = process.platform === "win32" ? "lefthook.exe" : "lefthook";
const localBin = join(root, "node_modules", ".bin", binName);
const bin = existsSync(localBin) ? localBin : "lefthook";
const args = ["install"];
if (custom || effective === ".git/hooks") {
  args.push("--force");
}
const result = spawnSync(bin, args, { stdio: "inherit" });
process.exit(result.status ?? 1);
