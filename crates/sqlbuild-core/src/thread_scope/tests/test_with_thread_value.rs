use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::thread_scope::main::with_thread_value::with_thread_value;
use crate::thread_scope::tests::test_types::{
    DropReadTestCase, NestedScopeTestCase, ScopedCallTestCase,
};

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

#[test]
fn given_nested_calls_on_one_slot_when_the_inner_call_returns_or_panics_then_each_level_gets_its_own_value_back()
 {
    let test_cases = [
        NestedScopeTestCase {
            description: "the inner call returns",
            inner_panics: false,
            expected_held: (Some("outer"), Some("original")),
        },
        NestedScopeTestCase {
            description: "the inner call panics",
            inner_panics: true,
            expected_held: (Some("outer"), Some("original")),
        },
    ];
    for test_case in test_cases {
        SLOT.with(|slot| slot.replace(Some("original")));
        let held_in_outer = with_thread_value(&SLOT, Some("outer"), || {
            let _inner = catch_unwind(AssertUnwindSafe(|| {
                with_thread_value(&SLOT, Some("inner"), || {
                    assert!(!test_case.inner_panics, "the inner call panics");
                })
            }));
            SLOT.with(|slot| *slot.borrow())
        });

        assert_eq!(
            (held_in_outer, SLOT.with(|slot| *slot.borrow())),
            test_case.expected_held,
            "{}",
            test_case.description
        );
    }
}

thread_local! {
    static PROBED: RefCell<Option<SlotProbe>> = const { RefCell::new(None) };
}

/// A held value whose drop reads the slot that held it.
#[derive(Debug)]
struct SlotProbe;

impl Drop for SlotProbe {
    fn drop(&mut self) {
        let readable: bool = PROBED.with(|slot| slot.try_borrow().is_ok());
        assert!(readable, "the slot is free while its old value drops");
    }
}

#[test]
fn given_a_value_whose_drop_reads_its_slot_when_the_call_ends_then_it_drops_after_the_slot_is_released()
 {
    let test_cases = [DropReadTestCase {
        description: "the call leaves a value that reads the slot as it drops",
        expected_held_after: true,
    }];
    for test_case in test_cases {
        let ended = catch_unwind(AssertUnwindSafe(|| {
            with_thread_value(&PROBED, Some(SlotProbe), || {
                PROBED.with(|slot| slot.replace(Some(SlotProbe)));
            });
        }));

        assert_eq!(
            ended.is_ok() && PROBED.with(|slot| slot.borrow().is_none()),
            test_case.expected_held_after,
            "{}",
            test_case.description
        );
    }
}
