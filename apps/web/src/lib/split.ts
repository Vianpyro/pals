// Where the divider between two panes stands, in percent of their width.

export type Range = {
    min: number;
    max: number;
    start: number;
    /** Clicks on the divider go through these, for resizing without a drag (WCAG 2.5.7) */
    presets: readonly [number, ...number[]];
};

/** The statement, beside the work */
export const STATEMENT: Range = { min: 25, max: 60, start: 42, presets: [30, 42, 55] };
/** The code, beside its results */
export const CODE: Range = { min: 40, max: 70, start: 60, presets: [50, 60, 70] };

const STEP = 2;
const REACH = 10;

export const clampSplit = ({ min, max }: Range, split: number) => Math.min(max, Math.max(min, split));

/** Where a drag to `split` shows the divider. Past a limit it resists more and more, within REACH (rubber band) */
export function stretch(range: Range, split: number): number {
    const limit = clampSplit(range, split);
    const past = Math.abs(split - limit);
    return limit + Math.sign(split - limit) * REACH * (1 - 1 / ((past * 0.55) / REACH + 1));
}

/** Where a key moves the divider; null for a key that does not */
export function moveSplit(range: Range, key: string, split: number): number | null {
    switch (key) {
        case "ArrowLeft":
            return clampSplit(range, split - STEP);
        case "ArrowRight":
            return clampSplit(range, split + STEP);
        case "Home":
            return range.min;
        case "End":
            return range.max;
        default:
            return null;
    }
}

export const nextPreset = ({ presets }: Range, split: number) => presets.find((preset) => preset > split) ?? presets[0];
