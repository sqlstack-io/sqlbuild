use crate::dispatch::main::attr::attr;
use dagnet_cli::dispatch::models::Field;
pub const fn same(name: &'static str) -> Field {
    attr(name, name)
}
