"""Rule keeping every type a public SQLBuild signature names importable from a public module."""

from __future__ import annotations

from pathlib import Path

from fensu import Family, Fault, Project, RuleContext, rule

from scripts.fensu_policy._helpers.public_types import public_surfaces, unexported_types
from scripts.fensu_policy._helpers.unused_state import reasoned_entries
from scripts.fensu_policy.constants import (
    POLICY_CONFIG_FILE,
    PUBLIC_TYPE_ALLOWED,
    PUBLIC_TYPE_PACKAGES,
)
from scripts.fensu_policy.models import PublicSurface, UnexportedType


@rule(
    code="XSB086",
    family=Family.CUSTOM,
    slug="public-signature-types-exported",
    message="a public signature names a type that no public module exports",
    remediation=(
        "Add the type to `__all__` of this module, in both its source and its stub, or import it "
        "from the public module that exports it; users must never need a dagnet or private "
        "sqlbuild import."
    ),
    cacheable=False,
    options=(PUBLIC_TYPE_PACKAGES, PUBLIC_TYPE_ALLOWED),
)
def public_signature_types_exported(*, project: Project, ctx: RuleContext) -> list[Fault]:
    del project
    packages: tuple[str, ...] = ctx.option(PUBLIC_TYPE_PACKAGES)
    problems: list[str] = [] if packages else ["packages lists no package, so nothing is checked"]
    allowed: dict[str, str]
    malformed: list[str]
    allowed, malformed = reasoned_entries(entries=ctx.option(PUBLIC_TYPE_ALLOWED))
    problems.extend(f"allowed entry {entry!r} needs `module.name=reason`" for entry in malformed)
    used: set[str] = set()
    faults: list[Fault] = []
    package: str
    for package in packages:
        modules: tuple[Path, ...] = ctx.project.glob(path=package, pattern="[!_]*.py")
        if not modules:
            problems.append(f"package {package} has no public module; fix or remove the entry")
            continue
        directory: Path = modules[0].parent
        surfaces: dict[str, PublicSurface] = public_surfaces(
            package=directory.name, modules=modules
        )
        module: str
        surface: PublicSurface
        for module, surface in surfaces.items():
            if surface.exports != surface.source_exports:
                faults.append(
                    ctx.fault_for(
                        path=surface.path,
                        line=1,
                        column=0,
                        message=(
                            f"{module} lists different names in __all__ of its stub and its "
                            "source; list every export in both"
                        ),
                    )
                )
            unexported: UnexportedType
            for unexported in unexported_types(
                root=directory.parent, module=module, surface=surface, surfaces=surfaces
            ):
                private_type: str = f"{unexported.origin}.{unexported.name}"
                allowance: str | None = next(
                    (key for key in (unexported.signature, private_type) if key in allowed), None
                )
                if allowance is not None:
                    used.add(allowance)
                    continue
                faults.append(
                    ctx.fault_for(
                        path=unexported.path,
                        line=unexported.line,
                        column=0,
                        message=(
                            f"{unexported.signature} names {unexported.name} from "
                            f"{unexported.origin}, which no public module exports"
                        ),
                    )
                )
    problems.extend(
        f"allowed entry {signature} names no unexported type or signature; remove it"
        for signature in allowed
        if signature not in used
    )
    return [ctx.path_fault(path=POLICY_CONFIG_FILE, message=problem) for problem in problems] + (
        faults
    )
