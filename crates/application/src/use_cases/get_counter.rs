use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::CounterRepository;

use crate::dto::CounterSnapshot;

/// Reads the current counter state.
pub struct GetCounterUseCase<'a, R: CounterRepository> {
    repository: &'a R,
}

impl<'a, R: CounterRepository> GetCounterUseCase<'a, R> {
    pub fn new(repository: &'a R) -> Self {
        Self { repository }
    }

    pub fn execute(&self) -> Result<CounterSnapshot, DomainError> {
        let counter = self.repository.load()?;
        Ok(CounterSnapshot::from(counter))
    }
}
