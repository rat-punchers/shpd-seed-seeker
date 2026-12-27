//! Score the separate-wand assignment and assignments that share a reforge
//! copy. As for member stacks, use the likeliest branch: adding the estimates
//! would double-count seeds where both routes work.
use super::{Profile, equipment_probability_without_floors};
use crate::{
    catalog::ItemKind,
    query::{Requirement, SearchQuery, UpgradeRequirement, reforge_copies},
};

const BRANCH_LIMIT: usize = 64;

pub(super) fn probability(query: &SearchQuery, profile: Profile) -> f64 {
    variants(query)
        .into_iter()
        .map(|requirements| {
            let variant = SearchQuery {
                requirements,
                ..query.clone()
            };
            equipment_probability_without_floors(&variant, profile)
        })
        .fold(f64::NAN, f64::max)
}

fn variants(query: &SearchQuery) -> Vec<Vec<Requirement>> {
    let copies = reforge_copies(query);
    let mut separate = query.requirements.clone();
    for (row, &copy) in separate.iter_mut().zip(&copies) {
        row.allow_extra_copies = false;
        // A narrowed copy no longer looks bare to the resin estimator.
        if query.arcane_resin_auto && row.kind == ItemKind::Wand {
            row.exclude_resin |= copy;
            // A narrowed copy can look like the anchor on a second pass.
            // Preserve a bare anchor with an equivalent, explicit filter.
            if !copy && row.upgrade == UpgradeRequirement::Any {
                row.upgrade = UpgradeRequirement::AtLeast(0);
            }
        }
    }
    let mut branches = vec![(separate, copies)];
    // Removing a later slot leaves all earlier indices unchanged.
    for (slot, request) in query.requirements.iter().enumerate().rev() {
        if !request.allow_extra_copies {
            continue;
        }
        for branch in 0..branches.len() {
            let mut seen = Vec::new();
            for index in 0..branches[branch].0.len() {
                if branches.len() >= BRANCH_LIMIT {
                    break;
                }
                let (rows, available) = &branches[branch];
                let copy = rows[index];
                if !available[index] || seen.contains(&copy) {
                    continue;
                }
                seen.push(copy);
                let Some(shared) = intersect(rows, copy, *request) else {
                    continue;
                };
                let mut rows = rows.clone();
                let mut available = available.clone();
                rows[index] = shared;
                rows.remove(slot);
                available[index] = false;
                available.remove(slot);
                branches.push((rows, available));
            }
        }
    }
    branches.into_iter().map(|(rows, _)| rows).collect()
}

/// Copies have no local item filters beyond their identity and floor limit.
/// A named request must agree with any identity pinned by an earlier share.
fn intersect(rows: &[Requirement], copy: Requirement, request: Requirement) -> Option<Requirement> {
    if let Some(item) = request.item
        && (copy.item.is_some_and(|id| id != item)
            || copy.identity_group.is_some_and(|group| {
                rows.iter().any(|row| {
                    row.identity_group == Some(group) && row.item.is_some_and(|id| id != item)
                })
            }))
    {
        return None;
    }
    Some(Requirement {
        item: copy.item.or(request.item),
        identity_group: copy.identity_group,
        max_depth: copy.max_depth.into_iter().chain(request.max_depth).min(),
        allow_extra_copies: false,
        exclude_resin: copy.exclude_resin,
        ..request
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{catalog::ItemId, json_query, probability::estimate_match_probability};

    fn stack() -> SearchQuery {
        json_query::decode(
            r#"{"max_depth":19,"requirements":[
                {"item":"wand_disintegration","upgrade":4},
                {"item":"wand_disintegration"},{"item":"wand_disintegration"}]}"#,
        )
        .unwrap()
    }

    fn flexible() -> Requirement {
        Requirement {
            upgrade: UpgradeRequirement::AtLeast(1),
            allow_extra_copies: true,
            ..Requirement::any(ItemKind::Wand)
        }
    }

    #[test]
    fn estimate_uses_the_best_of_the_two_routes() {
        let mut query = stack();
        query.requirements.push(flexible());
        let estimate = estimate_match_probability(&query);
        query.requirements[3].allow_extra_copies = false;
        let separate = estimate_match_probability(&query);
        query.requirements.pop();
        query.requirements[1].upgrade = UpgradeRequirement::AtLeast(1);
        let shared = estimate_match_probability(&query);
        assert!(shared > 0.0 && separate > 0.0);
        assert!((estimate - shared.max(separate)).abs() < 1e-15);
    }

    #[test]
    fn each_copy_can_be_shared_once_with_compatible_filters_only() {
        let mut query = stack();
        query.requirements.remove(2);
        query.requirements[1].max_depth = Some(6);
        query.arcane_resin_auto = true;
        query.requirements.extend([flexible(), flexible()]);
        let branches = variants(&query);
        assert!(branches.iter().any(|rows| rows.len() == 3));
        for branch in branches {
            assert!(branch.len() >= 3);
            assert!(branch[1].exclude_resin);
            assert_eq!(branch[1].max_depth, Some(6));
            assert_eq!(branch[0], query.requirements[0]);
        }
        query.requirements[2].item = Some(ItemId::WandFrost);
        query.requirements.pop();
        assert_eq!(variants(&query).len(), 1);
    }
}
