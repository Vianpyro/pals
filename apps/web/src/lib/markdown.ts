// The Markdown of course content (architecture, Markdown), a small grammar with no HTML and no links, read
// into nodes that Markdown.svelte draws. Untrusted input (ADR-0023), so whatever it does not know stays text.
import { parseFormula, type MathNode } from "./math.ts";

export type Inline =
    | { kind: "text"; text: string }
    | { kind: "code"; text: string }
    | { kind: "strong"; content: Inline[] }
    | { kind: "em"; content: Inline[] }
    | { kind: "math"; formula: MathNode[] };

export type Block =
    | { kind: "paragraph"; content: Inline[] }
    | { kind: "heading"; level: 2 | 3; content: Inline[] }
    | { kind: "code"; language: string | null; text: string }
    | { kind: "bullets"; items: Block[][] }
    | { kind: "numbers"; start: number; items: Block[][] }
    | { kind: "table"; head: Inline[][]; rows: Inline[][][] };

const CODE = "(?<!`)(?<ticks>`+)(?!`)(?<code>.+?)(?<!`)\\k<ticks>(?!`)";
// Pandoc's rule, so the price in "5 $ à 10 $" opens nothing
const MATH = "\\$(?![\\s$])(?<math>[^$]*[^\\s$])\\$(?![\\d$])";
const ESCAPE = "\\\\(?<escaped>[!-/:-@[-`{-~])";
const INLINE = new RegExp(`${CODE}|${MATH}|${ESCAPE}|(?<stars>\\*+)`, "g");
const CELL = new RegExp(`${CODE}|${MATH}|${ESCAPE}|\\|`, "g");

const WORD = /[\p{L}\p{N}_]/u;
const QUOTE = /["'’]/;

// Stricter than CommonMark because of C's pointers and products; needs a word inside and none outside
function sides(before: string, after: string): { opens: boolean; closes: boolean } {
    if (QUOTE.test(before) && QUOTE.test(after)) return { opens: false, closes: false };
    return {
        opens: !WORD.test(before) && /[^\s)\]}.,;:!?»]/.test(after),
        closes: !WORD.test(after) && /[^\s([{«]/.test(before),
    };
}

function emphasis(stars: number, content: Inline[]): Inline {
    if (stars === 3) return { kind: "strong", content: [{ kind: "em", content }] };
    return { kind: stars === 2 ? "strong" : "em", content };
}

function parseInline(source: string): Inline[] {
    // The marks still open, outermost first, each with what follows it; the first is the text itself
    const open: { stars: number; content: Inline[] }[] = [{ stars: 0, content: [] }];

    function put(node: Inline) {
        const { content } = open[open.length - 1];
        const last = content.at(-1);
        if (node.kind === "text" && last?.kind === "text") content[content.length - 1] = { kind: "text", text: last.text + node.text };
        else if (node.kind !== "text" || node.text) content.push(node);
    }
    const putText = (text: string) => put({ kind: "text", text });

    /** Marks that nothing closed are text again */
    function reopen(length: number) {
        for (const { stars, content } of open.splice(length)) {
            putText("*".repeat(stars));
            content.forEach(put);
        }
    }

    const opened = (stars: number) => open.map((mark) => mark.stars).lastIndexOf(stars);

    function close(stars: number) {
        const index = opened(stars);
        reopen(index + 1);
        const [{ content }] = open.splice(index);
        put(emphasis(stars, content));
    }

    let end = 0;
    for (const match of source.matchAll(INLINE)) {
        const { code, math, escaped, stars } = match.groups!;
        putText(source.slice(end, match.index));
        end = match.index + match[0].length;
        if (code !== undefined) put({ kind: "code", text: /^ .*[^ ].* $/.test(code) ? code.slice(1, -1) : code });
        else if (math !== undefined) {
            const formula = parseFormula(math);
            put(formula ? { kind: "math", formula } : { kind: "code", text: match[0] });
        } else if (escaped !== undefined) putText(escaped);
        else {
            const { opens, closes } = sides(source.charAt(match.index - 1), source.charAt(end));
            const innermost = open[open.length - 1].stars;
            if (closes && opened(stars.length) > 0) close(stars.length);
            else if (closes && stars.length === 3 && opened(1) > 0 && opened(2) > 0) [innermost, 3 - innermost].forEach(close);
            else if (opens && stars.length <= 3) open.push({ stars: stars.length, content: [] });
            else putText(stars);
        }
    }
    putText(source.slice(end));
    reopen(1);
    return open[0].content;
}

const MAX_DEPTH = 8;
const FENCE = /^( *)(`{3,})([^`]*)$/;
const HEADING = /^(#{1,6}) +(.+)$/;
const INDENTED = /^(?: {4}|\t)/;
const MARKER = /^[ \t]*(?:[-*+]|(\d{1,9})[.)]) +(?=\S)/;
const DELIMITERS = /^[\s|:-]*-[\s|:-]*$/;

const isBlank = (line: string) => line.trim() === "";
const indentOf = (line: string) => line.length - line.trimStart().length;

type Marker = { kind: "bullets" | "numbers"; start: number; width: number };

function markerOf(line: string | undefined): Marker | null {
    const match = MARKER.exec(line ?? "");
    if (!match) return null;
    return { kind: match[1] === undefined ? "bullets" : "numbers", start: Number(match[1] ?? 1), width: match[0].length };
}

function cellsOf(line: string): string[] {
    const row = line.trim();
    const bars = [...row.matchAll(CELL)].filter(([token]) => token === "|").map(({ index }) => index);
    const edges = [-1, ...bars, row.length];
    const cells = edges.slice(1).map((edge, index) => row.slice(edges[index] + 1, edge).trim());
    return cells.slice(bars[0] === 0 ? 1 : 0, bars.at(-1) === row.length - 1 ? -1 : undefined);
}

function startsTable(lines: readonly string[], at: number): boolean {
    const delimiters = lines[at + 1] ?? "";
    return lines[at].includes("|") && delimiters.includes("|") && DELIMITERS.test(delimiters) && cellsOf(lines[at]).length === cellsOf(delimiters).length;
}

/** Whether a line ends the paragraph above it, with no blank line between them */
const interrupts = (lines: readonly string[], at: number): boolean =>
    FENCE.test(lines[at]) || HEADING.test(lines[at]) || markerOf(lines[at])?.start === 1 || startsTable(lines, at);

function parseBlocks(lines: readonly string[], depth: number): Block[] {
    const blocks: Block[] = [];
    let at = 0;

    function readCode([, indent, fence, info]: RegExpExecArray): Block {
        const text: string[] = [];
        const closes = (line: string) => /^ *`+ *$/.test(line) && line.trim().length >= fence.length;
        for (at++; at < lines.length && !closes(lines[at]); at++) text.push(lines[at].slice(Math.min(indentOf(lines[at]), indent.length)));
        at++;
        return { kind: "code", language: info.trim().split(/\s+/)[0] || null, text: text.join("\n") };
    }

    // Never right under a paragraph, whose next lines may be indented
    function readIndentedCode(): Block {
        const text: string[] = [];
        for (; at < lines.length && (INDENTED.test(lines[at]) || isBlank(lines[at])); at++) text.push(lines[at].replace(INDENTED, ""));
        return { kind: "code", language: null, text: text.join("\n").trimEnd() };
    }

    function readItem({ width }: Marker): Block[] {
        const item = [lines[at].slice(width)];
        for (at++; at < lines.length; at++) {
            const line = lines[at];
            if (isBlank(line)) item.push("");
            else if (indentOf(line) >= width) item.push(line.slice(width));
            else if (item.at(-1) !== "" && !markerOf(line) && !interrupts(lines, at)) item.push(line);
            else break;
        }
        return parseBlocks(item, depth + 1);
    }

    function readList({ kind, start }: Marker): Block {
        const items: Block[][] = [];
        for (let marker = markerOf(lines[at]); marker?.kind === kind; marker = markerOf(lines[at])) items.push(readItem(marker));
        return kind === "bullets" ? { kind, items } : { kind, start, items };
    }

    function readTable(): Block {
        const head = cellsOf(lines[at]).map(parseInline);
        const rows: Inline[][][] = [];
        for (at += 2; at < lines.length && lines[at].includes("|"); at++) {
            const cells = cellsOf(lines[at]);
            rows.push(head.map((_, column) => parseInline(cells[column] ?? "")));
        }
        return { kind: "table", head, rows };
    }

    function readParagraph(): Block {
        const text = [lines[at].trim()];
        for (at++; at < lines.length && !isBlank(lines[at]) && !interrupts(lines, at); at++) text.push(lines[at].trim());
        return { kind: "paragraph", content: parseInline(text.join(" ")) };
    }

    while (at < lines.length) {
        const line = lines[at];
        const fence = FENCE.exec(line);
        const heading = HEADING.exec(line);
        const marker = depth < MAX_DEPTH ? markerOf(line) : null;
        if (isBlank(line)) at++;
        else if (fence) blocks.push(readCode(fence));
        else if (heading) {
            at++;
            // The page's title is the exercise's, above any heading of its statement
            blocks.push({ kind: "heading", level: heading[1].length <= 2 ? 2 : 3, content: parseInline(heading[2].trim()) });
        } else if (marker) blocks.push(readList(marker));
        else if (INDENTED.test(line)) blocks.push(readIndentedCode());
        else if (startsTable(lines, at)) blocks.push(readTable());
        else blocks.push(readParagraph());
    }
    return blocks;
}

export const parseMarkdown = (source: string): Block[] => parseBlocks(source.replace(/\r\n?/g, "\n").split("\n"), 0);
