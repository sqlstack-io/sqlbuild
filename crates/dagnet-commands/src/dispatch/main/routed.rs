use dagnet_cli::dispatch::models::{CallShape, Field, Route};
pub const fn routed(
    slot: &'static str,
    implementation: &'static str,
    arguments: &'static [Field],
    shape: CallShape,
) -> Route {
    Route {
        slot,
        implementation,
        arguments,
        shape,
        implementation_extra: None,
        unavailable_code: None,
    }
}
