"""Read the native Cargo workspace and report crate layering violations."""

from __future__ import annotations

import re
import tomllib
from pathlib import Path
from typing import Any

from scripts.native_layering.constants import (
    CRATES_DIRECTORY,
    DEPENDENCY_TABLES,
    ESCAPED_SPACE_PATTERN,
    FEATURE_FLAG_PATTERN,
    HOST_NAME_PATTERN,
    LAYERS_METADATA_KEY,
    POLYGLOT_PACKAGE,
    PYO3_PACKAGE,
    TESTS_DIRECTORY,
)
from scripts.native_layering.models import NativeLayers
from scripts.rust_source.main.rust_string_literals import rust_string_literals


def get_native_layering_errors(root: Path) -> tuple[str, ...]:
    """Return every layering violation of the Cargo workspace rooted at `root`."""
    workspace: dict[str, Any] = _read_toml(root / "Cargo.toml")
    layers: NativeLayers | None = _declared_layers(workspace)
    if layers is None:
        return (f"Cargo.toml must declare [workspace.metadata.{LAYERS_METADATA_KEY}].",)
    manifests: dict[str, Path] = _member_manifests(root=root, workspace=workspace)
    shared: dict[str, Any] = workspace.get("workspace", {}).get("dependencies", {})
    members: dict[str, set[str]] = {
        name: _direct_dependencies(manifest=_read_toml(path), shared=shared)
        for name, path in manifests.items()
    }
    errors: list[str] = _order_errors(layers=layers, members=members)
    if errors:
        return tuple(errors)
    rank: dict[str, int] = {name: index for index, name in enumerate(layers.order)}
    for name in layers.order:
        for dependency in sorted(members[name] & members.keys()):
            if rank[dependency] >= rank[name]:
                errors.append(f"{name} depends on {dependency}, which is not in an earlier layer.")
    lock_graph: dict[str, set[str]] = _lock_graph(root / "Cargo.lock")
    for name in layers.order:
        reachable: set[str] = _reachable(
            direct=members[name] | lock_graph.get(name, set()), graph=lock_graph
        )
        if name not in layers.python_boundary and _reaches(
            reachable=reachable, package=PYO3_PACKAGE
        ):
            allowed: str = ", ".join(layers.python_boundary)
            errors.append(f"{name} depends on {PYO3_PACKAGE}; only {allowed} may.")
        if rank[name] < rank[layers.polyglot_floor] and _reaches(
            reachable=reachable, package=POLYGLOT_PACKAGE
        ):
            errors.append(
                f"{name} depends on {POLYGLOT_PACKAGE}, which starts at {layers.polyglot_floor}."
            )
        if layers.core_prefix and name.startswith(layers.core_prefix):
            errors.extend(_core_errors(name=name, reachable=reachable, layers=layers))
            errors.extend(
                _host_errors(name=name, manifest=manifests[name], layers=layers, shared=shared)
            )
    errors.extend(_module_errors(root=root, layers=layers))
    return tuple(errors)


def _core_errors(*, name: str, reachable: set[str], layers: NativeLayers) -> list[str]:
    """A core crate reaching a product crate, directly or through another package."""
    return [
        f"{name} depends on {package}; {layers.core_prefix}* crates must not depend on "
        f"{layers.product_prefix}* crates."
        for package in sorted(reachable)
        if package.startswith(layers.product_prefix)
    ]


def _host_errors(
    *, name: str, manifest: Path, layers: NativeLayers, shared: dict[str, Any]
) -> list[str]:
    """A core crate naming a product feature or embedding the host's runtime names."""
    product: str = layers.product_prefix.rstrip("-")
    document: dict[str, Any] = _read_toml(manifest)
    features: list[str] = []
    for key, enabled in document.get("features", {}).items():
        features.extend((key, *enabled))
    for table in _dependency_tables(document):
        for key, spec in table.items():
            if not isinstance(spec, dict):
                continue
            features.extend(spec.get("features", ()))
            inherited: Any = shared.get(key) if spec.get("workspace") is True else None
            if isinstance(inherited, dict):
                features.extend(inherited.get("features", ()))
    errors: list[str] = [
        f"{name} declares feature {flag!r}; {layers.core_prefix}* crates must not use "
        f"{product} features."
        for flag in sorted(set(features))
        if product in flag
    ]
    flag_pattern: re.Pattern[str] = re.compile(FEATURE_FLAG_PATTERN.format(product=product))
    for source in sorted(manifest.parent.rglob("*.rs")):
        relative: Path = source.relative_to(manifest.parent)
        text: str = source.read_text(encoding="utf-8")
        for number, line in enumerate(text.splitlines(), 1):
            if flag_pattern.search(line):
                errors.append(
                    f"{name} tests a {product} feature at {relative.as_posix()}:{number}."
                )
        if TESTS_DIRECTORY in relative.parts:
            continue
        errors.extend(
            f"{name} hardcodes a host name at {relative.as_posix()}:{number}; "
            "pass it from the host."
            for number in _host_name_lines(text=text, product=product)
        )
    return errors


def _module_errors(*, root: Path, layers: NativeLayers) -> list[str]:
    """A host-free module naming the rest of its crate, a product crate or the host."""
    product: str = layers.product_prefix.rstrip("-")
    crate_path: re.Pattern[str] = re.compile(r"\bcrate::(\w+|\{)")
    product_path: re.Pattern[str] = re.compile(rf"\b{re.escape(product)}_\w+::")
    errors: list[str] = []
    for module in layers.host_free_modules:
        directory: Path = root / CRATES_DIRECTORY / module
        if not directory.is_dir():
            errors.append(f"Host-free module {module} is not a directory.")
            continue
        for source in sorted(directory.rglob("*.rs")):
            relative: str = source.relative_to(root / CRATES_DIRECTORY).as_posix()
            text: str = source.read_text(encoding="utf-8")
            for number, line in enumerate(text.splitlines(), 1):
                code: str = line.split("//", 1)[0]
                outside: bool = any(
                    path.group(1) != directory.name for path in crate_path.finditer(code)
                )
                if outside or product_path.search(code):
                    errors.append(
                        f"{relative}:{number} reaches outside host-free module {module}; "
                        "pass it through the host trait."
                    )
            errors.extend(
                f"{relative}:{number} hardcodes a host name; pass it from the host."
                for number in _host_name_lines(text=text, product=product)
            )
    return errors


def _host_name_lines(*, text: str, product: str) -> list[int]:
    """The lines whose string literals spell the host's name, outside feature tests."""
    suffix: str = HOST_NAME_PATTERN.format(product=re.escape(product))
    if not re.search(suffix, text, re.IGNORECASE):
        return []
    flag_pattern: re.Pattern[str] = re.compile(FEATURE_FLAG_PATTERN.format(product=product))
    host: re.Pattern[str] = re.compile(r"(?:\b|_)" + suffix, re.IGNORECASE)
    lines: list[str] = text.splitlines()
    found: list[int] = []
    for number, literal, raw in rust_string_literals(text):
        value: str = literal if raw else re.sub(ESCAPED_SPACE_PATTERN, " ", literal)
        if host.search(value) and not flag_pattern.search(lines[number - 1]):
            found.append(number)
    return found


def _declared_layers(workspace: dict[str, Any]) -> NativeLayers | None:
    metadata: Any = workspace.get("workspace", {}).get("metadata", {}).get(LAYERS_METADATA_KEY)
    if not isinstance(metadata, dict):
        return None
    return NativeLayers(
        order=tuple(metadata.get("order", ())),
        python_boundary=tuple(metadata.get("python-boundary", ())),
        polyglot_floor=str(metadata.get("polyglot-floor", "")),
        core_prefix=str(metadata.get("core-prefix", "")),
        product_prefix=str(metadata.get("product-prefix", "")),
        host_free_modules=tuple(metadata.get("host-free-modules", ())),
    )


def _order_errors(*, layers: NativeLayers, members: dict[str, set[str]]) -> list[str]:
    errors: list[str] = []
    if len(set(layers.order)) != len(layers.order):
        errors.append("The native layer order lists a crate more than once.")
    for name in sorted(members.keys() - set(layers.order)):
        errors.append(f"Workspace crate {name} is missing from the native layer order.")
    for name in sorted(set(layers.order) - members.keys()):
        errors.append(f"Native layer order lists {name}, which is not a workspace crate.")
    if bool(layers.core_prefix) != bool(layers.product_prefix):
        errors.append("The native layers must set core-prefix and product-prefix together.")
    if not layers.python_boundary:
        errors.append("The native layers must list at least one python-boundary crate.")
    for role, name in (
        *(("python-boundary", name) for name in layers.python_boundary),
        ("polyglot-floor", layers.polyglot_floor),
    ):
        if name not in layers.order:
            errors.append(f"Native layer {role} {name!r} is not in the layer order.")
    return errors


def _member_manifests(*, root: Path, workspace: dict[str, Any]) -> dict[str, Path]:
    manifests: dict[str, Path] = {}
    for pattern in workspace.get("workspace", {}).get("members", ()):
        for directory in sorted(root.glob(pattern)):
            path: Path = directory / "Cargo.toml"
            manifests[_read_toml(path)["package"]["name"]] = path
    return manifests


def _dependency_tables(manifest: dict[str, Any]) -> list[dict[str, Any]]:
    """Every dependency table of `manifest`, including the target-specific ones."""
    tables: list[dict[str, Any]] = [manifest.get(table, {}) for table in DEPENDENCY_TABLES]
    for target in manifest.get("target", {}).values():
        tables.extend(target.get(table, {}) for table in DEPENDENCY_TABLES)
    return tables


def _direct_dependencies(*, manifest: dict[str, Any], shared: dict[str, Any]) -> set[str]:
    names: set[str] = set()
    for table in _dependency_tables(manifest):
        for key, spec in table.items():
            names.add(_package_name(key=key, spec=spec, shared=shared))
    return names


def _package_name(*, key: str, spec: Any, shared: dict[str, Any]) -> str:
    """Resolve a dependency key to its package, following `package` renames and inheritance."""
    if isinstance(spec, dict) and spec.get("workspace") is True:
        spec = shared.get(key)
    renamed: Any = spec.get("package") if isinstance(spec, dict) else None
    return renamed if isinstance(renamed, str) else key


def _lock_graph(lockfile: Path) -> dict[str, set[str]]:
    graph: dict[str, set[str]] = {}
    for package in _read_toml(lockfile).get("package", ()):
        dependencies: set[str] = {entry.split(" ")[0] for entry in package.get("dependencies", ())}
        graph.setdefault(package["name"], set()).update(dependencies)
    return graph


def _reachable(*, direct: set[str], graph: dict[str, set[str]]) -> set[str]:
    seen: set[str] = set()
    pending: list[str] = list(direct)
    while pending:
        current: str = pending.pop()
        if current not in seen:
            seen.add(current)
            pending.extend(graph.get(current, ()))
    return seen


def _reaches(*, reachable: set[str], package: str) -> bool:
    return any(name == package or name.startswith(f"{package}-") for name in reachable)


def _read_toml(path: Path) -> dict[str, Any]:
    with path.open("rb") as handle:
        return tomllib.load(handle)
