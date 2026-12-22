use dagnet_cli::dispatch::models::ClassRef;
pub const fn class(name: &'static str) -> ClassRef {
    ClassRef { name }
}
