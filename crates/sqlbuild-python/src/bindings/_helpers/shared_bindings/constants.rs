//! SQLBuild's host for DagNet's shared bindings.

use dagnet_core::diagnostic_routing::models::DiagnosticNames;
use dagnet_python::bindings::models::BindingHost;
use dagnet_server::run_output::main::wait_for_output_room::wait_for_output_room;
use sqlbuild_core::diagnostic_routing::constants::{
    DIAGNOSTIC_PRODUCER, FIELD_PREFIX, LOGGER_PREFIX, LOGGER_ROOT_NAME, RECOVERY_LOGGER,
    SQL_ACTION_FIELD, SQL_DIGEST_FIELD, SQL_INTENT_FIELD, SQL_LOGGER_NAME,
    SQL_PRIVATE_RECORD_FIELD, SQL_QUERY_ID_FIELD, SQL_TEXT_FIELD,
};
use sqlbuild_core::process_environment::constants::INVOCATION_CONTEXT_ENV;
use sqlbuild_core::process_environment::main::state_project_dir::state_project_dir;
use sqlbuild_python_base::native_threads::constants::OUTPUT_SUPPRESSED_ATTRIBUTE;
use sqlbuild_python_base::native_threads::main::signal_interpreter_exit::signal_interpreter_exit;
use sqlbuild_python_output::recall::main::accept_output::accept_output;

use crate::bindings::_helpers::shared_bindings::host::sqlbuild_entry;

/// SQLBuild's classes, environment, threads, state directory, Recall and diagnostic names.
pub(crate) const SQLBUILD_HOST: BindingHost = BindingHost {
    entry: sqlbuild_entry,
    invocation_context_env: INVOCATION_CONTEXT_ENV,
    output_thread_name: "sqlbuild-output-exporter",
    worker_attribute: "_sqlbuild_output_capture_worker",
    uncaptured_thread_attribute: OUTPUT_SUPPRESSED_ATTRIBUTE,
    interpreter_exit: signal_interpreter_exit,
    log_base: state_project_dir,
    accepted_output: accept_output,
    output_room: wait_for_output_room,
    product_name: "SQLBuild",
    diagnostics: DiagnosticNames {
        logger_root: LOGGER_ROOT_NAME,
        logger_prefix: LOGGER_PREFIX,
        internal_loggers: &[RECOVERY_LOGGER],
        field_prefix: FIELD_PREFIX,
        sql_text_field: SQL_TEXT_FIELD,
        sql_digest_field: SQL_DIGEST_FIELD,
        sql_private_record_field: SQL_PRIVATE_RECORD_FIELD,
        sql_action_field: SQL_ACTION_FIELD,
        sql_intent_field: SQL_INTENT_FIELD,
        sql_query_id_field: SQL_QUERY_ID_FIELD,
        sql_logger_name: SQL_LOGGER_NAME,
        producer: DIAGNOSTIC_PRODUCER,
    },
};
