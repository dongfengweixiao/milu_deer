use crate::errors::DomainError;

/// Core counter entity encapsulating invariant checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counter {
    value: u32,
}

impl Counter {
    pub fn new(value: u32) -> Self {
        Self { value }
    }

    pub fn value(&self) -> u32 {
        self.value
    }

    pub fn increment(&mut self) -> Result<u32, DomainError> {
        self.value = self
            .value
            .checked_add(1)
            .ok_or(DomainError::CounterOverflow)?;
        Ok(self.value)
    }

    pub fn reset(&mut self) {
        self.value = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn increments_and_resets_counter() {
        let mut counter = Counter::default();
        assert_eq!(counter.value(), 0);

        assert_eq!(counter.increment(), Ok(1));
        assert_eq!(counter.increment(), Ok(2));
        assert_eq!(counter.value(), 2);

        counter.reset();
        assert_eq!(counter.value(), 0);
    }

    #[test]
    fn rejects_overflow() {
        let mut counter = Counter::new(u32::MAX);
        assert_eq!(counter.increment(), Err(DomainError::CounterOverflow));
        assert_eq!(counter.value(), u32::MAX);
    }
}
