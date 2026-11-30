#![no_main]
use libfuzzer_sys::fuzz_target;
#[path = "../syntax_scenarios.rs"]
mod syntax_scenarios;
fuzz_target!(|bytes: &[u8]| syntax_scenarios::oxi_syntax(bytes));
