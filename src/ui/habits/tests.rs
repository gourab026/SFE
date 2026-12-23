// SPDX-License-Identifier: MIT

use super::*;
use crate::test_support::gtk_test;

#[test]
fn repeated_moves_offer_a_rule_once_and_turning_learning_off_forgets_them() {
    gtk_test(
        "ui::habits::tests::repeated_moves_offer_a_rule_once_and_turning_learning_off_forgets_them",
        || {
            let files = [Location::local("/in/bill.pdf")];
            let to = Location::local("/invoices");
            assert_eq!(record(&files, &to), None);
            assert_eq!(record(&files, &to), None);
            assert!(record(&files, &to).is_some());
            assert_eq!(record(&files, &to), None, "a habit is offered once");
            assert_eq!(likely_destinations(&files), [PathBuf::from("/invoices")]);
            assert_eq!(possible_rules().len(), 1);

            HABITS.with_borrow_mut(Option::take);
            writer::settle();
            assert_eq!(possible_rules().len(), 1, "habits are kept on disk");

            PreferenceManager::shared().set_learn_from_moves(false);
            forget();
            writer::settle();
            assert!(!path().exists());
            assert_eq!(record(&files, &to), None);
            assert!(likely_destinations(&files).is_empty());
        },
    );
}
