# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
#
# This file is part of cad-bridge (MIT OR Apache-2.0).
# See NOTICE and docs/provenance.md for project provenance.

"""Type stubs for the compiled `cad_bridge._core` extension."""

__version__: str

class AuditReport:
    """BRMR owner-handle audit report."""

    scanned: int
    repaired: int
    abstained_ambiguous: int
    abstained_no_parent: int
    missing_owner_handles: list[str]
    def to_dict(self) -> dict[str, object]: ...
    def __repr__(self) -> str: ...

def convert_dwg_to_dxf(data: bytes) -> bytes: ...
def audit_dwg(data: bytes) -> AuditReport: ...
