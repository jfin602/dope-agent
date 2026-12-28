#[derive(Clone)]
pub(crate) struct ContextBudget {
    pub max_tokens: usize,
    pub reserved_output: usize,
    pub safety_headroom: usize,
}

impl ContextBudget {
    pub(crate) fn new(max_tokens: usize, reserved_output: usize, safety_headroom: usize) -> Self {
        Self {
            max_tokens,
            reserved_output,
            safety_headroom,
        }
    }

    pub(crate) fn available_input(&self) -> Result<usize, &'static str> {
        let remaining = self
            .max_tokens
            .checked_sub(self.reserved_output)
            .ok_or("Invalid reserved_output")?;

        let input_budget = remaining
            .checked_sub(self.safety_headroom)
            .ok_or("Invalid safety_headroom")?;

        Ok(input_budget)
    }

    #[cfg(test)]
    pub(crate) fn estimate_message_tokens(role: &str, content: &str) -> usize {
        const MESSAGE_OVERHEAD: usize = 16;

        role.len()
            .saturating_add(content.len())
            .saturating_add(MESSAGE_OVERHEAD)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_available_input_budget() {
        // Valid budget
        let budget = ContextBudget::new(8192, 1024, 512);
        // available_input returns Ok(6656) precomputed correct value
        assert_eq!(budget.available_input(), Ok(6656));

        // Excessive output reserve
        let budget = ContextBudget::new(8192, 10000, 512);
        // Should be Err("Invalid reserved_output")
        assert_eq!(budget.available_input(), Err("Invalid reserved_output"));

        // Excessive safety headroom
        let budget = ContextBudget::new(8192, 8000, 500);
        // Should be Err("Invalid reserved_output")
        assert_eq!(budget.available_input(), Err("Invalid safety_headroom"));
    }

    #[test]
    fn estimates_message_tokens() {
        assert_eq!(ContextBudget::estimate_message_tokens("user", "Hello"), 25);
        assert_eq!(ContextBudget::estimate_message_tokens("user", "🌍"), 24);
    }

    #[test]
    fn budget_arithmetic_handles_usize_limits() {
        assert_eq!(
            ContextBudget::new(usize::MAX, usize::MAX, 1).available_input(),
            Err("Invalid safety_headroom")
        );
        assert_eq!(
            ContextBudget::new(usize::MAX, usize::MAX - 1, 1).available_input(),
            Ok(0)
        );
    }
}
