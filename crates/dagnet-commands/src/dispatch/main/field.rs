use dagnet_cli::dispatch::models::{Field, Source};
pub const fn field(name: &'static str, source: Source) -> Field {
    Field { name, source }
}
