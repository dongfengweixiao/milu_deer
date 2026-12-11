use milu_deer_application::use_cases::{
    GetCounterUseCase, IncrementCounterUseCase, ResetCounterUseCase,
};
use milu_deer_infrastructure::repositories::InMemoryCounterRepository;
use nsh_core::prelude::*;

/// Interface adapter wiring counter use cases and infrastructure for TSX.
#[class]
pub struct CounterController {
    repository: InMemoryCounterRepository,
}

#[class]
impl CounterController {
    /// Creates a new counter controller starting at 0.
    pub fn new() -> Self {
        Self {
            repository: InMemoryCounterRepository::default(),
        }
    }

    /// Increments the counter by one and returns the updated count.
    pub fn increment(&mut self) -> u32 {
        IncrementCounterUseCase::new(&self.repository)
            .execute()
            .map(|snapshot| snapshot.count)
            .unwrap_or_else(|_| self.count())
    }

    /// Resets the counter to 0 and returns the updated count.
    pub fn reset(&mut self) -> u32 {
        ResetCounterUseCase::new(&self.repository)
            .execute()
            .map(|snapshot| snapshot.count)
            .unwrap_or(0)
    }

    /// Current counter value.
    #[getter]
    pub fn count(&self) -> u32 {
        GetCounterUseCase::new(&self.repository)
            .execute()
            .map(|snapshot| snapshot.count)
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::CounterController;

    #[test]
    fn controller_delegates_to_use_cases() {
        let mut controller = CounterController::new();
        assert_eq!(controller.count(), 0);
        assert_eq!(controller.increment(), 1);
        assert_eq!(controller.increment(), 2);
        assert_eq!(controller.count(), 2);
        assert_eq!(controller.reset(), 0);
        assert_eq!(controller.count(), 0);
    }
}
