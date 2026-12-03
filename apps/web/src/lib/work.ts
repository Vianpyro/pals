// The code a student writes, as the work a draft or a submission holds (ADR-0041)
import type { File } from "@log791/contracts/File";
import type { Work } from "@log791/contracts/Work";

// shortcut: one Python file per exercise, until exercises declare their files and languages (ADR-0041)
const PACK = "python";
const FILE = "main.py";
export const LANGUAGE = "Python";

/** The page's one file, as a work */
export const codeWork = (source: string): Work => ({ type: "code", language_pack: PACK, files: [{ path: FILE, source }] });

/** The page's file in a work: empty when the draft was never written */
export function sourceOf(work: Work | null): string {
    if (work?.type !== "code") return "";
    return work.files.find(({ path }) => path === FILE)?.source ?? "";
}

const sameList = <T>(a: readonly T[], b: readonly T[], same: (x: T, y: T) => boolean) =>
    a.length === b.length && a.every((x, index) => same(x, b[index]));

const sameFile = (a: File, b: File) => a.path === b.path && a.source === b.source;

/** Whether two works hold the same thing, whichever objects carry it */
export function sameWork(a: Work | null, b: Work | null): boolean {
    if (a === null || b === null) return a === b;
    if (a.type === "code") return b.type === "code" && a.language_pack === b.language_pack && sameList(a.files, b.files, sameFile);
    return b.type === "choice" && sameList(a.selected, b.selected, (x, y) => x === y);
}
