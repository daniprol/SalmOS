//! Taking a lock that another thread may have left broken.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// The value behind `mutex`, also when a thread panicked while it held it ("poisoned" the lock). Every value kept behind
/// a lock in this crate is still whole after such a panic, such as a list or a connection, so the other threads go on
/// with it instead of panicking too.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
