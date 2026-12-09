"""Build a minimal repository and run the real Fensu CLI on its Rust target."""

import shutil
import subprocess
import sys
from pathlib import Path


def write_observation_project(
    *, root: Path, rule: str, allowed: tuple[str, ...], planner: str
) -> None:
    """A crate whose observations module names both preview-only states, plus the given planner."""

    repository: Path = Path(__file__).resolve().parents[4]
    shutil.copytree(
        repository / "scripts/fensu_policy",
        root / "scripts/fensu_policy",
        ignore=shutil.ignore_patterns("__pycache__"),
    )
    (root / "scripts/__init__.py").write_text("")
    (root / "Cargo.toml").write_text(
        '[workspace]\nmembers = ["crates/sqlbuild-python"]\nresolver = "2"\n'
    )
    crate: Path = root / "crates/sqlbuild-python"
    (crate / "src/observations").mkdir(parents=True)
    (crate / "Cargo.toml").write_text(
        '[package]\nname = "sqlbuild-python"\nversion = "0.1.0"\nedition = "2021"\n'
    )
    (crate / "src/lib.rs").write_text("mod observations;\nmod planner;\n")
    (crate / "src/observations/mod.rs").write_text(
        "pub fn table() -> &'static str { OBSERVATIONS_TABLE_NAME }\npub struct SyncedReads;\n"
    )
    (crate / "src/planner.rs").write_text(planner)
    entries: str = ", ".join(f'"{path}=Writes observations."' for path in allowed)
    (root / "fensu.toml").write_text(
        '[targets.rust]\nanalyzer = "rust"\nroots = ["crates"]\n'
        'rule_modules = ["scripts.fensu_policy.rules.observation_boundary"]\n'
        f'select = ["{rule}"]\n\n'
        f"[targets.rust.rule_options.{rule}]\nallowed_paths = [{entries}]\n"
    )


def write_planner_project(
    *, root: Path, planner_paths: tuple[str, ...], files: dict[str, str]
) -> None:
    """A crate of the given Rust `files`, with XSB080 covering `planner_paths`."""

    write_rust_rule_project(
        root=root,
        rule=("planner_reads", "XSB080", "planner_paths"),
        entries=tuple(f"{path}=Plans through WarehouseReads." for path in planner_paths),
        files=files,
    )


def write_rust_rule_project(
    *, root: Path, rule: tuple[str, str, str], entries: tuple[str, ...], files: dict[str, str]
) -> None:
    """A crate of the given Rust `files`, checked by `rule`: its module, code and option."""

    module: str
    code: str
    option: str
    module, code, option = rule
    repository: Path = Path(__file__).resolve().parents[4]
    shutil.copytree(
        repository / "scripts/fensu_policy",
        root / "scripts/fensu_policy",
        ignore=shutil.ignore_patterns("__pycache__"),
    )
    (root / "scripts/__init__.py").write_text("")
    (root / "Cargo.toml").write_text(
        '[workspace]\nmembers = ["crates/sqlbuild-python"]\nresolver = "2"\n'
    )
    crate: Path = root / "crates/sqlbuild-python"
    (crate / "src").mkdir(parents=True)
    (crate / "Cargo.toml").write_text(
        '[package]\nname = "sqlbuild-python"\nversion = "0.1.0"\nedition = "2021"\n'
    )
    modules: str = "".join(f"mod {Path(name).stem};\n" for name in files)
    (crate / "src/lib.rs").write_text(modules)
    for name, source in files.items():
        (crate / "src" / name).write_text(source)
    listed: str = ", ".join(f'"{entry}"' for entry in entries)
    (root / "fensu.toml").write_text(
        '[targets.rust]\nanalyzer = "rust"\nroots = ["crates"]\n'
        f'rule_modules = ["scripts.fensu_policy.rules.{module}"]\n'
        f'select = ["{code}"]\n\n'
        f"[targets.rust.rule_options.{code}]\n{option} = [{listed}]\n"
    )


def check_rust(*, root: Path) -> subprocess.CompletedProcess[str]:
    """Run `fensu check` on the Rust target without a cache."""

    return subprocess.run(
        [
            str(Path(sys.executable).with_name("fensu")),
            "check",
            "--target",
            "rust",
            "--no-cache",
            "--no-color",
        ],
        cwd=root,
        capture_output=True,
        text=True,
        timeout=30,
        check=False,
    )
