//! Example rule showing the required shape. Replace or delete it.

use crate::{Context, Finding, Rule, RuleMeta, Severity};

pub struct ExampleRule;

impl Rule for ExampleRule {
    fn meta(&self) -> RuleMeta {
        RuleMeta {
            code: "__TOPIC__.example.rule",
            title: "Example rule placeholder",
            severity: Severity::Warning,
        }
    }

    fn check(&self, _ctx: &Context) -> Vec<Finding> {
        Vec::new()
    }
}
