//! The daemon's time source, so tests can move time forward instead of sleeping.

use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

#[derive(Default)]
pub struct Clock {
    offset: Mutex<Duration>,
}

impl Clock {
    pub fn now(&self) -> Instant {
        Instant::now() + *self.offset.lock().unwrap()
    }

    pub fn wall(&self) -> SystemTime {
        SystemTime::now() + *self.offset.lock().unwrap()
    }

    pub fn advance(&self, by: Duration) {
        *self.offset.lock().unwrap() += by;
    }
}
