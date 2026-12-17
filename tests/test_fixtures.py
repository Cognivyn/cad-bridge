# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
#
# This file is part of cad-bridge (MIT OR Apache-2.0).
# See NOTICE and docs/provenance.md for project provenance.

"""Integration tests: convert every fixture with the CLI and audit the DXF
with ezdxf. Requires ezdxf (`pip install ezdxf`)."""

import glob
import json
import os
import pathlib
import subprocess
import sys

import pytest

ROOT = pathlib.Path(__file__).resolve().parents[1]
FIXTURES = sorted(glob.glob(str(ROOT / "fixtures" / "*.dwg")))


def cli():
    for profile in ("release", "debug"):
        exe = ROOT / "target" / profile / ("cad-bridge.exe" if os.name == "nt" else "cad-bridge")
        if exe.is_file():
            return str(exe)
    subprocess.run(["cargo", "build", "--release", "-p", "cad-bridge-cli"], cwd=ROOT, check=True)
    return cli()


if not FIXTURES:
    pytest.skip(
        "no fixtures/*.dwg found; place license-cleared DWG files in fixtures/ to run these tests",
        allow_module_level=True,
    )


@pytest.mark.parametrize("fixture", FIXTURES, ids=lambda p: pathlib.Path(p).stem)
def test_convert_and_audit(fixture, tmp_path):
    import ezdxf

    name = pathlib.Path(fixture).stem
    out_dxf = tmp_path / f"{name}.dxf"
    res = subprocess.run(
        [cli(), "convert", fixture, "--dxf", str(out_dxf), "--audit"],
        capture_output=True,
        text=True,
    )
    assert res.returncode == 0, res.stderr
    report = json.loads(res.stdout)
    assert report["missing_owner_handles"] == []
    assert report["repaired"] + report["abstained_ambiguous"] + report["abstained_no_parent"] == report["scanned"]

    doc = ezdxf.readfile(str(out_dxf))
    auditor = doc.audit()
    assert len(auditor.errors) == 0, [e.message for e in auditor.errors]
    assert len(auditor.fixes) == 0, [f.message for f in auditor.fixes]


def test_cli_exit_codes(tmp_path):
    exe = cli()
    # 3 = I/O error
    assert subprocess.run([exe, "info", str(tmp_path / "missing.dwg")], capture_output=True).returncode == 3
    # 1 = parse error
    bad = tmp_path / "bad.dwg"
    bad.write_bytes(b"not a dwg file at all")
    assert subprocess.run([exe, "convert", str(bad)], capture_output=True).returncode == 1
    # --pdf returns Unsupported
    res = subprocess.run([exe, "convert", FIXTURES[0], "--pdf", "out.pdf"], capture_output=True, text=True)
    assert res.returncode == 1
    assert "Unsupported" in res.stderr
    # info succeeds and prints version
    res = subprocess.run([exe, "info", FIXTURES[0]], capture_output=True, text=True)
    assert res.returncode == 0
    assert "version:" in res.stdout
    assert "sections:" in res.stdout
    # info --json is machine-readable
    res = subprocess.run([exe, "info", FIXTURES[0], "--json"], capture_output=True, text=True)
    assert res.returncode == 0
    info = json.loads(res.stdout)
    assert info["version"].startswith("AC")
    assert info["release"].startswith("R")
    assert isinstance(info["sections"], list)
    assert info["objects"]["total"] >= 0
    # audit --json prints the same JSON report
    res = subprocess.run([exe, "audit", FIXTURES[0], "--json"], capture_output=True, text=True)
    assert res.returncode in (0, 2), res.stderr
    report = json.loads(res.stdout)
    assert "missing_owner_handles" in report
    # convert --audit without --dxf keeps stdout a clean DXF stream
    res = subprocess.run([exe, "convert", FIXTURES[0], "--audit"], capture_output=True, text=True)
    assert res.returncode in (0, 2), res.stderr
    assert res.stdout.startswith("0\nSECTION\n")
    json.loads(res.stderr)
