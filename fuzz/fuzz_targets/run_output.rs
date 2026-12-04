#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|run: (u8, Vec<(u8, Vec<u8>)>, u8)| {
    let (tests, printed, end) = run;
    judge::fuzzing::read_run(tests, &printed, end);
});
