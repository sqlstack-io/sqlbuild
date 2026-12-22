//! Builders the route table is written with.

use dagnet_cli::dispatch::models::{CallShape, ClassRef, Field, Route, Source};
use dagnet_commands::dispatch::main::field::field;
use dagnet_commands::dispatch::main::routed::routed;

const DBT_IMPLEMENTATION: &str = "run_dbt_command";

/// A dbt interop route: the shared implementation, called with its dbt command.
pub(crate) const fn dbt_route(
    slot: &'static str,
    command: &'static str,
    arguments: &'static [Field],
    command_class: ClassRef,
) -> Route {
    Route {
        implementation_extra: Some(field("command", Source::Constant(command_class, command))),
        ..routed(
            slot,
            DBT_IMPLEMENTATION,
            arguments,
            CallShape {
                slot_positional: 3,
                implementation_keywords: true,
            },
        )
    }
}
