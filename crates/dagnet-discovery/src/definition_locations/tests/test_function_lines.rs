use crate::definition_locations::main::function_lines::function_lines;
use crate::definition_locations::tests::test_types::FunctionLinesTestCase;

#[test]
fn given_module_when_finding_a_function_then_its_lines_run_from_its_first_decorator_to_its_body_end()
 {
    let test_cases = [
        FunctionLinesTestCase {
            description: "a decorated function between others",
            contents: "from x import sensor\n\n\ndef other():\n    pass\n\n\n@sensor(\n    description='d',\n)\ndef stock(ctx):\n    return None\n\n\nVALUE = 1\n",
            expected_lines: Some((8, 12)),
        },
        FunctionLinesTestCase {
            description: "a function without decorators",
            contents: "def stock(ctx):\n    return None\n",
            expected_lines: Some((1, 2)),
        },
        FunctionLinesTestCase {
            description: "a function nested in a class is not top-level",
            contents: "class Box:\n    def stock(self):\n        pass\n",
            expected_lines: None,
        },
        FunctionLinesTestCase {
            description: "a syntax error",
            contents: "def stock(:\n",
            expected_lines: None,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            function_lines(test_case.contents, "stock", (3, 12)),
            test_case.expected_lines,
            "{}",
            test_case.description
        );
    }
}
