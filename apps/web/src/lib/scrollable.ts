import type { Attachment } from "svelte/attachments";

/**
 * Brings the chosen item of a horizontal strip into view, again when its `length` changes, because scroll snap
 * would go back to the start. Not scrollIntoView, which would scroll the page too.
 */
export const reveal =
    (chosen: boolean, length: number): Attachment<HTMLElement> =>
    (item) => {
        void length;
        const strip = item.parentElement;
        if (!chosen || !strip) return;
        const [seen, box] = [strip.getBoundingClientRect(), item.getBoundingClientRect()];
        if (box.left < seen.left || box.right > seen.right) strip.scrollLeft += box.left - seen.left;
    };

/**
 * A box that overflows takes focus so the keyboard can scroll it. Chromium does this by itself,
 * WebKit does not. `content` is what it shows, so it is measured again when that changes.
 */
export const scrollable =
    (content: string): Attachment<HTMLElement> =>
    (element) => {
        void content;
        const observer = new ResizeObserver(() => {
            if (element.scrollHeight > element.clientHeight || element.scrollWidth > element.clientWidth) element.tabIndex = 0;
            else element.removeAttribute("tabindex");
        });
        observer.observe(element);
        return () => observer.disconnect();
    };
