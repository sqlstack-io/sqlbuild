//! Public constants of planner entries.

use crate::planner_entries::_helpers::entries::getters::read_model_plan_context;
use crate::planner_entries::_helpers::entries::getters::read_plan_entry_build_inputs;
use crate::planner_entries::_helpers::entries::getters::read_planner_relations_context;
use crate::planner_entries::models::ModelPlanContext;
use crate::planner_entries::models::PlanEntryBuildInputs;
use crate::planner_entries::models::PlannerRelationsContext;
use sqlbuild_python_base::records::main::registry::class_of::class_of;
use sqlbuild_python_base::records::models::GetterEntry;

/// The getter readers of this module's native pyclasses.
pub const GETTERS: &[GetterEntry] = &[
    GetterEntry {
        class: class_of::<ModelPlanContext>,
        read: read_model_plan_context,
    },
    GetterEntry {
        class: class_of::<PlanEntryBuildInputs>,
        read: read_plan_entry_build_inputs,
    },
    GetterEntry {
        class: class_of::<PlannerRelationsContext>,
        read: read_planner_relations_context,
    },
];

/// The code family of source checks against the warehouse (a missing source, a contract the source breaks); they validate the project, so they fail the plan rather than one model's row.
pub const SOURCE_VALIDATION_CODE_PREFIX: &str = "S4";

/// The resource types that are functions.
pub(crate) const FUNCTION_RESOURCE_TYPES: [&str; 2] = ["udf", "table_fn"];
/// The resource type of a model.
pub(crate) const MODEL_RESOURCE_TYPE: &str = "model";
/// The `materialized` value of a view model.
pub(crate) const VIEW_MATERIALIZATION: &str = "view";
/// The `language` of a Python function.
pub(crate) const PYTHON_FUNCTION_LANGUAGE: &str = "python";

/// The clone phase that plans entries from the compiled projects.
pub const PLANNING_PHASE: &str = "planning";

/// The keywords the `plan_model` entry requires and accepts.
pub(crate) const PLAN_MODEL_OPTIONS: (&[&str], &[&str]) = (
    &[
        "model",
        "snapshot",
        "dialect",
        "context",
        "sql_analysis_enabled",
        "query_change_tracking",
        "full_refresh",
        "cursor_overrides",
    ],
    &["external_sql_reference_resolver"],
);

/// The code of a sink refused because a key of its existing table uses a column its model no longer has; unlike a privilege refusal, it is a plan error.
pub const SINK_KEY_REFUSED_CODE: &str = "N016";
