use crate::dispatch::main::field::field;
use dagnet_cli::dispatch::models::{ClassRef, Field, Source};
pub const fn request(class_ref: ClassRef, fields: &'static [Field]) -> Field {
    field("request", Source::Nested(class_ref, fields))
}
