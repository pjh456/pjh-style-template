//! Rule registry. Add one entry here for each module under `rules/`.

pub mod example;

use crate::Rule;

pub fn all() -> &'static [&'static dyn Rule] {
    static RULES: [&dyn Rule; 1] = [&example::ExampleRule];
    &RULES
}
