// Copyright (c) 2026 the Sarita project authors

//! Callable names the linter accepts besides the built-in registry and value methods: statements the action
//! executor handles itself, mutating collection methods, and functions that the timer scheduler and the CEP
//! bindings register on the context at run time.

/// Engine-provided callable names that are not entries of the built-in registry.
pub(crate) const ENGINE_NAMES: &[&str] = &[
    // Statements handled by the action executor.
    "Retract",
    "retract",
    "complete",
    "delete",
    // Mutating methods on arrays and objects (`Set<Prop>` is accepted by prefix).
    "Append",
    "append",
    "Push",
    "push",
    "Pop",
    "pop",
    "Clear",
    "clear",
    "Remove",
    "remove",
    "Insert",
    "insert",
    // Registered by `temporal::scheduler`.
    "SetTimer",
    "SetInterval",
    "CancelTimer",
    "IsTimerActive",
    // Registered by `cep::grl_bindings`.
    "EmitEvent",
    "WindowCount",
    "WindowSum",
    "WindowAvg",
    "WindowMin",
    "WindowMax",
    "WindowStdDev",
    "WindowEvents",
    "HasPatternMatch",
    "PatternMatchCount",
];

#[cfg(test)]
mod tests {
    use super::ENGINE_NAMES;
    use crate::functions::{is_builtin, methods::METHOD_NAMES};
    use crate::linter::RuleLinter;

    #[test]
    fn engine_names_do_not_duplicate_the_registry() {
        for name in ENGINE_NAMES {
            assert!(
                !is_builtin(name),
                "{name} is a built-in: drop it from ENGINE_NAMES"
            );
            assert!(
                !METHOD_NAMES.contains(name),
                "{name} is a value method: drop it from ENGINE_NAMES"
            );
        }
    }

    #[test]
    fn linter_recognises_every_builtin() {
        let linter = RuleLinter::new();
        for name in crate::functions::builtin_names() {
            assert!(
                linter.recognized_functions.contains(name),
                "{name} not recognised"
            );
        }
    }
}
