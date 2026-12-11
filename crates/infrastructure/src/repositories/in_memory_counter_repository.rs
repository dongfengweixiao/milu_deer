use std::sync::Mutex;

use milu_deer_domain::entities::Counter;
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::CounterRepository;

/// Thread-safe in-memory [`CounterRepository`] adapter.
#[derive(Debug, Default)]
pub struct InMemoryCounterRepository {
    state: Mutex<Counter>,
}

impl InMemoryCounterRepository {
    pub fn new(initial: Counter) -> Self {
        Self {
            state: Mutex::new(initial),
        }
    }
}

impl CounterRepository for InMemoryCounterRepository {
    fn load(&self) -> Result<Counter, DomainError> {
        self.state
            .lock()
            .map(|guard| *guard)
            .map_err(|_| DomainError::Storage("counter repository mutex poisoned".to_owned()))
    }

    fn save(&self, counter: Counter) -> Result<(), DomainError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| DomainError::Storage("counter repository mutex poisoned".to_owned()))?;
        *guard = counter;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_and_persists_counter_in_memory() {
        let repo = InMemoryCounterRepository::default();
        assert_eq!(repo.load().unwrap(), Counter::new(0));

        repo.save(Counter::new(42)).unwrap();
        assert_eq!(repo.load().unwrap(), Counter::new(42));
    }
}
