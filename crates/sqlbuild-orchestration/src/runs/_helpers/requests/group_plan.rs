//! A plan of a group freezes each member as the group's run builds it, so the preview never merges the members' settings.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::credentials::models::AuditContext;
use crate::declarations::main::frozen_definitions::frozen_definitions;
use crate::platform::models::{PlanMember, PlanRequest};
use crate::runs::_helpers::lifecycle::publications::current_publication;
use crate::runs::_helpers::requests::adhoc::frozen_publication_request;
use crate::runs::_helpers::requests::prepared_calls::off_worker;
use crate::runs::models::{AdhocCheckRequest, FrozenAdhoc, FrozenPlan, RunRequest};
use crate::runs::types::CommandPlanner;
use crate::store::errors::ControlError;
use crate::store::models::ControlTransaction;

/// The frozen command; for a command naming one group, its members frozen one by one in the group's order, with their nodes, writers and jobs together.
pub(in crate::runs) async fn frozen_plan(
    transaction: ControlTransaction,
    (context, planner): (&AuditContext, &dyn CommandPlanner),
    (location_id, target, request): (Uuid, &str, &PlanRequest),
) -> Result<(ControlTransaction, FrozenPlan), ControlError> {
    let check = |command: &[String]| AdhocCheckRequest {
        location_id,
        target: target.to_owned(),
        command: command.to_vec(),
        priority: 0,
    };
    let (transaction, current) =
        current_publication(transaction, planner, (location_id, target)).await?;
    let (snapshot, publication) = current
        .ok_or_else(|| ControlError::Invalid("this target has no publication yet".into()))?;
    let snapshot_id = snapshot.snapshot_id;
    let command = request.command.clone();
    let Some((group, commands)) = off_worker(&publication.prepared, move |prepared| {
        prepared.group_member_commands(&command)
    })
    .await?
    .map_err(ControlError::Invalid)?
    else {
        let (transaction, frozen) = frozen_publication_request(
            transaction,
            context,
            (snapshot_id, &publication),
            (&check(&request.command), request.request_id),
        )
        .await?;
        let FrozenAdhoc { verb, request, .. } = frozen.map_err(ControlError::Invalid)?;
        let plan = FrozenPlan {
            verb,
            request,
            members: Vec::new(),
        };
        return Ok((transaction, plan));
    };
    let (mut transaction, mut definitions) = frozen_definitions(transaction, [snapshot_id]).await?;
    let stages: BTreeMap<String, u32> = definitions
        .take(snapshot_id)?
        .groups
        .get(&group)
        .map(|group| member_stages(&group.jobs))
        .unwrap_or_default();
    let mut together: Option<(String, RunRequest)> = None;
    let mut members: Vec<PlanMember> = Vec::new();
    for (job, command) in commands {
        let frozen;
        (transaction, frozen) = frozen_publication_request(
            transaction,
            context,
            (snapshot_id, &publication),
            (&check(&command), request.request_id),
        )
        .await?;
        let FrozenAdhoc {
            verb,
            request: member,
            ..
        } = frozen.map_err(|refusal| ControlError::Invalid(format!("{job}: {refusal}")))?;
        members.push(PlanMember {
            stage: stages.get(&job).copied().unwrap_or_default(),
            job,
            selection: member.selection.clone(),
            jobs: member.jobs.clone(),
        });
        together = Some(match together {
            None => (verb, member),
            Some((verb, mut all)) => {
                all.selection.extend(member.selection);
                all.write_set.extend(member.write_set);
                all.jobs.extend(member.jobs);
                (verb, all)
            }
        });
    }
    members.sort_by(|left, right| (left.stage, &left.job).cmp(&(right.stage, &right.job)));
    let (verb, request) = together
        .ok_or_else(|| ControlError::Invalid(format!("no member of {group} selects a node")))?;
    Ok((
        transaction,
        FrozenPlan {
            verb,
            request,
            members,
        },
    ))
}

/// Each member's stage: 0 when it waits for no other member, else one more than the latest stage it waits for.
fn member_stages(waits: &BTreeMap<String, BTreeSet<String>>) -> BTreeMap<String, u32> {
    let mut stages: BTreeMap<String, u32> = BTreeMap::new();
    loop {
        let known = stages.len();
        for (member, upstream) in waits {
            if stages.contains_key(member) {
                continue;
            }
            let upstream: Option<Vec<u32>> = upstream
                .iter()
                .map(|name| stages.get(name).copied())
                .collect();
            if let Some(upstream) = upstream {
                let stage = upstream.into_iter().max().map_or(0, |stage| stage + 1);
                stages.insert(member.clone(), stage);
            }
        }
        if stages.len() == known {
            return stages;
        }
    }
}
