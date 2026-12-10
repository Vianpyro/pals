// Reads something again and again while the page is looked at, where the API has no stream for it.

/** The dashboard's pace (ADR-0019) */
export const REFRESH_MS = 5000;

/** Whether what was heard is worth another read */
export type Next = "again" | "stop";

/**
 * Reads every REFRESH_MS, the first time one interval from now, and one read at a time. A hidden page
 * reads nothing, and reads at once when it is shown again. Returns what stops it.
 */
export function follow<T>(
    read: () => Promise<T>,
    onRead: (value: T) => Next,
    page: Pick<Document, "hidden" | "addEventListener" | "removeEventListener"> = document,
): () => void {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let reading = false;
    let stopped = false;

    function stop() {
        stopped = true;
        clearTimeout(timer);
        page.removeEventListener("visibilitychange", onVisibility);
    }

    function wait() {
        if (!page.hidden) timer = setTimeout(now, REFRESH_MS);
    }

    async function now() {
        reading = true;
        const value = await read();
        reading = false;
        if (stopped) return;
        if (onRead(value) === "stop") stop();
        else wait();
    }

    function onVisibility() {
        clearTimeout(timer);
        if (!page.hidden && !reading) void now();
    }

    page.addEventListener("visibilitychange", onVisibility);
    wait();
    return stop;
}
