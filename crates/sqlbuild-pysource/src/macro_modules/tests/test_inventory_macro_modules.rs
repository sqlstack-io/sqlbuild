use crate::macro_modules::tests::helpers::{expected_rows, inventory_rows};
use crate::macro_modules::tests::test_types::{
    InventoryMacroModulesTestCase, NativeParseErrorTestCase,
};

const SHARED: (&str, &str) = (
    "sql/macros/b.py",
    "def b():\n    pass\n\n\ndef c():\n    pass\n",
);

#[test]
fn given_macro_modules_when_inventoried_then_python_analysis_agrees() {
    let test_cases = [
        InventoryMacroModulesTestCase {
            description: "a clean project lists exports, signatures, dependencies and load order",
            sources: &[
                (
                    "sql/macros/shared.py",
                    "def shared(value, /, other, *rest, key, **options):\n    return value\n",
                ),
                (
                    "sql/macros/orders.py",
                    "from .shared import shared as render\n\n\ndef _helper():\n    return \
                     render(1)\n\n\n@decorated\nasync \\\n  def orders():\n    return _helper()\n",
                ),
            ],
            expected_exports: &[
                ("orders", 1, &[], 9, &["shared"]),
                (
                    "shared",
                    0,
                    &["value", "other", "rest", "key", "options"],
                    1,
                    &[],
                ),
            ],
            expected_faults: &[],
            expected_modules: Some(&[
                (0, "sql.macros.shared", &[]),
                (1, "sql.macros.orders", &["sql.macros.shared"]),
            ]),
        },
        InventoryMacroModulesTestCase {
            description: "module-level uses report the first name in breadth-first order",
            sources: &[
                SHARED,
                (
                    "sql/macros/a.py",
                    "from sql.macros.b import b, c\n_Y = [[c], b]\n\n\ndef a():\n    return 1\n",
                ),
            ],
            expected_exports: &[("b", 0, &[], 1, &[]), ("c", 0, &[], 5, &[])],
            expected_faults: &[(
                1,
                "Macro module 'sql/macros/a.py' uses imported macro 'b' outside an ordinary function \
                 body; call imported macros directly from module-level macro or helper functions",
            )],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "elif branches nest as CPython's orelse",
            sources: &[
                SHARED,
                (
                    "sql/macros/a.py",
                    "from sql.macros.b import b, c\nif x:\n    pass\nelif c:\n    pass\nelse:\n    \
                     b\n\n\ndef a():\n    return 1\n",
                ),
            ],
            expected_exports: &[("b", 0, &[], 1, &[]), ("c", 0, &[], 5, &[])],
            expected_faults: &[(
                1,
                "Macro module 'sql/macros/a.py' uses imported macro 'c' outside an ordinary function \
                 body; call imported macros directly from module-level macro or helper functions",
            )],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "a public function under a top-level if faults with its line",
            sources: &[(
                "sql/macros/a.py",
                "if True:\n    def under_if(e):\n        return e\n",
            )],
            expected_exports: &[],
            expected_faults: &[(
                0,
                "Macro module 'sql/macros/a.py' defines function 'under_if' inside a top-level block \
                 at line 2; define macros at the module's top level, and give functions \
                 inside blocks a leading underscore",
            )],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "a public function in an except branch faults after a private one in try",
            sources: &[(
                "sql/macros/a.py",
                "try:\n    def _helper():\n        return 1\nexcept ImportError:\n    def \
                 fallback():\n        return 1\n\n\ndef a():\n    return 1\n",
            )],
            expected_exports: &[],
            expected_faults: &[(
                0,
                "Macro module 'sql/macros/a.py' defines function 'fallback' inside a top-level block \
                 at line 5; define macros at the module's top level, and give functions \
                 inside blocks a leading underscore",
            )],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "a decorated public function in a block nested in a loop faults at def",
            sources: &[(
                "sql/macros/a.py",
                "for _x in []:\n    if _x:\n        @_x\n        def shape():\n            pass\n",
            )],
            expected_exports: &[],
            expected_faults: &[(
                0,
                "Macro module 'sql/macros/a.py' defines function 'shape' inside a top-level block \
                 at line 4; define macros at the module's top level, and give functions \
                 inside blocks a leading underscore",
            )],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "an import fallback, other names in blocks and names in functions load",
            sources: &[(
                "sql/macros/a.py",
                "try:\n    import yaml\nexcept ImportError:\n    yaml = None\n\n\nif True:\n    \
                 class Shape:\n        pass\n    _private = 1\n\n\ndef a():\n    if True:\n        \
                 value = 1\n    return value\n",
            )],
            expected_exports: &[("a", 0, &[], 13, &[])],
            expected_faults: &[],
            expected_modules: Some(&[(0, "sql.macros.a", &[])]),
        },
        InventoryMacroModulesTestCase {
            description: "function bodies report the first dynamic use in depth-first order",
            sources: &[
                SHARED,
                (
                    "sql/macros/a.py",
                    "from sql.macros.b import b, c\n\n\ndef a():\n    return f(b, [c])\n",
                ),
            ],
            expected_exports: &[("b", 0, &[], 1, &[]), ("c", 0, &[], 5, &[])],
            expected_faults: &[(
                1,
                "Macro module 'sql/macros/a.py' uses imported macro 'b' dynamically; call imported \
                 macros directly",
            )],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "a faulty module is dropped and the rest are still inventoried",
            sources: &[
                ("sql/macros/bad.py", "PUBLIC = 1\n"),
                ("sql/macros/good.py", "def good():\n    return 1\n"),
            ],
            expected_exports: &[("good", 1, &[], 1, &[])],
            expected_faults: &[(
                0,
                "Macro module 'sql/macros/bad.py' declaration 'PUBLIC' must be underscore-private",
            )],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "an import cycle faults, then its importer fails once the cycle is gone",
            sources: &[
                (
                    "sql/macros/a.py",
                    "from sql.macros.b import b\n\n\ndef a():\n    return b()\n",
                ),
                (
                    "sql/macros/b.py",
                    "from sql.macros.a import a\n\n\ndef b():\n    return a()\n",
                ),
            ],
            expected_exports: &[],
            expected_faults: &[
                (
                    0,
                    "Macro import cycle in 'sql/macros/a.py': sql.macros.a -> sql.macros.b -> sql.macros.a",
                ),
                (
                    1,
                    "Macro module 'sql/macros/b.py' imports project package 'sql.macros.a' instead of a \
                     macro module",
                ),
            ],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "a local call cycle reachable from an export faults",
            sources: &[(
                "sql/macros/a.py",
                "def _h():\n    return a()\n\n\ndef a():\n    return _h()\n",
            )],
            expected_exports: &[],
            expected_faults: &[(0, "Macro call cycle in 'sql/macros/a.py': a -> _h -> a")],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "modules sharing a dotted name each fault",
            sources: &[
                ("sql/macros/a/b.py", "def first():\n    pass\n"),
                ("sql/macros/a.b.py", "def second():\n    pass\n"),
                ("sql/macros/c.py", "def third():\n    pass\n"),
            ],
            expected_exports: &[("third", 2, &[], 1, &[])],
            expected_faults: &[
                (
                    0,
                    "Macro module path collision for 'sql.macros.a.b': sql/macros/a/b.py and sql/macros/a.b.py",
                ),
                (
                    1,
                    "Macro module path collision for 'sql.macros.a.b': sql/macros/a/b.py and sql/macros/a.b.py",
                ),
            ],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "repeated export names fault without blocking the load plan",
            sources: &[
                ("sql/macros/a.py", "def same():\n    pass\n"),
                ("sql/macros/b.py", "def same():\n    pass\n"),
                ("sql/macros/c.py", "def same():\n    pass\n"),
            ],
            expected_exports: &[],
            expected_faults: &[
                (
                    1,
                    "Macro name collision for 'same': sql/macros/a.py and sql/macros/b.py",
                ),
                (2, "Macro name collision for 'same' at sql/macros/c.py"),
            ],
            expected_modules: Some(&[
                (0, "sql.macros.a", &[]),
                (1, "sql.macros.b", &[]),
                (2, "sql.macros.c", &[]),
            ]),
        },
        InventoryMacroModulesTestCase {
            description: "macros passed by keyword to the jinja helper are dependencies",
            sources: &[
                SHARED,
                (
                    "sql/macros/a.py",
                    "from sqlbuild.macros import jinja as _jinja\nfrom sql.macros.b import b\n\n\n\
                     def cents(column):\n    return column\n\n\ndef total(column):\n    return \
                     _jinja('{{ b() }} {{ cents(column) }}', column=column, cents=cents, b=b)\n",
                ),
            ],
            expected_exports: &[
                ("b", 0, &[], 1, &[]),
                ("c", 0, &[], 5, &[]),
                ("cents", 1, &["column"], 5, &[]),
                ("total", 1, &["column"], 9, &["b", "cents"]),
            ],
            expected_faults: &[],
            expected_modules: Some(&[
                (0, "sql.macros.b", &[]),
                (1, "sql.macros.a", &["sql.macros.b"]),
            ]),
        },
        InventoryMacroModulesTestCase {
            description: "a macro passed positionally to the jinja helper is still dynamic",
            sources: &[(
                "sql/macros/a.py",
                "from sqlbuild.macros import jinja\n\n\ndef cents():\n    return 1\n\n\n\
                 def total():\n    return jinja('{{ cents() }}', cents)\n",
            )],
            expected_exports: &[],
            expected_faults: &[(
                0,
                "Macro module 'sql/macros/a.py' uses local helper 'cents' dynamically; call local \
                 macros and helpers directly",
            )],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "a jinja helper from another module does not pass macros",
            sources: &[(
                "sql/macros/a.py",
                "from templates import jinja\n\n\ndef cents():\n    return 1\n\n\n\
                 def total():\n    return jinja('{{ cents() }}', cents=cents)\n",
            )],
            expected_exports: &[],
            expected_faults: &[(
                0,
                "Macro module 'sql/macros/a.py' uses local helper 'cents' dynamically; call local \
                 macros and helpers directly",
            )],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "a jinja binding reassigned at module level does not pass macros",
            sources: &[(
                "sql/macros/a.py",
                "from sqlbuild.macros import jinja as _jinja\n_jinja = print\n\n\ndef cents():\n    return 1\n\n\ndef total():\n    return _jinja('{{ cents() }}', cents=cents)\n",
            )],
            expected_exports: &[],
            expected_faults: &[(
                0,
                "Macro module 'sql/macros/a.py' uses local helper 'cents' dynamically; call local \
                 macros and helpers directly",
            )],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "a jinja binding imported again from another module does not pass macros",
            sources: &[(
                "sql/macros/a.py",
                "from sqlbuild.macros import jinja as _jinja\nfrom templates import render as _jinja\n\n\ndef cents():\n    return 1\n\n\ndef total():\n    return _jinja('{{ cents() }}', cents=cents)\n",
            )],
            expected_exports: &[],
            expected_faults: &[(
                0,
                "Macro module 'sql/macros/a.py' uses local helper 'cents' dynamically; call local \
                 macros and helpers directly",
            )],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "a jinja binding declared global in a function does not pass macros",
            sources: &[(
                "sql/macros/a.py",
                "from sqlbuild.macros import jinja as _jinja\n\n\ndef _setup():\n    global _jinja\n    _jinja = print\n\n\ndef cents():\n    return 1\n\n\ndef total():\n    return _jinja('{{ cents() }}', cents=cents)\n",
            )],
            expected_exports: &[],
            expected_faults: &[(
                0,
                "Macro module 'sql/macros/a.py' uses local helper 'cents' dynamically; call local \
                 macros and helpers directly",
            )],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "a star import after the jinja binding does not pass macros",
            sources: &[(
                "sql/macros/a.py",
                "from sqlbuild.macros import jinja as _jinja\nfrom templates import *\n\n\ndef cents():\n    return 1\n\n\ndef total():\n    return _jinja('{{ cents() }}', cents=cents)\n",
            )],
            expected_exports: &[],
            expected_faults: &[(
                0,
                "Macro module 'sql/macros/a.py' uses local helper 'cents' dynamically; call local \
                 macros and helpers directly",
            )],
            expected_modules: None,
        },
        InventoryMacroModulesTestCase {
            description: "a jinja binding shadowed in the function does not pass macros",
            sources: &[(
                "sql/macros/a.py",
                "from sqlbuild.macros import jinja\n\n\ndef cents():\n    return 1\n\n\n\
                 def total(jinja):\n    return jinja('{{ cents() }}', cents=cents)\n",
            )],
            expected_exports: &[],
            expected_faults: &[(
                0,
                "Macro module 'sql/macros/a.py' uses local helper 'cents' dynamically; call local \
                 macros and helpers directly",
            )],
            expected_modules: None,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            inventory_rows(test_case.sources),
            Ok(expected_rows(
                test_case.expected_exports,
                test_case.expected_faults,
                test_case.expected_modules,
            )),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_source_ruff_rejects_when_inventoried_then_native_error_names_module() {
    let test_cases = [NativeParseErrorTestCase {
        description: "a source CPython was said to accept but ruff rejects is a native error",
        sources: &[("sql/macros/a.py", "def a(:\n")],
        expected_message_prefix: "Native macro module analysis cannot parse 'sql/macros/a.py', which \
                                  CPython accepted: ",
    }];
    for test_case in test_cases {
        assert!(
            inventory_rows(test_case.sources)
                .is_err_and(|message| message.starts_with(test_case.expected_message_prefix)),
            "{}",
            test_case.description
        );
    }
}
