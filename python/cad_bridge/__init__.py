# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
#
# This file is part of cad-bridge (MIT OR Apache-2.0).
# See NOTICE and docs/provenance.md for project provenance.

"""cad-bridge: pure-Rust DWG to DXF converter with Python bindings.

The compiled extension module `cad_bridge._core` is produced by maturin from
`crates/cad-bridge-python`. Build/install it with `maturin build --release`
and `pip install dist/*.whl`, or `maturin develop` for local development.
"""

try:
    from ._core import AuditReport, __version__, audit_dwg, convert_dwg_to_dxf
except ImportError as exc:  # pragma: no cover - exercised only without the wheel
    raise ImportError(
        "cad_bridge._core is not built. Run `maturin develop` (or build a wheel "
        "with `maturin build --release` and install it) from the repository root."
    ) from exc

__all__ = ["AuditReport", "audit_dwg", "convert_dwg_to_dxf", "__version__"]
