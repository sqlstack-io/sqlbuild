use crate::dispatch::main::same::same;
use dagnet_cli::dispatch::models::{Field, Source};
pub const SELECT: Field = Field {
    name: "select",
    source: Source::Select,
};
pub const EXCLUDE: Field = Field {
    name: "exclude",
    source: Source::TupleOf("exclude"),
};
pub const JSON_OUTPUT: Field = Field {
    name: "json_output",
    source: Source::Attr("json"),
};
pub const SELECTED_TARGET: Field = Field {
    name: "selected_target",
    source: Source::Attr("target"),
};
pub const JOB_SETTINGS: Field = same("job_settings");
