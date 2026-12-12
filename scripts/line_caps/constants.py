"""Where crate code-line caps and the growth allowances that raise them live."""

import re

FENSU_FILE: str = "fensu.toml"
ALLOWANCE_DIRECTORY: str = "fensu-allowances"
ALLOWANCE_SUFFIX: str = ".toml"
ALLOWANCE_TABLE: str = "allowance"
CAP_KEY: str = "max_crate_code_lines"
RUST_OVERRIDES_HEADER: str = "[[targets.rust.threshold_overrides]]"
BASE_ENVIRONMENT_VARIABLE: str = "LINE_CAP_BASE"
FENSU_ARGUMENTS_SEPARATOR: str = "--"
MERGE_GROUP_ENVIRONMENT_VARIABLE: str = "LINE_CAP_MERGE_GROUP"
ENABLED_VALUE: str = "true"
COUNT_FAULT: re.Pattern[str] = re.compile(r"crate holds ([\d,]+) code lines \(limit [\d,]+\)")
FAULT_LOCATION: re.Pattern[str] = re.compile(r"^\s*--> (\S+?):-:-$")
CAP_VALUE: re.Pattern[str] = re.compile(rf"({CAP_KEY} = )(\d+)")
