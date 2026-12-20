//! Choose the route of a parsed command, or the user error that stops it.

use crate::dispatch::_helpers::subcommands::{
    dbt_dispatch, failure, format_failure, scenario_dispatch,
};
use crate::dispatch::constants::{
    BUILD_ROUTE, CLONE_ROUTE, COMMAND_ROUTES, CONTRACT_ROUTE, FORMAT_ROUTE,
};
use crate::dispatch::models::CommandFacts;
use dagnet_cli::dispatch::main::registered_command::registered_command;
use dagnet_cli::dispatch::models::{Dispatch, DispatchFailure, Route};

/// The route `facts` select, checked in the order the Python dispatcher checked them.
#[must_use]
pub fn command_dispatch(facts: &CommandFacts) -> Dispatch {
    let command: &str = facts.command.as_deref().unwrap_or_default();
    let subcommand: &str = facts.subcommand.as_deref().unwrap_or_default();
    let checked =
        |route: &'static Route, failure: Option<DispatchFailure>| Dispatch::Run(route, failure);
    match command {
        "contract" => checked(
            &CONTRACT_ROUTE,
            (!facts.contract_ready).then(|| {
                failure(
                    "contract requires an action and --from target",
                    "C474",
                    None,
                )
            }),
        ),
        "dbt" => dbt_dispatch(subcommand),
        "build" => checked(
            &BUILD_ROUTE,
            facts.ignores_failures_of_no_audits.then(|| {
                failure(
                    "--ignore-audit-failures cannot be combined with --no-audits: no audit runs, so there is no failure to ignore",
                    "C419",
                    None,
                )
            }),
        ),
        "clone" => checked(
            &CLONE_ROUTE,
            (!facts.from_target).then(|| failure("clone requires --from", "C406", None)),
        ),
        "scenario" => scenario_dispatch(subcommand),
        "format" => checked(&FORMAT_ROUTE, format_failure(facts)),
        _ => registered_command(command, COMMAND_ROUTES),
    }
}
