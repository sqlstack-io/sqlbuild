//! Register the static `sqb dbt` interop helpers.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::dbt_interop::cli::build_dbt_command_argv;
use crate::bindings::_helpers::dbt_interop::cli::build_dbt_compile_argv;
use crate::bindings::_helpers::dbt_interop::cli::build_dbt_debug_argv;
use crate::bindings::_helpers::dbt_interop::cli::build_dbt_deps_argv;
use crate::bindings::_helpers::dbt_interop::cli::build_dbt_ls_argv;
use crate::bindings::_helpers::dbt_interop::cli::parse_dbt_ls_json_lines;
use crate::bindings::_helpers::dbt_interop::cli::resolve_dbt_config_entry;
use crate::bindings::_helpers::dbt_interop::cli::resolve_dbt_executable;
use crate::bindings::_helpers::dbt_interop::cli::route_dbt_interop_args;
use crate::bindings::_helpers::dbt_interop::event_stream::execute_dbt_json_event_stream_keywords_entry;
use crate::bindings::_helpers::dbt_interop::execution::build_failed_sqlbuild_model_names;
use crate::bindings::_helpers::dbt_interop::execution::build_merged_dbt_execution_argv_entry;
use crate::bindings::_helpers::dbt_interop::execution::dbt_execution_ls_argv;
use crate::bindings::_helpers::dbt_interop::execution::render_dbt_execution_summary_footer;
use crate::bindings::_helpers::dbt_interop::graph;
use crate::bindings::_helpers::dbt_interop::graph::resolve_dbt_interop_sqlbuild_selection_entry;
use crate::bindings::_helpers::dbt_interop::manifest::build_compile_dbt_manifest_index;
use crate::bindings::_helpers::dbt_interop::manifest::build_dbt_manifest_index;
use crate::bindings::_helpers::dbt_interop::manifest::load_dbt_manifest_index;
use crate::bindings::_helpers::dbt_interop::manifest::resolve_dbt_manifest_model;
use crate::bindings::_helpers::dbt_interop::manifest::resolve_sqlbuild_model_dbt_refs;
use crate::bindings::_helpers::dbt_interop::manifest::validate_compile_dbt_model_names;
use crate::bindings::_helpers::dbt_interop::manifest::validate_compile_dbt_model_reference;
use crate::bindings::_helpers::dbt_interop::orchestration::plan_dbt_interop_command_entry;
use crate::bindings::_helpers::dbt_interop::pipeline_phases::execute_dbt_without_state_tracking;
use crate::bindings::_helpers::dbt_interop::pipeline_phases::resolve_sqlbuild_execution_plan_output;
use crate::bindings::_helpers::dbt_interop::pipeline_phases::write_dbt_execution_plan_text;
use crate::bindings::_helpers::dbt_interop::pipeline_phases::write_dbt_execution_summary;
use crate::bindings::_helpers::dbt_interop::pipeline_phases::write_sqlbuild_skip_notice;
use crate::bindings::_helpers::dbt_interop::plan::build_dbt_interop_plan_entry;
use crate::bindings::_helpers::dbt_interop::plan::render_dbt_interop_plan_entry;
use crate::bindings::_helpers::dbt_interop::profile;
use crate::bindings::_helpers::dbt_interop::profile_connection::raw_dbt_profile_connection_entry;
use crate::bindings::_helpers::dbt_interop::runtime_execution::execute_dbt_commands_entry;
use sqlbuild_python_base::add_functions;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            build_compile_dbt_manifest_index,
            build_dbt_command_argv,
            build_dbt_compile_argv,
            build_dbt_debug_argv,
            build_dbt_deps_argv,
            build_dbt_interop_plan_entry,
            build_dbt_ls_argv,
            build_dbt_manifest_index,
            build_failed_sqlbuild_model_names,
            build_merged_dbt_execution_argv_entry,
            dbt_execution_ls_argv,
            execute_dbt_commands_entry,
            execute_dbt_json_event_stream_keywords_entry,
            execute_dbt_without_state_tracking,
            load_dbt_manifest_index,
            parse_dbt_ls_json_lines,
            plan_dbt_interop_command_entry,
            raw_dbt_profile_connection_entry,
            render_dbt_execution_summary_footer,
            render_dbt_interop_plan_entry,
            resolve_dbt_config_entry,
            resolve_dbt_executable,
            resolve_dbt_interop_sqlbuild_selection_entry,
            resolve_dbt_manifest_model,
            resolve_sqlbuild_execution_plan_output,
            resolve_sqlbuild_model_dbt_refs,
            route_dbt_interop_args,
            validate_compile_dbt_model_names,
            validate_compile_dbt_model_reference,
            write_dbt_execution_plan_text,
            write_dbt_execution_summary,
            write_sqlbuild_skip_notice
        ]
    );
    graph::register(module)?;
    profile::register(module)?;
    super::profile_coercion::register(module)?;
    super::reference_resolver::register(module)?;
    super::runtime_config::register(module)?;
    super::pipeline_prologue::register(module)?;
    super::plan_output::register(module)?;
    super::sqlbuild_work::register(module)?;
    super::runner::register(module)?;
    super::pipeline::register(module)
}
