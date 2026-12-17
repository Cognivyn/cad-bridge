// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

//! BRMR — Back-Reference Mirror Recovery (see `docs/brmr.md`).

use std::collections::HashMap;

use crate::document::{Document, ObjectKind};

/// Audit report produced by [`recover_orphan_owners`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BrmrReport {
    /// Objects with a missing (`None` or 0) owner handle that were examined.
    pub scanned: usize,
    /// Objects whose owner was recovered from exactly one back-reference.
    pub repaired: usize,
    /// Objects left alone because more than one parent listed them.
    pub abstained_ambiguous: usize,
    /// Objects left alone because no parent listed them.
    pub abstained_no_parent: usize,
}

impl BrmrReport {
    /// True when nothing was repaired and nothing abstained.
    pub fn is_clean(&self) -> bool {
        self.repaired == 0 && self.abstained_ambiguous == 0 && self.abstained_no_parent == 0
    }
}

/// Recover missing owner handles (`330`) from parents' soft-owner (`350`) and
/// hard-owner (`360`) lists.
///
/// Rules (docs/brmr.md):
/// 1. Build `back_refs[child] = [parents]` from every object's `back_refs`.
/// 2. For each object whose owner is `None` or `0`:
///    - exactly one parent → set owner to it (`repaired`),
///    - zero parents → abstain (`abstained_no_parent`),
///    - more than one parent → abstain (`abstained_ambiguous`).
/// 3. Never modify objects whose owner is already set.
pub fn recover_orphan_owners(doc: &mut Document) -> BrmrReport {
    let mut back_refs: HashMap<u64, Vec<u64>> = HashMap::new();
    for obj in &doc.objects {
        for &child in &obj.back_refs {
            if child == 0 || child == obj.handle {
                // A self-loop can never be a meaningful parent link; still
                // recorded, so an object that only lists itself abstains as
                // ambiguous rather than being repaired to itself.
            }
            back_refs.entry(child).or_default().push(obj.handle);
        }
    }

    let mut report = BrmrReport::default();
    for obj in &mut doc.objects {
        let missing = match obj.owner {
            None => true,
            Some(0) => true,
            Some(_) => false,
        };
        if !missing {
            continue;
        }
        report.scanned += 1;
        let parents = back_refs.get(&obj.handle).map(Vec::as_slice).unwrap_or(&[]);
        match parents {
            [] => report.abstained_no_parent += 1,
            [parent] => {
                if *parent == obj.handle {
                    // Self-reference is not a valid repair.
                    report.abstained_ambiguous += 1;
                } else {
                    obj.owner = Some(*parent);
                    report.repaired += 1;
                }
            }
            _ => report.abstained_ambiguous += 1,
        }
    }
    report
}

/// True when the object is an entity (used by the invariant helper).
pub fn is_entity(obj: &crate::document::Object) -> bool {
    matches!(obj.kind, ObjectKind::Entity(_))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Object;

    fn obj(handle: u64, owner: Option<u64>, back_refs: &[u64]) -> Object {
        Object {
            handle,
            owner,
            back_refs: back_refs.to_vec(),
            kind: ObjectKind::Unknown {
                type_num: 0,
                name: "TEST".into(),
            },
        }
    }

    #[test]
    fn chain_repairs_single_parent() {
        // 1 -> 2 -> 3, with 2 and 3 missing owners; 1 already has an owner.
        let mut doc = Document {
            version: None,
            objects: vec![
                obj(1, Some(99), &[2]),
                obj(2, None, &[3]),
                obj(3, Some(0), &[]),
            ],
        };
        let report = recover_orphan_owners(&mut doc);
        assert_eq!(report.scanned, 2);
        assert_eq!(report.repaired, 2);
        assert_eq!(report.abstained_ambiguous, 0);
        assert_eq!(report.abstained_no_parent, 0);
        assert_eq!(doc.objects[1].owner, Some(1));
        assert_eq!(doc.objects[2].owner, Some(2));
    }

    #[test]
    fn diamond_abstains_ambiguous() {
        // 1 and 2 both list child 3; 3 has no owner.
        let mut doc = Document {
            version: None,
            objects: vec![
                obj(1, Some(99), &[3]),
                obj(2, Some(98), &[3]),
                obj(3, None, &[]),
            ],
        };
        let report = recover_orphan_owners(&mut doc);
        assert_eq!(report.scanned, 1);
        assert_eq!(report.repaired, 0);
        assert_eq!(report.abstained_ambiguous, 1);
        assert_eq!(doc.objects[2].owner, None);
    }

    #[test]
    fn no_parent_abstains() {
        let mut doc = Document {
            version: None,
            objects: vec![obj(1, None, &[])],
        };
        let report = recover_orphan_owners(&mut doc);
        assert_eq!(report.abstained_no_parent, 1);
        assert_eq!(report.repaired, 0);
        assert_eq!(doc.objects[0].owner, None);
    }

    #[test]
    fn cycle_and_self_loop() {
        // 1 -> 2, 2 -> 1 (cycle), 3 lists itself.
        let mut doc = Document {
            version: None,
            objects: vec![obj(1, None, &[2]), obj(2, None, &[1]), obj(3, None, &[3])],
        };
        let report = recover_orphan_owners(&mut doc);
        // 1 has parent 2, 2 has parent 1: both repaired (single parent each).
        // 3's only parent is itself: abstain.
        assert_eq!(report.repaired, 2);
        assert_eq!(report.abstained_ambiguous, 1);
        assert_eq!(doc.objects[0].owner, Some(2));
        assert_eq!(doc.objects[1].owner, Some(1));
        assert_eq!(doc.objects[2].owner, None);
    }

    #[test]
    fn already_set_owner_is_never_modified() {
        let mut doc = Document {
            version: None,
            objects: vec![obj(1, Some(9), &[2]), obj(2, Some(0), &[])],
        };
        let report = recover_orphan_owners(&mut doc);
        assert_eq!(report.scanned, 1);
        assert_eq!(report.repaired, 1);
        assert_eq!(doc.objects[0].owner, Some(9));
        assert_eq!(doc.objects[1].owner, Some(1));
    }

    #[test]
    fn invariant_after_repair() {
        let mut doc = Document {
            version: None,
            objects: vec![
                obj(1, Some(0), &[2, 3]),
                obj(2, None, &[]),
                obj(3, None, &[]),
            ],
        };
        recover_orphan_owners(&mut doc);
        // Every 350/360 entry (back_refs) has a matching 330 (owner) in the
        // referenced child.
        for parent in &doc.objects {
            for &child in &parent.back_refs {
                let child_obj = doc.objects.iter().find(|o| o.handle == child).unwrap();
                assert_eq!(child_obj.owner, Some(parent.handle));
            }
        }
    }
}
