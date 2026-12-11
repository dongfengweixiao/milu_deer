use crate::entities::Counter;
use crate::errors::DomainError;

/// Driven port for persisting and loading [`Counter`] state.
pub trait CounterRepository: Send + Sync {
    fn load(&self) -> Result<Counter, DomainError>;
    fn save(&self, counter: Counter) -> Result<(), DomainError>;
}
