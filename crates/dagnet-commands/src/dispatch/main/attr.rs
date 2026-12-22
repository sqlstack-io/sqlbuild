use crate::dispatch::main::field::field;
use dagnet_cli::dispatch::models::{Field, Source};
pub const fn attr(name: &'static str, attribute: &'static str) -> Field {
    field(name, Source::Attr(attribute))
}
