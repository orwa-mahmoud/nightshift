//! `ns clear-leftovers`: clears what projects, conversations and shifts that are over left on the disk
//! and is made again when it is needed. A shift that ends starts it beside the work.

use crate::leftovers::{self, VERB};

/// `ns clear-leftovers`.
pub fn run(args: &[String]) -> u8 {
    if !args.is_empty() {
        eprintln!("{VERB}: usage: ns {VERB}");
        return 2;
    }
    for line in leftovers::clear() {
        println!("ok {line}");
    }
    0
}
