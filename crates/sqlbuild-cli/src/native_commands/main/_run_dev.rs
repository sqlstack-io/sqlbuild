//! Supply the SQL project and service roles for `sqb dev`.
use crate::dev_stop::main::stop_switch::stop_switch;
use crate::native_commands::_helpers::command::project_facts::development_config;
use crate::native_commands::_helpers::location::dev_start::start_roles;
use crate::native_commands::_helpers::location::execution::screen_setup;
use dagnet_commands::argv::models::Namespace;

pub(super) fn run_development(namespace: &Namespace) -> i32 {
    dagnet_commands::dev_session::main::run_development::run_development(
        namespace,
        ("sqb", stop_switch()),
        (development_config, screen_setup),
        |project, parts| start_roles(namespace, project, parts),
    )
}
