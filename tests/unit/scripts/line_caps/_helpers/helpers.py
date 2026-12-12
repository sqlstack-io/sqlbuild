from scripts.line_caps.models import Allowance, CapChange

CRATE: str = "crates/sqlbuild-python/Cargo.toml"
FENSU: str = """[[targets.python.threshold_overrides]]
paths = ["src/sqlbuild/__init__.py"]
thresholds = { max_crate_code_lines = 100000 }
reason = "python"

[[targets.rust.threshold_overrides]]
paths = ["crates/sqlbuild-python/Cargo.toml"]
thresholds = { max_crate_code_lines = 52649 }
reason = "bindings"

[[targets.rust.threshold_overrides]]
paths = ["crates/sqlbuild-python/src/bindings/_helpers"]
thresholds = { max_file_lines = 900 }
reason = "other"
"""


def allowance(*, name: str, lines: int) -> Allowance:
    return Allowance(file=f"fensu-allowances/{name}.toml", cap=CRATE, lines=lines, reason="r")


def cap_change(
    *,
    base: int,
    head: int,
    added: tuple[Allowance, ...] = (),
    folded: tuple[Allowance, ...] = (),
    head_cap: int = 52649,
    exact: bool = True,
) -> CapChange:
    return CapChange(
        base_caps={CRATE: 52649},
        head_caps={CRATE: head_cap},
        added=added,
        folded=folded,
        base_counts={CRATE: base},
        head_counts={CRATE: head},
        exact=exact,
    )
