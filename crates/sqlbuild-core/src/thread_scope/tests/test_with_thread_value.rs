use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::thread_scope::main::with_thread_value::with_thread_value;
use crate::thread_scope::tests::test_types::ScopedCallTestCase;

thread_local! {
    static SLOT: RefCell<Option<&'static str>> = const { RefCell::new(None) };
}

#[test]
fn given_a_value_held_for_one_call_when_the_call_returns_or_panics_then_the_slot_holds_what_it_held_before()
 {
    let test_cases = [
        ScopedCallTestCase {
            description: "a call that returns",
            held_before: Some("outer"),
            panics: false,
            expected_held_after: Some("outer"),
        },
        ScopedCallTestCase {
            description: "a call that panics, inside another value",
            held_before: Some("outer"),
            panics: true,
            expected_held_after: Some("outer"),
        },
        ScopedCallTestCase {
            description: "a call that panics, with nothing held before",
            held_before: None,
            panics: true,
            expected_held_after: None,
        },
    ];
    for test_case in test_cases {
        SLOT.with(|slot| slot.replace(test_case.held_before));
        let seen_inside = catch_unwind(AssertUnwindSafe(|| {
            with_thread_value(&SLOT, Some("inner"), || {
                let held = SLOT.with(|slot| *slot.borrow());
                assert!(!test_case.panics, "the call panics while {held:?} is held");
                held
            })
        }));

        assert_eq!(
            (seen_inside.ok(), SLOT.with(|slot| *slot.borrow())),
            (
                (!test_case.panics).then_some(Some("inner")),
                test_case.expected_held_after
            ),
            "{}",
            test_case.description
        );
    }
}
