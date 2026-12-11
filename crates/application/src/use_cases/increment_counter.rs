use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::CounterRepository;

use crate::dto::CounterSnapshot;

/// Increments the counter by one and persists the updated state.
pub struct IncrementCounterUseCase<'a, R: CounterRepository> {
    repository: &'a R,
}

impl<'a, R: CounterRepository> IncrementCounterUseCase<'a, R> {
    pub fn new(repository: &'a R) -> Self {
        Self { repository }
    }

    pub fn execute(&self) -> Result<CounterSnapshot, DomainError> {
        let mut counter = self.repository.load()?;
        counter.increment()?;
        self.repository.save(counter)?;
        Ok(CounterSnapshot::from(counter))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use milu_deer_domain::entities::Counter;

    use super::*;
    use crate::use_cases::{GetCounterUseCase, ResetCounterUseCase};

    struct StubCounterRepository {
        state: Mutex<Counter>,
    }

    impl StubCounterRepository {
        fn new(initial: u32) -> Self {
            Self {
                state: Mutex::new(Counter::new(initial)),
            }
        }
    }

    impl CounterRepository for StubCounterRepository {
        fn load(&self) -> Result<Counter, DomainError> {
            Ok(*self.state.lock().expect("lock poisoned"))
        }

        fn save(&self, counter: Counter) -> Result<(), DomainError> {
            *self.state.lock().expect("lock poisoned") = counter;
            Ok(())
        }
    }

    #[test]
    fn executes_counter_use_cases_end_to_end() {
        let repo = StubCounterRepository::new(0);

        let initial = GetCounterUseCase::new(&repo).execute().unwrap();
        assert_eq!(initial.count, 0);

        let after_inc = IncrementCounterUseCase::new(&repo).execute().unwrap();
        assert_eq!(after_inc.count, 1);

        let after_reset = ResetCounterUseCase::new(&repo).execute().unwrap();
        assert_eq!(after_reset.count, 0);
    }
}
