# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
#
# This file is part of cad-bridge (MIT OR Apache-2.0).
# See NOTICE and docs/provenance.md for project provenance.

import pathlib


def test_python_package_files_exist():
    root = pathlib.Path(__file__).resolve().parents[2] / "python" / "cad_bridge"
    assert (root / "__init__.py").is_file()
    assert (root / "py.typed").is_file()
