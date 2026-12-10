// Where the divider between two panes stands, in percent of their width.

export const SPLIT_MIN = 25;
export const SPLIT_MAX = 60;
/** A click on the divider goes through these: resizing without a drag (WCAG 2.5.7) */
export const PRESETS: readonly number[] = [30, 42, 55];

const STEP = 2;
const REACH = 10;

export const clampSplit = (split: number) => Math.min(SPLIT_MAX, Math.max(SPLIT_MIN, split));

/** Where a drag to `split` shows the divider: past a limit it resists more and more, within REACH (rubber band) */
export function stretch(split: number): number {
    const limit = clampSplit(split);
    const past = Math.abs(split - limit);
    return limit + Math.sign(split - limit) * REACH * (1 - 1 / ((past * 0.55) / REACH + 1));
}

/** Where a key moves the divider; null for a key that does not */
export function moveSplit(key: string, split: number): number | null {
    switch (key) {
        case "ArrowLeft":
            return clampSplit(split - STEP);
        case "ArrowRight":
            return clampSplit(split + STEP);
        case "Home":
            return SPLIT_MIN;
        case "End":
            return SPLIT_MAX;
        default:
            return null;
    }
}

export const nextPreset = (split: number) => PRESETS.find((preset) => preset > split) ?? PRESETS[0];
