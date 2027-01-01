#[cfg(unix)]
use crate::project_files::tests::helpers::project_with_links;
use crate::project_files::tests::helpers::{combine, project_with};
#[cfg(unix)]
use crate::project_files::tests::test_types::CombineLinkTestCase;
use crate::project_files::tests::test_types::{CombineFailureTestCase, CombineTestCase};
use dagnet_discovery::toml::main::load_toml::load_toml;

const PROJECT: &str = "name = \"shop\"\nadapter = \"duckdb\"\nconfig_dir = \"config\"\n";

#[test]
fn given_a_project_when_combining_then_the_document_matches_one_project_file() {
    let test_cases = [
        CombineTestCase {
            description: "a project without config_dir is unchanged",
            files: &[(
                "sqlbuild_project.toml",
                "name = \"shop\"\n\n[targets.dev]\nschema = \"dev\"\n",
            )],
            expected_document: "name = \"shop\"\n\n[targets.dev]\nschema = \"dev\"\n",
            expected_files: &[],
            expected_origins: &[(&["targets", "dev"], None)],
        },
        CombineTestCase {
            description: "categories as files and nested folders join in path order",
            files: &[
                ("sqlbuild_project.toml", PROJECT),
                (
                    "config/connections.toml",
                    "[connections.lake]\npath = \"lake\"\n",
                ),
                (
                    "config/targets/prod/eu.toml",
                    "\n[targets.prod_eu]\nschema = \"eu\"\n",
                ),
                (
                    "config/targets/dev.toml",
                    "[targets.dev]\nschema = \"dev\"\n",
                ),
                (
                    "config/defaults.toml",
                    "[defaults]\nmaterialized = \"view\"\n",
                ),
                ("config/rules/main.toml", "[rules]\nseverity = \"error\"\n"),
                (
                    "config/rules/exceptions/b.toml",
                    "[[rules.rule_exceptions]]\nrule = \"B\"\n",
                ),
                (
                    "config/rules/exceptions/a.toml",
                    "# first\n[[rules.rule_exceptions]]\nrule = \"A1\"\n\n\
                     [[rules.rule_exceptions]]\nrule = \"A2\"\n",
                ),
            ],
            expected_document: "name = \"shop\"\nadapter = \"duckdb\"\nconfig_dir = \"config\"\n\n\
                                [connections.lake]\npath = \"lake\"\n\n\
                                [targets.dev]\nschema = \"dev\"\n\n\
                                [targets.prod_eu]\nschema = \"eu\"\n\n\
                                [defaults]\nmaterialized = \"view\"\n\n\
                                [[rules.rule_exceptions]]\nrule = \"A1\"\n\n\
                                [[rules.rule_exceptions]]\nrule = \"A2\"\n\n\
                                [[rules.rule_exceptions]]\nrule = \"B\"\n\n\
                                [rules]\nseverity = \"error\"\n",
            expected_files: &[
                "config/connections.toml",
                "config/targets/dev.toml",
                "config/targets/prod/eu.toml",
                "config/defaults.toml",
                "config/rules/exceptions/a.toml",
                "config/rules/exceptions/b.toml",
                "config/rules/main.toml",
            ],
            expected_origins: &[
                (
                    &["targets", "prod_eu", "schema"],
                    Some(("config/targets/prod/eu.toml", 2)),
                ),
                (
                    &["rules", "rule_exceptions", "1"],
                    Some(("config/rules/exceptions/a.toml", 5)),
                ),
                (
                    &["rules", "rule_exceptions", "2"],
                    Some(("config/rules/exceptions/b.toml", 1)),
                ),
                (&["rules", "severity"], Some(("config/rules/main.toml", 2))),
                (&["name"], None),
            ],
        },
        CombineTestCase {
            description: "an inline list and a list of tables join with each item's line",
            files: &[
                ("sqlbuild_project.toml", PROJECT),
                (
                    "config/rules/a.toml",
                    "[rules]\nrule_ignores = [\n  { rule = \"A\" },\n  { rule = \"B\" },\n]\n",
                ),
                (
                    "config/rules/b.toml",
                    "\n[[rules.rule_ignores]]\nrule = \"C\"\n",
                ),
            ],
            expected_document: "name = \"shop\"\nadapter = \"duckdb\"\nconfig_dir = \"config\"\n\n\
                                [[rules.rule_ignores]]\nrule = \"A\"\n\n\
                                [[rules.rule_ignores]]\nrule = \"B\"\n\n\
                                [[rules.rule_ignores]]\nrule = \"C\"\n",
            expected_files: &["config/rules/a.toml", "config/rules/b.toml"],
            expected_origins: &[
                (
                    &["rules", "rule_ignores", "1", "rule"],
                    Some(("config/rules/a.toml", 4)),
                ),
                (
                    &["rules", "rule_ignores", "2"],
                    Some(("config/rules/b.toml", 2)),
                ),
            ],
        },
    ];

    for test_case in test_cases {
        let directory = project_with(test_case.files);

        let combined = combine(&directory).expect(test_case.description);

        assert_eq!(
            combined.document,
            load_toml(test_case.expected_document).expect("expected TOML"),
            "{}",
            test_case.description
        );
        assert_eq!(
            combined.files, test_case.expected_files,
            "{}",
            test_case.description
        );
        for (path, expected_origin) in test_case.expected_origins {
            assert_eq!(
                combined
                    .origin_of(path)
                    .map(|origin| (origin.file.as_str(), origin.line)),
                *expected_origin,
                "{}: {path:?}",
                test_case.description
            );
        }
    }
}

#[test]
fn given_a_misplaced_or_repeated_setting_when_combining_then_the_error_names_its_files_and_lines() {
    let test_cases = [
        CombineFailureTestCase {
            description: "the same target in two files",
            files: &[
                ("sqlbuild_project.toml", PROJECT),
                ("config/targets/a.toml", "[targets.prod]\nschema = \"a\"\n"),
                (
                    "config/targets/b.toml",
                    "\n\n[targets.prod]\nschema = \"b\"\n",
                ),
            ],
            expected_message: "config/targets/b.toml:3 sets targets.prod, which \
                               config/targets/a.toml:1 already sets; each setting lives in one file",
        },
        CombineFailureTestCase {
            description: "a category as a file and a folder",
            files: &[
                ("sqlbuild_project.toml", PROJECT),
                ("config/targets.toml", "[targets.dev]\n"),
                ("config/targets/prod.toml", "[targets.prod]\n"),
            ],
            expected_message: "config/targets and config/targets.toml both hold targets; keep \
                               targets in one of them",
        },
        CombineFailureTestCase {
            description: "an unknown category",
            files: &[
                ("sqlbuild_project.toml", PROJECT),
                ("config/settings.toml", "[settings]\n"),
            ],
            expected_message: "config/settings.toml is not a configuration category; the folder \
                               holds only connections, targets, defaults, rules (as a .toml file \
                               or a folder), and every other section stays in sqlbuild_project.toml",
        },
        CombineFailureTestCase {
            description: "another category's section",
            files: &[
                ("sqlbuild_project.toml", PROJECT),
                (
                    "config/targets/dev.toml",
                    "[targets.dev]\n\n[connections.lake]\n",
                ),
            ],
            expected_message: "config/targets/dev.toml:3 holds [connections], which a targets \
                               file cannot hold; move it to config/connections.toml or \
                               config/connections/",
        },
        CombineFailureTestCase {
            description: "a section that stays in the project file",
            files: &[
                ("sqlbuild_project.toml", PROJECT),
                (
                    "config/rules.toml",
                    "[rules]\n\n[settings]\nsql_analysis = true\n",
                ),
            ],
            expected_message: "config/rules.toml:3 holds [settings], which a rules file cannot \
                               hold; move it to sqlbuild_project.toml",
        },
        CombineFailureTestCase {
            description: "a category in the project file and the folder",
            files: &[
                (
                    "sqlbuild_project.toml",
                    "name = \"shop\"\nconfig_dir = \"config\"\n\n[targets.dev]\n",
                ),
                ("config/targets/prod.toml", "[targets.prod]\n"),
            ],
            expected_message: "sqlbuild_project.toml:4 sets [targets], and config/targets/ holds \
                               targets too; set targets in one place",
        },
        CombineFailureTestCase {
            description: "a missing folder",
            files: &[("sqlbuild_project.toml", PROJECT)],
            expected_message: "sqlbuild_project.toml sets config_dir = \"config\", but config is \
                               not a folder in the project; create it or remove config_dir",
        },
        CombineFailureTestCase {
            description: "a folder outside the project",
            files: &[(
                "sqlbuild_project.toml",
                "name = \"shop\"\nconfig_dir = \"../config\"\n",
            )],
            expected_message: "sqlbuild_project.toml sets config_dir to a path outside the \
                               project; config_dir must be a relative path inside the project folder",
        },
        CombineFailureTestCase {
            description: "invalid TOML in a category file",
            files: &[
                ("sqlbuild_project.toml", PROJECT),
                ("config/connections.toml", "[connections.lake]\npath = \n"),
            ],
            expected_message: "config/connections.toml contains invalid TOML: ",
        },
        CombineFailureTestCase {
            description: "a joined rules list that another file sets to a value",
            files: &[
                ("sqlbuild_project.toml", PROJECT),
                (
                    "config/rules/a.toml",
                    "[[rules.rule_ignores]]\nrule = \"A\"\n",
                ),
                ("config/rules/b.toml", "[rules]\nrule_ignores = \"all\"\n"),
            ],
            expected_message: "config/rules/b.toml:2 sets rules.rule_ignores to a value that is \
                               not a list, and config/rules/a.toml:1 lists it; rules.rule_ignores \
                               is a list of tables in every file",
        },
        CombineFailureTestCase {
            description: "a value that a later file lists",
            files: &[
                ("sqlbuild_project.toml", PROJECT),
                (
                    "config/rules/a.toml",
                    "[rules]\nrule_exceptions = \"none\"\n",
                ),
                (
                    "config/rules/b.toml",
                    "[[rules.rule_exceptions]]\nrule = \"A\"\n",
                ),
            ],
            expected_message: "config/rules/a.toml:2 sets rules.rule_exceptions to a value that \
                               is not a list, and config/rules/b.toml:1 lists it",
        },
        CombineFailureTestCase {
            description: "a file that is not TOML in a category folder",
            files: &[
                ("sqlbuild_project.toml", PROJECT),
                ("config/rules/notes.md", "notes\n"),
            ],
            expected_message: "config/rules/notes.md is not a .toml file; a category folder \
                               holds only .toml files",
        },
    ];

    for test_case in test_cases {
        let directory = project_with(test_case.files);

        let message = combine(&directory).expect_err(test_case.description);

        assert!(
            message.starts_with(test_case.expected_message),
            "{}: {message}",
            test_case.description
        );
    }
}

#[cfg(unix)]
#[test]
fn given_a_linked_folder_when_combining_then_it_is_refused() {
    let test_cases = [
        CombineLinkTestCase {
            description: "config_dir links outside the project",
            files: &[("sqlbuild_project.toml", PROJECT)],
            links: &[("config", "..")],
            expected_message: "sqlbuild_project.toml sets config_dir to a path outside the \
                               project; config_dir must be a relative path inside the project folder",
        },
        CombineLinkTestCase {
            description: "a category folder links back to itself",
            files: &[
                ("sqlbuild_project.toml", PROJECT),
                ("config/targets/dev.toml", "[targets.dev]\n"),
            ],
            links: &[("config/targets/again", ".")],
            expected_message: "config/targets/again links to another folder; a category folder \
                               holds only .toml files and folders",
        },
    ];

    for test_case in test_cases {
        let directory = project_with_links(test_case.files, test_case.links);

        let message = combine(&directory).expect_err(test_case.description);

        assert!(
            message.starts_with(test_case.expected_message),
            "{}: {message}",
            test_case.description
        );
    }
}
