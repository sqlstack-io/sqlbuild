//! The tables, folders and kinds of orchestration declarations.

/// The tables that make a job a clone or a janitor job instead of a build.
pub(crate) const CLONE_TABLE: &str = "clone";
pub(crate) const JANITOR_TABLE: &str = "janitor";
/// The folders below `orchestration/`, one per declaration kind.
pub const JOBS_DIRECTORY: &str = "jobs";
pub const GROUPS_DIRECTORY: &str = "job_groups";
pub const CALENDARS_DIRECTORY: &str = "calendars";
pub const SENSORS_DIRECTORY: &str = "sensors";
/// The file suffix of job and job group declarations.
pub const TOML_FILE_SUFFIX: &str = ".toml";
/// Each kind as name conflicts word it, and the suffix its names end with.
pub const JOB_KIND: (&str, &str) = ("job", "_job");
pub const GROUP_KIND: (&str, &str) = ("job group", "_job_group");
pub const CALENDAR_KIND: (&str, &str) = ("calendar", "_calendar");
pub const SENSOR_KIND: (&str, &str) = ("sensor", "_sensor");
/// How to declare a sensor: a decorator with keyword arguments on the function it runs.
pub(crate) const SENSOR_DECORATOR_HELP: &str =
    "write @sensor(description=\"...\", when=...) above the def of the function it runs";
/// Where a sensor's name comes from.
pub(crate) const SENSOR_NAME_HELP: &str = "the sensor's name is its function's name, such as def orders_failed_sensor(...); pass name=\"...\" to choose another";
/// Where jobs, job groups and schedules are declared now, for projects that still use Python.
pub const TOML_JOBS_HELP: &str = "jobs, job groups and schedules are TOML files in orchestration/jobs/ and orchestration/job_groups/; see https://sqlbuild.com/docs/concepts/orchestration/";
/// The folder Python writes bytecode to, which declarations never live in.
pub(crate) const BYTECODE_DIRECTORY: &str = "__pycache__";
/// The prefix of hidden files and folders, and of private support modules.
pub(crate) const HIDDEN_PREFIX: char = '.';
pub(crate) const PRIVATE_PREFIX: char = '_';
/// The folders of a module path before the ones below its role folder: `orchestration` and the role.
pub(crate) const ROLE_FOLDER_DEPTH: usize = 2;
/// Every folder `orchestration/` may hold.
pub const ROLE_DIRECTORIES: [&str; 4] = [
    JOBS_DIRECTORY,
    GROUPS_DIRECTORY,
    CALENDARS_DIRECTORY,
    SENSORS_DIRECTORY,
];
