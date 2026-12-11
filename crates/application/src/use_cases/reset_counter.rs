use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::CounterRepository;

use crate::dto::CounterSnapshot;

/// Resets the counter to zero and persists the updated state.
pub struct ResetCounterUseCase<'a, R: CounterRepository> {
    repository: &'a R,
}

impl<'a, R: CounterRepository> ResetCounterUseCase<'a, R> {
    pub fn new(repository: &'a R) -> Self {
        Self { repository }
    }

    pub fn execute(&self) -> Result<CounterSnapshot, DomainError> {
        let mut counter = self.repository.load()?;
        counter.reset();
        self.repository.save(counter)?;
        Ok(CounterSnapshot::from(counter))
    }
}
