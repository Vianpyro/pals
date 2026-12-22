// What the student reads for each outcome, kept apart from the page's markup.
import type { BuildResult } from "@pals/contracts/BuildResult";
import type { CaseResult } from "@pals/contracts/CaseResult";
import type { CatalogEntry } from "@pals/contracts/CatalogEntry";
import type { RunStatus } from "@pals/contracts/RunStatus";
import type { SignInFailure } from "@pals/contracts/SignInFailure";
import type { ResultRow } from "@pals/contracts/ResultRow";
import type { Failure } from "@pals/ui/api";
import type { SaveState } from "./draft.ts";
import type { Key, Translate } from "./i18n.ts";

/** The message `known` gives a failed call's status, else a general one. */
export function failureText(t: Translate, failure: Failure, known: Partial<Record<number, Key>> = {}): string {
    if (failure.kind === "unreachable") return t("server.unreachable");
    // nginx answers 502 for an API that is starting, as after an update
    const key = known[failure.status] ?? (failure.status === 502 ? "server.starting" : undefined);
    return key ? t(key) : t("server.error", { status: failure.status });
}

const SIGN_IN_FAILURES = {
    refused: "signIn.providerRefused",
    expired: "signIn.expired",
    unavailable: "signIn.providerDown",
    "not-enrolled": "signIn.notEnrolled",
} as const satisfies Record<SignInFailure, Key>;

/** Why an OpenID sign-in came back with no session, from the API's `?sign-in=` if this page knows it */
export function signInFailure(search: string): Key | undefined {
    const reason = new URLSearchParams(search).get("sign-in");
    return reason !== null && Object.hasOwn(SIGN_IN_FAILURES, reason) ? SIGN_IN_FAILURES[reason as SignInFailure] : undefined;
}

export const isSignedOut = (failure: Failure) => failure.kind === "status" && failure.status === 401;

/** No answer or the server's fault, so it may pass on its own. Not a refusal. */
export const isTransient = (failure: Failure) => failure.kind === "unreachable" || failure.status >= 500;

/**
 * A run's status in words, with its build if one was reported, since code that was not built ran no test.
 * A state added to the API after this page shows the fallback (spec D22).
 */
export function runText(t: Translate, status: RunStatus, build?: BuildResult): string {
    switch (status.state) {
        case "waiting":
            return t("run.waiting");
        case "running":
            return t("run.running");
        case "done":
            if (status.passed) return t("run.passed");
            return t(build && build.outcome !== "built" ? "run.notBuilt" : "run.notPassed");
        case "replaced":
            return t("run.replaced");
        case "failed":
            return t("run.failed");
        default:
            return t("run.unknown");
    }
}

/** A run's status as a word or two for the history's badge. */
export function runLabel(t: Translate, status: RunStatus): string {
    switch (status.state) {
        case "waiting":
            return t("run.label.waiting");
        case "running":
            return t("run.label.running");
        case "done":
            return t(status.passed ? "run.label.passed" : "run.label.notPassed");
        case "replaced":
            return t("run.label.replaced");
        case "failed":
            return t("run.label.failed");
        default:
            return t("run.label.unknown");
    }
}

/** A build's outcome in words. An outcome added to the API after this page shows the fallback (spec D22). */
export function buildText(t: Translate, outcome: BuildResult["outcome"]): string {
    switch (outcome) {
        case "built":
            return t("build.built");
        case "failed":
            return t("build.failed");
        case "timed-out":
            return t("build.timedOut");
        default:
            return t("build.unknown");
    }
}

/** A visible case's verdict in words, a program's or a unit test's. A verdict added to the API after this page shows the fallback (spec D22). */
export function caseText(t: Translate, verdict: CaseResult["verdict"]): string {
    switch (verdict) {
        case "passed":
            return t("case.passed");
        case "wrong-answer":
            return t("case.wrongAnswer");
        case "wrong-format":
            return t("case.wrongFormat");
        case "failed":
            return t("case.failed");
        case "crashed":
            return t("case.crashed");
        case "timed-out":
            return t("case.timedOut");
        default:
            return t("case.unknown");
    }
}

/** Whether the draft is saved, beside the editor. Why it is not goes to the status line. */
export function saveText(t: Translate, state: SaveState): string {
    switch (state.kind) {
        case "blank":
            return "";
        case "saved":
            return t("draft.saved");
        case "pending":
            return t("draft.saving");
        default:
            return t("draft.notSaved");
    }
}

/** The note beside an activity in the catalog. What the student may do is the server's call (ADR-0020, ADR-0044). */
export type Availability =
    | { kind: "open"; until: Date | null }
    | { kind: "readOnly" }
    | { kind: "upcoming"; opens: Date }
    | { kind: "closed" }
    | { kind: "unscheduled" };

/** Where an activity stands at `now`, shown in the catalog as a badge with its date beside it */
export function availability(entry: CatalogEntry, now: Date): Availability {
    // An activity left open after its close has no end left to tell
    if (entry.access === "write") return { kind: "open", until: entry.open && entry.closes_at ? new Date(entry.closes_at) : null };
    if (entry.access === "read") return { kind: "readOnly" };
    if (!entry.opens_at) return { kind: "unscheduled" };
    const opens = new Date(entry.opens_at);
    return opens > now ? { kind: "upcoming", opens } : { kind: "closed" };
}

/** A student's grade as staff read it. A status added to the API after this page shows the fallback (spec D22). */
export function gradeText(t: Translate, row: ResultRow): string {
    if (row.kind === "member" && row.status === "graded") return t("results.graded", { grade: row.grade });
    switch (row.status) {
        case "absent":
            return t("results.absent");
        case "pending":
            return t("results.pending");
        case "ungraded":
            return t("results.ungraded");
        case "not-joined":
            return t("results.notJoined");
        case "conflict":
            return t("results.conflict");
        default:
            return t("results.unknown");
    }
}
