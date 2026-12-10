import type { Attachment } from "svelte/attachments";

/**
 * A box that overflows takes focus, so the keyboard can scroll it: Chromium does this by itself,
 * WebKit does not. `content` is what it shows, so that it is measured again when that changes.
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
