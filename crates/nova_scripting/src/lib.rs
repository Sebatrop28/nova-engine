use rhai::{Engine, EvalAltResult, INT};

pub fn evaluate_integer(source: &str) -> Result<INT, Box<EvalAltResult>> {
    let mut engine = Engine::new();
    engine.set_max_operations(10_000);
    engine.eval(source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_integer_expressions() {
        assert_eq!(evaluate_integer("let x = 6; x * 7").unwrap(), 42);
    }

    #[test]
    fn stops_scripts_that_exceed_the_operation_budget() {
        assert!(matches!(
            *evaluate_integer("loop {}").unwrap_err(),
            EvalAltResult::ErrorTooManyOperations(_)
        ));
    }
}
