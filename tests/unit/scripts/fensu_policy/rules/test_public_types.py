import pytest
from fensu import RuleCase, RuleFile, RuleResult, evaluate_rule

from scripts.fensu_policy.rules.public_types import public_signature_types_exported
from tests.unit.scripts.fensu_policy.rules._test_types import PublicTypesTestCase

_ORDERS: str = (
    "from dagnet.models import OrderDefinition\n"
    "from shop._helpers.lines import LineSpec\n"
    "__all__ = ('order',)\n"
    "def order(line: LineSpec) -> OrderDefinition | None: ...\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        PublicTypesTestCase(
            description="planted dagnet and private types no public module exports fault",
            files=(RuleFile(path="src/shop/orders.py", source=_ORDERS),),
            expected_fault_count=2,
        ),
        PublicTypesTestCase(
            description="types exported by any public module pass, also through re-exports",
            files=(
                RuleFile(path="src/shop/orders.py", source=_ORDERS),
                RuleFile(
                    path="src/shop/_helpers/lines.py",
                    source="from shop._native import LineSpec\n",
                ),
                RuleFile(
                    path="src/shop/catalog.py",
                    source=(
                        "from dagnet.models import OrderDefinition as OrderDefinition\n"
                        "from shop._native import LineSpec as LineSpec\n"
                        "__all__ = ('LineSpec', 'OrderDefinition')\n"
                    ),
                ),
            ),
            expected_fault_count=0,
        ),
        PublicTypesTestCase(
            description="a type exported by the signature's own module passes",
            files=(
                RuleFile(
                    path="src/shop/orders.py",
                    source=(
                        "from dagnet.models import OrderDefinition\n"
                        "__all__ = ('OrderDefinition', 'order')\n"
                        "def order() -> OrderDefinition: ...\n"
                    ),
                ),
            ),
            expected_fault_count=0,
        ),
        PublicTypesTestCase(
            description="private names, other packages and unexported functions pass",
            files=(
                RuleFile(
                    path="src/shop/history.py",
                    source=(
                        "from collections.abc import Mapping\n"
                        "from dagnet.models import OrderDefinition\n"
                        "from shop._native import _NativeHistory\n"
                        "__all__ = ('History',)\n"
                        "class History(_NativeHistory):\n"
                        "    def rows(self) -> Mapping[str, int]: ...\n"
                        "def _orders() -> OrderDefinition: ...\n"
                    ),
                ),
            ),
            expected_fault_count=0,
        ),
        PublicTypesTestCase(
            description="a class's public attributes and methods are its signature",
            files=(
                RuleFile(
                    path="src/shop/customers.py",
                    source=(
                        "from dagnet.models import CustomerRef, Segment\n"
                        "__all__ = ('Customer',)\n"
                        "class Customer:\n"
                        "    segment: Segment\n"
                        "    def ref(self) -> 'CustomerRef': ...\n"
                    ),
                ),
            ),
            expected_fault_count=2,
        ),
        PublicTypesTestCase(
            description="every overload of a function is its signature",
            files=(
                RuleFile(
                    path="src/shop/orders.py",
                    source=(
                        "from typing import overload\n"
                        "from dagnet.models import RetryPolicy\n"
                        "__all__ = ('order',)\n"
                        "@overload\n"
                        "def order(function: object) -> object: ...\n"
                        "@overload\n"
                        "def order(*, retry: RetryPolicy | None = None) -> object: ...\n"
                    ),
                ),
            ),
            expected_fault_count=1,
        ),
        PublicTypesTestCase(
            description="an unexported type defined beside the signature faults",
            files=(
                RuleFile(
                    path="src/shop/orders.py",
                    source=(
                        "from typing import TypeVar\n"
                        "T = TypeVar('T')\n"
                        "__all__ = ('order',)\n"
                        "class Hidden: ...\n"
                        "def order(value: T) -> Hidden: ...\n"
                    ),
                ),
            ),
            expected_fault_count=1,
        ),
        PublicTypesTestCase(
            description="an allowed signature passes",
            files=(RuleFile(path="src/shop/orders.py", source=_ORDERS),),
            allowed=("shop.orders.order=Only the compiler calls it.",),
            expected_fault_count=0,
        ),
        PublicTypesTestCase(
            description="an allowed entry that names no unexported type faults",
            files=(RuleFile(path="src/shop/catalog.py", source="__all__ = ()\n"),),
            allowed=("shop.orders.order=Only the compiler calls it.",),
            expected_fault_count=1,
        ),
        PublicTypesTestCase(
            description="a re-exported function's signature is checked where it is defined",
            files=(
                RuleFile(
                    path="src/shop/audits.py",
                    source=(
                        "from shop._helpers.reading import read_audit as read_audit\n"
                        "__all__ = ('read_audit',)\n"
                    ),
                ),
                RuleFile(
                    path="src/shop/_helpers/reading.py",
                    source=(
                        "from shop._helpers.models import AuditDefinition\n"
                        "def read_audit() -> AuditDefinition: ...\n"
                    ),
                ),
            ),
            expected_fault_count=1,
        ),
        PublicTypesTestCase(
            description="a re-exported class's members are checked where it is defined",
            files=(
                RuleFile(
                    path="src/shop/customers.py",
                    source=(
                        "from shop._helpers.models import Customer as Customer\n"
                        "__all__ = ('Customer',)\n"
                    ),
                ),
                RuleFile(
                    path="src/shop/_helpers/models.py",
                    source=(
                        "from dagnet.models import Segment\nclass Customer:\n    segment: Segment\n"
                    ),
                ),
            ),
            expected_fault_count=1,
        ),
        PublicTypesTestCase(
            description="inherited members are checked, and the base class needs no export",
            files=(
                RuleFile(
                    path="src/shop/orders.py",
                    source=(
                        "from shop._helpers.base import BaseOrder\n"
                        "__all__ = ('Order',)\n"
                        "class Order(BaseOrder): ...\n"
                    ),
                ),
                RuleFile(
                    path="src/shop/_helpers/base.py",
                    source=(
                        "from dagnet.models import Segment\n"
                        "from shop._helpers.lines import LineSpec\n"
                        "class BaseOrder:\n"
                        "    segment: Segment\n"
                        "    def lines(self) -> LineSpec: ...\n"
                    ),
                ),
            ),
            expected_fault_count=2,
        ),
        PublicTypesTestCase(
            description="an allowed private type passes in every signature that names it",
            files=(
                RuleFile(
                    path="src/shop/orders.py",
                    source=(
                        "from shop._helpers.adapter import Adapter\n"
                        "__all__ = ('Order', 'order')\n"
                        "class Order:\n"
                        "    adapter: Adapter\n"
                        "def order(adapter: Adapter) -> None: ...\n"
                    ),
                ),
            ),
            allowed=("shop._helpers.adapter.Adapter=An adapter internal users never call.",),
            expected_fault_count=0,
        ),
        PublicTypesTestCase(
            description="no configured package faults instead of checking nothing",
            files=(RuleFile(path="src/shop/orders.py", source=_ORDERS),),
            packages=(),
            expected_fault_count=1,
        ),
        PublicTypesTestCase(
            description="a package without public modules faults instead of checking nothing",
            files=(RuleFile(path="src/shop/orders.py", source=_ORDERS),),
            packages=("src/removed",),
            expected_fault_count=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_public_modules_when_checking_signature_types_then_unexported_types_fault(
    test_case: PublicTypesTestCase,
) -> None:
    result: RuleResult = evaluate_rule(
        rule=public_signature_types_exported,
        test_case=RuleCase(
            description=test_case.description,
            source=test_case.files[0].source,
            path=test_case.files[0].path,
            expected_fault_count=test_case.expected_fault_count,
            files=test_case.files[1:],
        ),
        rule_options={"packages": list(test_case.packages), "allowed": list(test_case.allowed)},
    )

    assert result.fault_count == test_case.expected_fault_count, result.faults
