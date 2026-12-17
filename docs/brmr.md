# BRMR — Back-Reference Mirror Recovery

Some DWG files in the wild carry objects whose owner handle (DXF group `330`)
is missing or zero, even though other objects still list them in their
soft-owner (`350`) or hard-owner (`360`) lists. DXF consumers such as `ezdxf`
warn about the resulting dangling ownership.

BRMR reconstructs the missing `330` values from the reverse edges, and
**abstains** whenever the answer is not unique.

## Rule

1. Build `back_refs: HashMap<Handle, Vec<Handle>>` from every object's `350`
   (soft owner) and `360` (hard owner) lists. Each listed child handle maps to
   the parent handle that lists it.
2. For each object whose owner handle (`330`) is `None` or `0`:
   - exactly **one** parent in `back_refs[obj.handle]` → set owner to that
     parent and count `repaired`;
   - **zero** parents → abstain, count `abstained_no_parent`;
   - **more than one** parent → abstain, count `abstained_ambiguous`.
3. Never modify objects whose owner is already set.

Every scanned object increments `scanned`.

## Why abstain on ambiguous

A wrong owner is worse than a missing owner: it silently re-parents geometry
into the wrong block or layout, and downstream tools cannot detect it. An
absent owner is visible (the audit reports the handle) and the source file
itself is ambiguous. BRMR therefore never guesses between two candidate
parents.

## Report format

```rust
pub struct BrmrReport {
    pub scanned: usize,
    pub repaired: usize,
    pub abstained_ambiguous: usize,
    pub abstained_no_parent: usize,
}
```

The CLI prints the report as JSON with `--audit`, and the Node/Python bindings
expose it as `AuditReport` / `audit_dwg`.

## DXF output

The DXF writer emits group `330` from the BRMR-repaired owner handle. If the
owner is still `None` after BRMR, it writes `330` as `0` and records the object
handle in the audit report.
