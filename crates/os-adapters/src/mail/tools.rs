//! What the engine uses of [`super::letters`]. The tests of the engine have small stand-ins, so that they
//! say nothing about how a letter is read.

#[cfg(not(test))]
pub use super::letters::read::{read_file, read_letter};
#[cfg(not(test))]
pub use super::letters::write::{
    answer_invite, read_people, start_answer, start_forward, write_letter,
};
#[cfg(test)]
pub use super::tests::stand_in::{
    answer_invite, read_file, read_letter, read_people, start_answer, start_forward, write_letter,
};
