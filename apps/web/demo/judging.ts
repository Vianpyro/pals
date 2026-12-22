// A program's verdict on an exercise's cases, by the rules of the judge (apps/judge/src/stdio.rs),
// and what the student is told of each visible case as it ends (apps/judge/src/report.rs).
import type { CaseVerdict } from "@pals/contracts/CaseVerdict";

export type Case = { input: string; expected: string; visible: boolean };

/** An exercise's `compare`, as exercise.toml writes it (ADR-0048) */
export type Compare = "lines" | "tokens" | "unordered-lines" | { real: { absolute?: number; relative?: number } };

/** An exercise's cases in run order, and how their outputs are compared */
export type Cases = { list: readonly Case[]; compare: Compare };

export type Outcome = { kind: "exited"; success: boolean; stdout: string } | { kind: "timed-out" };

/** A visible case as the judge reports it, without its run */
export type Report = { position: number; verdict: CaseVerdict; actual: string; truncated: boolean };

const MAX_SHOWN = 64 * 1024;

// The whitespace of Rust's trim_ascii_end and is_ascii_whitespace, which the judge compares with
const trimEnd = (text: string) => text.replace(/[ \t\n\f\r]+$/, "");
const lines = (output: string) => trimEnd(output).split("\n").map(trimEnd);
const tokens = (output: string) => output.split(/[ \t\n\f\r]+/).filter((token) => token !== "");

// The judge's decimal grammar, so both read a token alike: no `inf`, `nan`, `.5` or hexadecimal
const NUMBER = /^[+-]?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?$/;

const equal = (expected: string[], actual: string[], same = (e: string, a: string) => e === a) =>
    expected.length === actual.length && expected.every((token, index) => same(token, actual[index]));

function close({ absolute = 0, relative = 0 }: { absolute?: number; relative?: number }, expected: string, actual: string) {
    if (expected === actual) return true;
    if (!NUMBER.test(expected) || !NUMBER.test(actual)) return false;
    const gap = Math.abs(Number(actual) - Number(expected));
    return gap <= absolute || gap <= relative * Math.abs(Number(expected));
}

/** Whether `actual` is `expected` under `compare` */
function sameOutput(expected: string, actual: string, compare: Compare): boolean {
    if (compare === "lines") return equal(lines(expected), lines(actual));
    if (compare === "tokens") return equal(tokens(expected), tokens(actual));
    if (compare === "unordered-lines") return equal(lines(expected).sort(), lines(actual).sort());
    return equal(tokens(expected), tokens(actual), (e, a) => close(compare.real, e, a));
}

/** A case's verdict as the judge gives it, checked against it on apps/judge/tests/compare.json */
export function caseVerdict(outcome: Outcome, expected: string, compare: Compare): CaseVerdict {
    if (outcome.kind === "timed-out") return "timed-out";
    if (!outcome.success) return "crashed";
    if (sameOutput(expected, outcome.stdout, compare)) return "passed";
    // Right values laid out wrong, which only a line-by-line comparison tells apart (ADR-0048)
    return compare === "lines" && sameOutput(expected, outcome.stdout, "tokens") ? "wrong-format" : "wrong-answer";
}

/** The output as the judge keeps it, with NUL replaced and at most 64 KiB of UTF-8, never half a character. */
export function shown(outcome: Outcome): { actual: string; truncated: boolean } {
    if (outcome.kind === "timed-out") return { actual: "", truncated: false };
    const bytes = new TextEncoder().encode(outcome.stdout.replaceAll("\0", "�"));
    if (bytes.length <= MAX_SHOWN) return { actual: new TextDecoder().decode(bytes), truncated: false };
    let end = MAX_SHOWN;
    // Back up to the first byte of the character the limit falls in; UTF-8 continuation bytes are 10xxxxxx
    while ((bytes[end] & 0xc0) === 0x80) end--;
    return { actual: new TextDecoder().decode(bytes.subarray(0, end)), truncated: true };
}

/**
 * Each visible case runs and is reported as it ends, as on the judge. After a failure the hidden
 * cases do not run, since nobody sees them and the verdict is known.
 */
export async function judgeCases(
    { list, compare }: Cases,
    run: (input: string) => Promise<Outcome>,
    report: (report: Report) => void,
): Promise<boolean> {
    let passed = true;
    for (const [position, { input, expected, visible }] of list.entries()) {
        if (!passed && !visible) continue;
        const outcome = await run(input);
        const verdict = caseVerdict(outcome, expected, compare);
        if (visible) report({ position, verdict, ...shown(outcome) });
        passed &&= verdict === "passed";
    }
    return passed;
}
