//! SQLBuild's validation and defaults after the common argument parse.

use dagnet_commands::argv::models::{Exit, Namespace, ParserSpec, Value};
use dagnet_commands::argv::types::KnownArgs;

pub(crate) trait SqlArguments {
    fn normalized(
        &mut self,
        parser: &ParserSpec,
        argv: &[String],
        known: KnownArgs,
    ) -> Result<Namespace, Exit>;
    fn concurrency(&mut self, explicit: &Value) -> Result<Value, String>;
}
