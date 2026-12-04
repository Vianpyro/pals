#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|diagnostics: &[u8]| judge::fuzzing::show_diagnostics(diagnostics));
