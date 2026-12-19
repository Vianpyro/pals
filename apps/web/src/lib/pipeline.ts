// The steps a run goes through, as far as the API told them (ADR-0030).
import type { BuildResult } from "@pals/contracts/BuildResult";
import type { CaseResult } from "@pals/contracts/CaseResult";
import type { RunStatus } from "@pals/contracts/RunStatus";

/** `stopped` means it will not happen, or the judge could not finish it */
export type StepState = "todo" | "active" | "passed" | "failed" | "stopped";
export type Step = { name: "queue" | "build" | "tests" | "verdict"; state: StepState };

const allPassed = (results: readonly CaseResult[]) => results.every(({ verdict }) => verdict === "passed");

/** A step the run does not have is not listed, so no build until one is reported and no visible test if none was */
export function pipeline(status: RunStatus, build: BuildResult | undefined, results: readonly CaseResult[]): Step[] {
    const queue = (state: StepState): Step => ({ name: "queue", state });
    const tests = (state: StepState): Step => ({ name: "tests", state });
    const verdict = (state: StepState): Step => ({ name: "verdict", state });
    const builds: Step[] = build ? [{ name: "build", state: build.outcome === "built" ? "passed" : "failed" }] : [];
    const built = !build || build.outcome === "built";

    switch (status.state) {
        case "waiting":
            return [queue("active"), tests("todo"), verdict("todo")];
        case "running":
            return [queue("passed"), ...builds, tests(built ? "active" : "stopped"), verdict("todo")];
        case "done": {
            const reported = results.length > 0 ? [tests(allPassed(results) ? "passed" : "failed")] : [];
            return [queue("passed"), ...builds, ...(built ? reported : [tests("stopped")]), verdict(status.passed ? "passed" : "failed")];
        }
        case "failed":
            return [queue("passed"), ...builds, tests("stopped"), verdict("stopped")];
        case "replaced":
            return [queue("stopped")];
        default:
            return [];
    }
}

/** Visible tests passed, out of the `published` ones; null while their number is not known */
export function visibleCount(status: RunStatus, results: readonly CaseResult[], published: number): { passed: number; total: number } | null {
    const total = published || (status.state === "done" ? results.length : 0);
    return total === 0 ? null : { passed: results.filter(({ verdict }) => verdict === "passed").length, total };
}

/** The index of the result to show first */
export const firstFailure = (results: readonly CaseResult[]) => Math.max(0, results.findIndex(({ verdict }) => verdict !== "passed"));
