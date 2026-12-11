use milu_deer_domain::entities::Counter;

/// Data transfer object representing counter state for outer layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CounterSnapshot {
    pub count: u32,
}

impl From<Counter> for CounterSnapshot {
    fn from(counter: Counter) -> Self {
        Self {
            count: counter.value(),
        }
    }
}
