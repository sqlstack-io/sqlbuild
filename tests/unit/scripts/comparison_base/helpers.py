"""A pull request branched from main, a main that grew a capped crate since, and their merge."""

import subprocess
import sys
from pathlib import Path

SCRIPT: Path = (
    Path(__file__).resolve().parents[4] / "scripts" / "comparison_base" / "comparison_base.sh"
)
_CRATE: str = "crates/demo/Cargo.toml"
# Stands in for `fensu check`: reports the demo crate's code lines when they exceed its cap, in
# the fault format the line-cap check reads.
_FAKE_FENSU: str = """
import pathlib, re, sys
cap = int(re.search(r"max_crate_code_lines = (\\d+)", pathlib.Path("fensu.toml").read_text())[1])
lines = sum(len(p.read_text().splitlines()) for p in pathlib.Path("crates/demo/src").glob("*.rs"))
if lines > cap:
    print(f"FPRS  crate holds {lines} code lines (limit {cap})\\n --> crates/demo/Cargo.toml:-:-")
    sys.exit(1)
"""


_FENSU_BESIDE_INTERPRETER: Path = Path(sys.executable).with_name("fensu")
# Two near-identical functions, the duplicate a branch keeps after main removed it.
_TOTALS: str = """
def {name}(orders, customers):
    totals = {{}}
    for order in orders:
        customer = customers.get(order["customer_id"])
        if customer is None:
            continue
        region = customer["region"]
        amount = order["amount_cents"] * order["quantity"]
        if order.get("discount_cents"):
            amount -= order["discount_cents"]
        totals[region] = totals.get(region, 0) + amount
    return {{region: total / 100 for region, total in sorted(totals.items())}}

"""
_DEDUPED: str = """
def order_totals(orders, customers):
    return {}


def region_totals(orders, customers):
    return order_totals(orders, customers)
"""


def _git(repo: Path, *args: str) -> str:
    identity: tuple[str, ...] = ("-c", "user.name=t", "-c", "user.email=t@t")
    return subprocess.run(
        ["git", *identity, *args], cwd=repo, check=True, capture_output=True, text=True
    ).stdout.strip()


def _commit(repo: Path, files: dict[str, str], message: str) -> str:
    for path, text in files.items():
        (repo / path).parent.mkdir(parents=True, exist_ok=True)
        _ = (repo / path).write_text(text)
    _ = _git(repo, "add", "-A")
    _ = _git(repo, "commit", "-q", "-m", message)
    return _git(repo, "rev-parse", "HEAD")


def _fensu(cap: int) -> str:
    return (
        "[[targets.rust.threshold_overrides]]\n"
        f'paths = ["{_CRATE}"]\n'
        f"thresholds = {{ max_crate_code_lines = {cap} }}\n"
        'reason = "demo"\n'
    )


def _functions(prefix: str, count: int) -> str:
    return "".join(f"pub fn {prefix}{index}() {{}}\n" for index in range(count))


def fake_fensu(directory: Path) -> tuple[str, ...]:
    """The command that stands in for `fensu check`."""
    script: Path = directory / "fake_fensu.py"
    _ = script.write_text(_FAKE_FENSU)
    return (sys.executable, str(script), "check")


def pull_request_history(repo: Path) -> dict[str, str]:
    """The commits by role: the pull request's last sync, its head, main now, and the test merge.

    The pull request adds 2 crate lines with an exact allowance. Main then grew the crate by 6 and
    folded that growth into the cap.
    """
    repo.mkdir()
    _ = _git(repo, "init", "-q", "-b", "main")
    synced: str = _commit(
        repo, {"fensu.toml": _fensu(10), "crates/demo/src/lib.rs": _functions("a", 10)}, "base"
    )
    _ = _git(repo, "checkout", "-q", "-b", "change")
    head: str = _commit(
        repo,
        {
            "crates/demo/src/change.rs": _functions("c", 2),
            "fensu-allowances/change.toml": (
                f'[[allowance]]\ncap = "{_CRATE}"\nlines = 2\nreason = "change"\n'
            ),
        },
        "change",
    )
    _ = _git(repo, "checkout", "-q", "main")
    main: str = _commit(
        repo,
        {"fensu.toml": _fensu(16), "crates/demo/src/main_growth.rs": _functions("m", 6)},
        "main grows",
    )
    _ = _git(repo, "merge", "-q", "--no-ff", "-m", "test merge", "change")
    return {"synced": synced, "head": head, "main": main, "merge": _git(repo, "rev-parse", "HEAD")}


def checkout(repo: Path, commit: str) -> None:
    _ = _git(repo, "checkout", "-q", "--detach", commit)


def comparison_base(repo: Path, event: str, argument: str) -> tuple[int, str]:
    """The script's exit status and the base it prints."""
    result: subprocess.CompletedProcess[str] = subprocess.run(
        ["bash", str(SCRIPT), event, argument],
        cwd=repo,
        capture_output=True,
        text=True,
        check=False,
    )
    return result.returncode, result.stdout.strip()


def dispatch_dupes_history(repo: Path) -> dict[str, str]:
    """A branch that adds one file, left behind by a main that removed a duplicate the branch keeps.

    The branch head is checked out, as a dispatched run checks it out.
    """
    repo.mkdir()
    _ = _git(repo, "init", "-q", "-b", "main")
    synced: str = _commit(
        repo,
        {
            "fensu.toml": '[targets.python]\nanalyzer = "python"\nroots = ["."]\n',
            "shop.py": _TOTALS.format(name="order_totals") + _TOTALS.format(name="region_totals"),
        },
        "base",
    )
    _ = _git(repo, "checkout", "-q", "-b", "change")
    head: str = _commit(repo, {"helper.py": "def helper():\n    return 1\n"}, "change")
    _ = _git(repo, "checkout", "-q", "main")
    main: str = _commit(repo, {"shop.py": _DEDUPED}, "main removes the duplicate")
    checkout(repo, head)
    return {"synced": synced, "head": head, "main": main}


def new_duplicates(repo: Path, base: str) -> int:
    """The exit status of the new-duplicate check against `base`."""
    fensu: str = str(_FENSU_BESIDE_INTERPRETER) if _FENSU_BESIDE_INTERPRETER.exists() else "fensu"
    return subprocess.run(
        [fensu, "dupes", "--since", base, "--fail-on-new"],
        cwd=repo,
        capture_output=True,
        text=True,
        check=False,
    ).returncode
