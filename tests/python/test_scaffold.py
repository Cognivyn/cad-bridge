# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
#
# This file is part of cad-bridge (MIT OR Apache-2.0).
# See NOTICE and docs/provenance.md for project provenance.

import pathlib
import unittest


class PythonScaffoldTest(unittest.TestCase):
    def test_python_package_files_exist(self):
        root = pathlib.Path(__file__).resolve().parents[2] / "python" / "cad_bridge"
        self.assertTrue((root / "__init__.py").is_file())
        self.assertTrue((root / "py.typed").is_file())


if __name__ == "__main__":
    unittest.main()
