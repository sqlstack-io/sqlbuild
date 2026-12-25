"""Read public module surfaces and find signature types no public module exports."""

from __future__ import annotations

import ast
import importlib.machinery
import importlib.util
from functools import cache
from pathlib import Path

from scripts.fensu_policy.constants import (
    CONSTRUCTOR_NAME,
    PUBLIC_EXPORTS_NAME,
    TYPE_VARIABLE_FACTORIES,
    UPSTREAM_TYPE_PACKAGES,
)
from scripts.fensu_policy.models import PublicSurface, UnexportedType


def public_surfaces(*, package: str, modules: tuple[Path, ...]) -> dict[str, PublicSurface]:
    """The public top-level modules of `package`, keyed by dotted name; a stub wins over its .py."""

    surfaces: dict[str, PublicSurface] = {}
    path: Path
    for path in sorted(modules):
        stub: Path = path.with_suffix(".pyi")
        source: ast.Module = _parsed(path=path)
        tree: ast.Module = _parsed(path=stub) if stub.exists() else source
        surfaces[f"{package}.{path.stem}"] = PublicSurface(
            path=stub if stub.exists() else path,
            tree=tree,
            exports=_all_names(tree=tree),
            source_exports=_all_names(tree=source),
        )
    return surfaces


def unexported_types(
    *, root: Path, module: str, surface: PublicSurface, surfaces: dict[str, PublicSurface]
) -> list[UnexportedType]:
    """Checked-package types in public signatures that no public module exports."""

    package: str = module.split(".")[0]
    exported: set[tuple[str, str]] = _exported_definitions(root=root, surfaces=surfaces)
    found: dict[tuple[str, str], UnexportedType] = {}
    label: str
    for label in sorted(surface.exports):
        definition: tuple[str, Path, list[ast.stmt]] | None = _definition(
            root=root, module=module, surface=surface, label=label
        )
        if definition is None:
            continue
        owner_module: str
        path: Path
        node: ast.stmt
        for owner_module, path, node in _with_bases(root=root, definition=definition):
            tree: ast.Module = _parsed(path=path)
            imports: dict[str, tuple[str, str]] = _imports(module=owner_module, tree=tree)
            local: frozenset[str] = _defined_names(tree=tree)
            name: str
            line: int
            for name, line in _signature_names(node=node):
                if name.startswith("_") or (name not in imports and name not in local):
                    continue
                origin: tuple[str, str] = (
                    _defined_at(root=root, binding=imports[name])
                    if name in imports
                    else (owner_module, name)
                )
                if origin[0].split(".")[0] not in UPSTREAM_TYPE_PACKAGES | {package}:
                    continue
                if origin in exported:
                    continue
                found.setdefault(
                    (label, name),
                    UnexportedType(
                        path=path,
                        line=line,
                        name=name,
                        signature=f"{module}.{label}",
                        origin=origin[0],
                    ),
                )
    return list(found.values())


def _with_bases(
    *, root: Path, definition: tuple[str, Path, list[ast.stmt]]
) -> list[tuple[str, Path, ast.stmt]]:
    """Each node of `definition`, then each class it inherits; inherited members are public too."""

    owner_module: str
    path: Path
    nodes: list[ast.stmt]
    owner_module, path, nodes = definition
    pending: list[tuple[str, Path, ast.stmt]] = [(owner_module, path, node) for node in nodes]
    seen: set[tuple[Path, int]] = set()
    walked: list[tuple[str, Path, ast.stmt]] = []
    while pending:
        current: tuple[str, Path, ast.stmt] = pending.pop(0)
        key: tuple[Path, int] = (current[1], current[2].lineno)
        if key in seen:
            continue
        seen.add(key)
        walked.append(current)
        statement: ast.stmt = current[2]
        if isinstance(statement, ast.ClassDef):
            pending.extend(
                _base_classes(root=root, owner_module=current[0], path=current[1], node=statement)
            )
    return walked


def _base_classes(
    *, root: Path, owner_module: str, path: Path, node: ast.ClassDef
) -> list[tuple[str, Path, ast.stmt]]:
    imports: dict[str, tuple[str, str]] = _imports(module=owner_module, tree=_parsed(path=path))
    bases: list[tuple[str, Path, ast.stmt]] = []
    base: ast.expr
    for base in node.bases:
        if not isinstance(base, ast.Name):
            continue
        base_module: str
        name: str
        base_module, name = _defined_at(
            root=root, binding=imports.get(base.id, (owner_module, base.id))
        )
        base_path: Path | None = _module_file(root=root, module=base_module)
        if base_path is None:
            continue
        bases.extend(
            (base_module, base_path, statement)
            for statement in _parsed(path=base_path).body
            if isinstance(statement, ast.ClassDef) and statement.name == name
        )
    return bases


def _definition(
    *, root: Path, module: str, surface: PublicSurface, label: str
) -> tuple[str, Path, list[ast.stmt]] | None:
    """Every overload defining an exported name: its own class or function, or a re-export."""

    binding: tuple[str, str] = _imports(module=module, tree=surface.tree).get(
        label, (module, label)
    )
    owner_module: str
    name: str
    owner_module, name = _defined_at(root=root, binding=binding)
    path: Path | None = (
        surface.path if owner_module == module else _module_file(root=root, module=owner_module)
    )
    if path is None:
        return None
    nodes: list[ast.stmt] = [
        node
        for node in _parsed(path=path).body
        if _label(node=node) == name
        and (
            owner_module == module
            or isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef))
        )
    ]
    return (owner_module, path, nodes) if nodes else None


def _defined_names(*, tree: ast.Module) -> frozenset[str]:
    names: set[str] = set()
    node: ast.stmt
    for node in tree.body:
        label: str | None = _label(node=node)
        if label is not None:
            names.add(label)
        elif isinstance(node, ast.Assign) and not _is_type_variable(value=node.value):
            names.update(target.id for target in node.targets if isinstance(target, ast.Name))
    return frozenset(names)


def _is_type_variable(*, value: ast.expr) -> bool:
    return (
        isinstance(value, ast.Call)
        and isinstance(value.func, ast.Name)
        and value.func.id in TYPE_VARIABLE_FACTORIES
    )


def _exported_definitions(
    *, root: Path, surfaces: dict[str, PublicSurface]
) -> set[tuple[str, str]]:
    exported: set[tuple[str, str]] = set()
    module: str
    surface: PublicSurface
    for module, surface in surfaces.items():
        imports: dict[str, tuple[str, str]] = _imports(module=module, tree=surface.tree)
        name: str
        for name in surface.exports:
            binding: tuple[str, str] = imports.get(name, (module, name))
            exported.add(_defined_at(root=root, binding=binding))
    return exported


def _defined_at(*, root: Path, binding: tuple[str, str]) -> tuple[str, str]:
    seen: set[tuple[str, str]] = set()
    while binding not in seen:
        seen.add(binding)
        path: Path | None = _module_file(root=root, module=binding[0])
        if path is None:
            return binding
        imported: tuple[str, str] | None = _imports(module=binding[0], tree=_parsed(path=path)).get(
            binding[1]
        )
        if imported is None:
            return binding
        binding = imported
    return binding


def _module_file(*, root: Path, module: str) -> Path | None:
    """`module`'s stub or source under `root`, or in its installed upstream package."""

    top: str = module.split(".")[0]
    upstream: Path | None = _installed_root(package=top) if top in UPSTREAM_TYPE_PACKAGES else None
    base: Path = (upstream or root).joinpath(*module.split("."))
    candidate: Path
    for candidate in (
        base.with_suffix(".pyi"),
        base.with_suffix(".py"),
        base / "__init__.pyi",
        base / "__init__.py",
    ):
        if candidate.is_file():
            return candidate
    return None


@cache
def _installed_root(*, package: str) -> Path | None:
    spec: importlib.machinery.ModuleSpec | None = importlib.util.find_spec(package)
    locations: list[str] = list(spec.submodule_search_locations or []) if spec else []
    return Path(locations[0]).parent if locations else None


@cache
def _parsed(*, path: Path) -> ast.Module:
    return ast.parse(path.read_text(encoding="utf-8"))


def _all_names(*, tree: ast.Module) -> frozenset[str]:
    node: ast.stmt
    for node in tree.body:
        if (
            isinstance(node, ast.Assign)
            and any(
                isinstance(target, ast.Name) and target.id == PUBLIC_EXPORTS_NAME
                for target in node.targets
            )
            and isinstance(node.value, (ast.Tuple, ast.List))
        ):
            return frozenset(
                item.value
                for item in node.value.elts
                if isinstance(item, ast.Constant) and isinstance(item.value, str)
            )
    return frozenset()


def _imports(*, module: str, tree: ast.Module) -> dict[str, tuple[str, str]]:
    names: dict[str, tuple[str, str]] = {}
    statements: list[ast.stmt] = list(tree.body)
    statement: ast.stmt
    for statement in tree.body:
        if isinstance(statement, ast.If):
            statements.extend(statement.body)
    node: ast.stmt
    for node in statements:
        if not isinstance(node, ast.ImportFrom):
            continue
        origin: str | None = node.module
        if node.level:
            parent: list[str] = module.split(".")[: -node.level]
            origin = ".".join([*parent, *([node.module] if node.module else [])])
        if not origin:
            continue
        alias: ast.alias
        for alias in node.names:
            names[alias.asname or alias.name] = (origin, alias.name)
    return names


def _label(*, node: ast.stmt) -> str | None:
    if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
        return node.name
    if isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name):
        return node.target.id
    return None


def _signature_names(*, node: ast.stmt) -> list[tuple[str, int]]:
    annotations: list[ast.expr] = []
    if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
        annotations.extend(_function_annotations(function=node))
    elif isinstance(node, ast.ClassDef):
        item: ast.stmt
        for item in node.body:
            if isinstance(item, (ast.FunctionDef, ast.AsyncFunctionDef)) and (
                not item.name.startswith("_") or item.name == CONSTRUCTOR_NAME
            ):
                annotations.extend(_function_annotations(function=item))
            elif (
                isinstance(item, ast.AnnAssign)
                and isinstance(item.target, ast.Name)
                and not item.target.id.startswith("_")
            ):
                annotations.append(item.annotation)
    elif isinstance(node, ast.AnnAssign):
        annotations.append(node.annotation)
    names: list[tuple[str, int]] = []
    annotation: ast.expr
    for annotation in annotations:
        names.extend(_annotation_names(annotation=annotation))
    return names


def _function_annotations(*, function: ast.FunctionDef | ast.AsyncFunctionDef) -> list[ast.expr]:
    arguments: ast.arguments = function.args
    parameters: list[ast.arg | None] = [
        *arguments.posonlyargs,
        *arguments.args,
        *arguments.kwonlyargs,
        arguments.vararg,
        arguments.kwarg,
    ]
    annotations: list[ast.expr] = [
        parameter.annotation
        for parameter in parameters
        if parameter is not None and parameter.annotation is not None
    ]
    if function.returns is not None:
        annotations.append(function.returns)
    return annotations


def _annotation_names(*, annotation: ast.expr) -> list[tuple[str, int]]:
    if isinstance(annotation, ast.Constant) and isinstance(annotation.value, str):
        quoted: ast.expr = ast.parse(annotation.value, mode="eval").body
        return [(name, annotation.lineno) for name, _ in _annotation_names(annotation=quoted)]
    return [
        (child.id, child.lineno) for child in ast.walk(annotation) if isinstance(child, ast.Name)
    ]
