// The family and icon of each verdict and state, shown beside its label (DESIGN.md, Semantic layer).
// A value added to the API after this page shows as a warning (spec D22).
import type { CaseResult } from "@pals/contracts/CaseResult";
import type { Run } from "@pals/contracts/Run";
import type { RunStatus } from "@pals/contracts/RunStatus";
import type { IconName } from "./icons.ts";

export type Family = "success" | "danger" | "warning" | "info";
export type Look = { family: Family; icon: IconName };

const PASSED: Look = { family: "success", icon: "check" };
const WRONG: Look = { family: "danger", icon: "x" };
const UNKNOWN: Look = { family: "warning", icon: "circle-alert" };

export function runLook(status: RunStatus): Look {
    switch (status.state) {
        case "waiting":
        case "running":
            return { family: "info", icon: "circle-dot" };
        case "done":
            return status.passed ? PASSED : WRONG;
        case "replaced":
            return { family: "info", icon: "circle-slash" };
        default:
            return UNKNOWN;
    }
}

export function caseLook(verdict: CaseResult["verdict"]): Look {
    switch (verdict) {
        case "passed":
            return PASSED;
        case "wrong-answer":
        case "wrong-format":
        case "failed":
            return WRONG;
        case "crashed":
            return { family: "danger", icon: "zap" };
        case "timed-out":
            return { family: "warning", icon: "clock" };
        default:
            return UNKNOWN;
    }
}

export const judged = (run: Run) => run.state !== "waiting" && run.state !== "running";

/** A definitive success, because a check judges every test, hidden ones included (spec D13) */
export const isPeak = (run: Run) => run.kind === "check" && run.state === "done" && run.passed;
