//! The `--since` ref alias, git invocation details and error codes.

/// The `--since` value that reads `[git] base_ref` from the project configuration.
pub const BASE_REF_ALIAS: &str = "@base";
/// How to recover when the `--since` base revision does not compile.
pub const BASE_COMPILE_HELP: &str = "--since compares with the project as it was at the merge base, so \
                                 that revision must compile. Compare with a later ref whose project \
                                 compiles, or run without --since to run everything";
/// Added when the base compile failed on a path outside the extracted project.
pub const OUTSIDE_PROJECT_HELP: &str = "The failing path is outside the project directory, which \
                                    --since extracts on its own. List the repository paths the \
                                    project reads in sqlbuild_project.toml, such as `[git] \
                                    since_include = [\"config\"]`, to extract them with the base \
                                    revision";
/// Hex digits of a commit hash shown in progress and summaries.
pub const SHORT_COMMIT_LENGTH: usize = 10;

/// Python dependency manifests and lock files, by exact name.
pub(crate) const DEPENDENCY_FILE_NAMES: [&str; 5] = [
    "pyproject.toml",
    "uv.lock",
    "poetry.lock",
    "pdm.lock",
    "Pipfile.lock",
];
/// `requirements*.txt`: the prefix and suffix of pip requirement files.
pub(crate) const REQUIREMENTS_FILE_AFFIXES: (&str, &str) = ("requirements", ".txt");

pub(crate) const GIT_PROGRAM: &str = "git";
pub(crate) const INDEX_FILE_ENV: &str = "GIT_INDEX_FILE";
pub(crate) const SHALLOW_TRUE: &str = "true";

pub(crate) const NOT_A_REPOSITORY_CODE: &str = "C480";
pub(crate) const UNKNOWN_REF_CODE: &str = "C481";
pub(crate) const NO_MERGE_BASE_CODE: &str = "C482";
pub(crate) const EXPORT_FAILED_CODE: &str = "C483";
pub(crate) const BASE_REF_UNSET_CODE: &str = "C485";
pub(crate) const DEPTH_HELP: &str = "Fetch enough history to reach the merge base, for example \
                                     `git fetch --unshallow`, or in CI clone with a larger fetch \
                                     depth";
/// Makes git read every pathspec literally, so a `since_include` path is never a glob.
pub(crate) const LITERAL_PATHSPECS_ENV: &str = "GIT_LITERAL_PATHSPECS";
/// The `ls-tree` object type of a file.
pub(crate) const BLOB_TYPE: &str = "blob";
/// Lets read-only git commands skip refreshing the user's index, so they never take its lock.
pub(crate) const OPTIONAL_LOCKS_ENV: &str = "GIT_OPTIONAL_LOCKS";
/// The tree mode of a submodule commit.
pub(crate) const GITLINK_MODE: &str = "160000";
/// The tree mode of a symbolic link.
pub(crate) const SYMLINK_MODE: &str = "120000";
/// `update-index --cacheinfo` entries per git call, well inside any argument limit.
pub(crate) const CACHEINFO_BATCH: usize = 500;
