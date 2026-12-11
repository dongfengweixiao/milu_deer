use nsh_core::prelude::*;

/// Text formatting helpers exposed to TSX.
#[module]
pub struct Format;

#[module]
impl Format {
    /// Formats a press count as `"once"`, `"twice"`, or `"<n> times"`.
    pub fn times(count: u32) -> String {
        match count {
            1 => "once".to_owned(),
            2 => "twice".to_owned(),
            n => format!("{n} times"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Format;

    #[test]
    fn formats_counts_human_readably() {
        assert_eq!(Format::times(1), "once");
        assert_eq!(Format::times(2), "twice");
        assert_eq!(Format::times(5), "5 times");
    }
}
