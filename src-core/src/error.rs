//! Errors a simulation run can end with.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum SimulationError {
    /// The shoe count is not an integer of at least 1.
    InvalidTargetShoes(f64),
    /// The run was stopped.
    Aborted,
    /// A worker failed.
    Worker { id: usize, message: String },
    /// The GPU failed.
    Gpu(String),
    /// The run could not start.
    Failed(String),
}

impl SimulationError {
    /// Error name as the UI knows it.
    pub fn name(&self) -> &'static str {
        match self {
            SimulationError::InvalidTargetShoes(_) => "RangeError",
            SimulationError::Aborted => "AbortError",
            SimulationError::Worker { .. }
            | SimulationError::Gpu(_)
            | SimulationError::Failed(_) => "Error",
        }
    }
}

// Prints a float the way JavaScript does for the common cases (whole values without a fraction).
fn js_number(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else {
        format!("{value}")
    }
}

impl fmt::Display for SimulationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SimulationError::InvalidTargetShoes(value) => {
                write!(
                    f,
                    "targetShoes must be a positive integer, got {}",
                    js_number(*value)
                )
            }
            SimulationError::Aborted => write!(f, "Simulation aborted"),
            SimulationError::Worker { id, message } => write!(f, "Worker {id} error: {message}"),
            SimulationError::Gpu(message) => write!(f, "GPU error: {message}"),
            SimulationError::Failed(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for SimulationError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_the_ui_error_names() {
        assert_eq!(
            SimulationError::InvalidTargetShoes(0.0).name(),
            "RangeError"
        );
        assert_eq!(SimulationError::Aborted.name(), "AbortError");
        assert_eq!(
            SimulationError::Worker {
                id: 0,
                message: "x".to_string()
            }
            .name(),
            "Error"
        );
        assert_eq!(SimulationError::Gpu("x".to_string()).name(), "Error");
        assert_eq!(SimulationError::Failed("x".to_string()).name(), "Error");
    }

    #[test]
    fn displays_invalid_target_shoes_like_javascript() {
        let message = |value: f64| SimulationError::InvalidTargetShoes(value).to_string();
        assert_eq!(
            message(0.0),
            "targetShoes must be a positive integer, got 0"
        );
        assert_eq!(
            message(-1.0),
            "targetShoes must be a positive integer, got -1"
        );
        assert_eq!(
            message(1.5),
            "targetShoes must be a positive integer, got 1.5"
        );
        assert_eq!(
            message(f64::NAN),
            "targetShoes must be a positive integer, got NaN"
        );
        assert_eq!(
            message(f64::INFINITY),
            "targetShoes must be a positive integer, got Infinity"
        );
        assert_eq!(
            message(f64::NEG_INFINITY),
            "targetShoes must be a positive integer, got -Infinity"
        );
    }

    #[test]
    fn displays_the_other_errors() {
        assert_eq!(SimulationError::Aborted.to_string(), "Simulation aborted");
        assert_eq!(
            SimulationError::Worker {
                id: 1,
                message: "boom".to_string()
            }
            .to_string(),
            "Worker 1 error: boom"
        );
        assert_eq!(
            SimulationError::Gpu("boom".to_string()).to_string(),
            "GPU error: boom"
        );
        assert_eq!(
            SimulationError::Failed("No strategy chart".to_string()).to_string(),
            "No strategy chart"
        );
    }

    #[test]
    fn is_a_standard_error() {
        let error: Box<dyn std::error::Error> = Box::new(SimulationError::Aborted);
        assert_eq!(error.to_string(), "Simulation aborted");
        assert!(error.source().is_none());
    }
}
