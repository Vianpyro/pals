// The build and visible cases of each run, as the event stream reports them (ADR-0030).
import type { BuildResult } from "@pals/contracts/BuildResult";
import type { CaseResult } from "@pals/contracts/CaseResult";
import type { Run } from "@pals/contracts/Run";

/** By run id */
export type Builds = Record<string, BuildResult>;

/** By run id, in order of position */
export type Cases = Record<string, readonly CaseResult[]>;

/** Every new connection replays the build, so the last one received stands. */
export function withBuild(builds: Builds, build: BuildResult): Builds {
    return { ...builds, [build.run]: build };
}

/** One result per position, since every new connection replays the cases reported so far. */
export function withCase(cases: Cases, result: CaseResult): Cases {
    const others = (cases[result.run] ?? []).filter(({ position }) => position !== result.position);
    return { ...cases, [result.run]: [...others, result].sort((a, b) => a.position - b.position) };
}

/** A run back to waiting was reclaimed after a judge failure, and the judge reports its build and cases again. */
export function withRun<T>(reported: Record<string, T>, run: Run): Record<string, T> {
    if (run.state !== "waiting" || !(run.id in reported)) return reported;
    const { [run.id]: _, ...rest } = reported;
    return rest;
}
