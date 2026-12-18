# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
#
# This file is part of cad-bridge (MIT OR Apache-2.0).
# See NOTICE and docs/provenance.md for project provenance.

"""Binding tests for the built PyO3 extension (`cad_bridge._core`).

Build the wheel with `maturin build --release` and install it, or run
`maturin develop`. When the extension is not built these tests skip cleanly.
"""

import glob
import pathlib
import struct
import unittest

try:
    import cad_bridge
except ImportError:  # pragma: no cover - extension not built
    cad_bridge = None

ROOT = pathlib.Path(__file__).resolve().parents[2]


def minimal_r13() -> bytes:
    """Minimal valid R13 (AC1012) DWG: magic + one empty Handles section."""
    buf = bytearray(0x22)
    buf[0:6] = b"AC1012"
    struct.pack_into("<I", buf, 0x15, 1)
    struct.pack_into("<BII", buf, 0x19, 2, 0x22, 0)
    return bytes(buf)


@unittest.skipIf(cad_bridge is None, "cad_bridge extension is not built")
class PythonBindingTest(unittest.TestCase):
    def test_version(self):
        self.assertEqual(cad_bridge.__version__, "0.1.0")

    def test_convert_dwg_to_dxf(self):
        dxf = cad_bridge.convert_dwg_to_dxf(minimal_r13())
        self.assertIsInstance(dxf, bytes)
        self.assertTrue(dxf.startswith(b"0\nSECTION\n"))
        self.assertIn(b"AC1012", dxf)

    def test_audit_dwg(self):
        report = cad_bridge.audit_dwg(minimal_r13())
        self.assertIsInstance(report, cad_bridge.AuditReport)
        self.assertEqual(report.scanned, 0)
        self.assertEqual(report.repaired, 0)
        self.assertEqual(report.abstained_ambiguous, 0)
        self.assertEqual(report.abstained_no_parent, 0)
        self.assertEqual(report.missing_owner_handles, [])
        self.assertIn("AuditReport(", repr(report))
        self.assertEqual(
            report.to_dict(),
            {
                "scanned": 0,
                "repaired": 0,
                "abstained_ambiguous": 0,
                "abstained_no_parent": 0,
                "missing_owner_handles": [],
            },
        )

    def test_invalid_input_raises(self):
        with self.assertRaises(ValueError):
            cad_bridge.convert_dwg_to_dxf(b"not a dwg")
        with self.assertRaises(ValueError):
            cad_bridge.audit_dwg(b"not a dwg")

    def test_fixtures(self):
        for fixture in sorted(glob.glob(str(ROOT / "fixtures" / "*.dwg"))):
            with self.subTest(fixture=pathlib.Path(fixture).name):
                data = pathlib.Path(fixture).read_bytes()
                dxf = cad_bridge.convert_dwg_to_dxf(data)
                self.assertGreater(len(dxf), 0)
                report = cad_bridge.audit_dwg(data)
                self.assertIsInstance(report.missing_owner_handles, list)


if __name__ == "__main__":
    unittest.main()
