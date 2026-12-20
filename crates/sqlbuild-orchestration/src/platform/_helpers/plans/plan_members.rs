//! A group plan holds one plan per member; its reads name the member, and every other plan's reads name none.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use sqlbuild_core::plan_display::main::plan_summary::plan_summary;
use sqlbuild_core::redaction::main::redact_error_text::redact_error_text;

use crate::platform::constants::{PLAN_MEMBER_DIFF_SEPARATOR, PLAN_MEMBERS_KEY};
use crate::platform::models::PlanMember;
use crate::runs::models::RunCommand;
use dagnet_store::store::errors::ControlError;

/// The plan `member` names in a group plan, or the plan itself when it is not one; `None` for a member the group plan lacks.
pub(crate) fn member_plan(
    document: Value,
    member: Option<&str>,
) -> Result<Option<Value>, ControlError> {
    match (
        document.get(PLAN_MEMBERS_KEY).and_then(Value::as_array),
        member,
    ) {
        (None, None) => Ok(Some(document)),
        (None, Some(_)) => Err(ControlError::Invalid(
            "only a job group's plan has members; leave member out".into(),
        )),
        (Some(_), None) => Err(ControlError::Invalid(
            "a job group's plan holds one plan per member; name the member".into(),
        )),
        (Some(members), Some(member)) => Ok(members
            .iter()
            .find(|planned| planned["job"] == member)
            .map(|planned| planned["document"].clone())),
    }
}

/// The key a planned model's diff is stored under, inside its member for a group plan.
pub(crate) fn member_diff_key(member: Option<&str>, model: &str) -> String {
    member.map_or_else(
        || model.to_owned(),
        |member| format!("{member}{PLAN_MEMBER_DIFF_SEPARATOR}{model}"),
    )
}

/// A plan's summary; a group plan's lists each member's job and stage with its summary, or its failure, and what `members` planned says it waits for.
pub(crate) fn planned_summary(document: &Value, members: &[PlanMember]) -> Value {
    let frozen: BTreeMap<&str, &PlanMember> = members
        .iter()
        .map(|member| (member.job.as_str(), member))
        .collect();
    let Some(members) = document.get(PLAN_MEMBERS_KEY).and_then(Value::as_array) else {
        return plan_summary(document);
    };
    let members: Vec<Value> = members
        .iter()
        .map(|planned| {
            let plan = &planned["document"];
            let mut member = json!({"job": planned["job"], "stage": planned["stage"]});
            if let Some(frozen) = planned["job"].as_str().and_then(|job| frozen.get(job)) {
                member["waits_for"] = json!(frozen.waits_for);
                member["not_waited_for"] = json!(frozen.not_waited_for);
                member["reasons"] = json!(frozen.reasons);
                member["not_before"] = json!(frozen.not_before);
                member["start_by"] = json!(frozen.start_by);
            }
            match plan.get("error") {
                Some(error) => member["error"] = error.clone(),
                None => member["summary"] = plan_summary(plan),
            }
            member
        })
        .collect();
    json!({PLAN_MEMBERS_KEY: members})
}

/// Each plan the document holds: a group plan's member plans, or the document itself.
pub(crate) fn plans_mut(document: &mut Value) -> Vec<&mut Value> {
    if document.get(PLAN_MEMBERS_KEY).is_some_and(Value::is_array) {
        document[PLAN_MEMBERS_KEY]
            .as_array_mut()
            .into_iter()
            .flatten()
            .filter_map(|planned| planned.get_mut("document"))
            .collect()
    } else {
        vec![document]
    }
}

/// A plan listing a build's models, or a clone's or janitor's nodes, or its failure; a group's plan answers each member in order.
pub(crate) fn plan_shaped(document: &Value, members: &[PlanMember], previews: RunCommand) -> bool {
    let listed = match previews {
        RunCommand::Clone | RunCommand::Janitor => "nodes",
        _ => "models",
    };
    let plan = |document: &Value| {
        document
            .as_object()
            .is_some_and(|plan| plan.contains_key(listed) || plan.contains_key("error"))
    };
    if members.is_empty() || document.get("error").is_some() {
        return plan(document) && document.get(PLAN_MEMBERS_KEY).is_none();
    }
    document[PLAN_MEMBERS_KEY]
        .as_array()
        .is_some_and(|planned| {
            planned.len() == members.len()
                && planned.iter().zip(members).all(|(planned, member)| {
                    planned["job"] == member.job.as_str() && plan(&planned["document"])
                })
        })
}

/// The document with the warehouse text in its error and warnings redacted, in every member plan of a group's.
pub(crate) fn redacted_plan(mut document: Value) -> Value {
    for plan in plans_mut(&mut document) {
        let texts = ["/error/message", "/error/help"]
            .into_iter()
            .map(str::to_owned)
            .chain(
                (0..plan["warnings"].as_array().map_or(0, Vec::len))
                    .map(|index| format!("/warnings/{index}/message")),
            )
            .collect::<Vec<_>>();
        for pointer in texts {
            if let Some(Value::String(text)) = plan.pointer_mut(&pointer) {
                *text = redact_error_text(text);
            }
        }
    }
    document
}
