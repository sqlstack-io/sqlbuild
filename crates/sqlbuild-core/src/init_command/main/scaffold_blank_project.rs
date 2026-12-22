use crate::constants::PROJECT_CONFIG_FILENAME;
use crate::init_command::constants::{ENV_FILE_IGNORE, SCAFFOLD_DIRECTORIES};
use dagnet_project::init_command::errors::ScaffoldError;
/// Create the SQL project layout with its DuckDB configuration.
pub fn scaffold_blank_project(
    base_dir: &std::path::Path,
    project_toml: &str,
) -> Result<(), ScaffoldError> {
    dagnet_project::init_command::main::scaffold_blank_project::scaffold_blank_project(
        base_dir,
        (PROJECT_CONFIG_FILENAME, project_toml),
        &SCAFFOLD_DIRECTORIES,
        ENV_FILE_IGNORE,
    )
}
