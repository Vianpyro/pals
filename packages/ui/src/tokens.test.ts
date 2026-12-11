import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const css = readFileSync(new URL("./tokens.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");

function block(selector: string): Map<string, string> {
    const start = css.indexOf(`${selector} {`);
    assert.notEqual(start, -1, `no block for ${selector}`);
    const body = css.slice(css.indexOf("{", start) + 1, css.indexOf("}", start));
    return new Map([...body.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)].map(([, name, value]) => [name, value.trim()]));
}

const light = block(":root");
const darkBySystem = block(":root:not([data-theme=\"light\"])");
const darkByChoice = block(":root[data-theme=\"dark\"]");
const dark = new Map([...light, ...darkByChoice]);
const themes = { light, dark };

type Oklch = [number, number, number];

function oklch(value: string | undefined): Oklch {
    const match = value?.match(/^oklch\(([\d.]+) ([\d.]+) ([\d.]+)\)$/);
    assert.ok(match, `not an opaque oklch() colour: ${value}`);
    return [Number(match[1]), Number(match[2]), Number(match[3])];
}

function luminance([l, c, h]: Oklch): number {
    const a = c * Math.cos((h * Math.PI) / 180);
    const b = c * Math.sin((h * Math.PI) / 180);
    const lms = [
        (l + 0.3963377774 * a + 0.2158037573 * b) ** 3,
        (l - 0.1055613458 * a - 0.0638541728 * b) ** 3,
        (l - 0.0894841775 * a - 1.291485548 * b) ** 3,
    ];
    const rgb = [
        4.0767416621 * lms[0] - 3.3077115913 * lms[1] + 0.2309699292 * lms[2],
        -1.2684380046 * lms[0] + 2.6097574011 * lms[1] - 0.3413193965 * lms[2],
        -0.0041960863 * lms[0] - 0.7034186147 * lms[1] + 1.707614701 * lms[2],
    ].map((v) => Math.min(1, Math.max(0, v)));
    return 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
}

function contrast(tokens: Map<string, string>, front: string, back: string): number {
    const [high, low] = [front, back].map((name) => luminance(oklch(tokens.get(name)))).sort((x, y) => y - x);
    return (high + 0.05) / (low + 0.05);
}

const surfaces = ["--surface-0", "--surface-1", "--surface-2", "--surface-3"];
const families = ["success", "danger", "warning", "info"];
const syntax = ["keyword", "string", "escape", "number", "function", "type", "property", "meta", "operator"].map((role) => `--code-${role}`);
const texts = ["--text-1", "--text-2", "--accent-text", ...syntax, ...families.map((family) => `--${family}-fg`)];

const pairs: [string, string, number][] = [
    ...texts.flatMap((text) => surfaces.map((surface): [string, string, number] => [text, surface, 4.5])),
    ...["--border-control", "--focus-ring"].flatMap((ui) => surfaces.map((surface): [string, string, number] => [ui, surface, 3])),
    ...families.flatMap((family): [string, string, number][] => [
        [`--${family}-fg`, `--${family}-bg`, 4.5],
        ["--text-1", `--${family}-bg`, 4.5],
    ]),
    ["--accent-fg", "--accent", 4.5],
    ["--accent-fg", "--accent-hover", 4.5],
    ["--accent-text", "--accent-subtle", 4.5],
    ["--text-1", "--accent-subtle", 4.5],
    // Code in a search match
    ...["--text-2", ...syntax].map((text): [string, string, number] => [text, "--accent-subtle", 4.5]),
];

for (const [theme, tokens] of Object.entries(themes)) {
    test(`${theme} pairs meet WCAG AA`, () => {
        const failures = pairs
            .map(([front, back, minimum]) => ({ front, back, minimum, ratio: contrast(tokens, front, back) }))
            .filter(({ ratio, minimum }) => ratio < minimum)
            .map(({ front, back, minimum, ratio }) => `${front} on ${back}: ${ratio.toFixed(2)} < ${minimum}`);
        assert.deepEqual(failures, []);
    });
}

test("no two colours of code are taken for one another", () => {
    for (const [theme, tokens] of Object.entries(themes)) {
        const lab = ["--text-1", "--text-2", ...syntax].map((name) => {
            const [l, c, h] = oklch(tokens.get(name));
            return { name, at: [l, c * Math.cos((h * Math.PI) / 180), c * Math.sin((h * Math.PI) / 180)] };
        });
        for (const [index, one] of lab.entries())
            for (const other of lab.slice(index + 1)) {
                const apart = Math.hypot(...one.at.map((value, axis) => value - other.at[axis]));
                assert.ok(apart > 0.04, `${theme}: ${one.name} and ${other.name}, ${apart.toFixed(3)} apart`);
            }
    }
});

test("dark theme is the same for the system preference and an explicit choice", () => {
    assert.deepEqual(darkBySystem, darkByChoice);
});

test("dark theme redeclares every light colour", () => {
    const colours = [...light].filter(([, value]) => value.startsWith("oklch(")).map(([name]) => name);
    assert.deepEqual(colours.filter((name) => !darkByChoice.has(name)), []);
});

function px(expression: string): number {
    let source = expression.replace(/var\((--[\w-]+)\)/g, (_, name: string) => {
        const value = light.get(name);
        assert.ok(value, `undefined token ${name}`);
        return `(${px(value)})`;
    });
    source = source.replace(/px/g, "").replace(/calc\(/g, "(");
    let at = 0;
    const peek = () => source.slice(at).trimStart()[0];
    const take = (text: string) => {
        at = source.indexOf(text, at) + text.length;
    };
    const sum = (): number => {
        let value = product();
        while (peek() === "+" || peek() === "-") {
            const sign = peek();
            take(sign);
            value = sign === "+" ? value + product() : value - product();
        }
        return value;
    };
    const product = (): number => {
        let value = atom();
        while (peek() === "*" || peek() === "/") {
            const sign = peek();
            take(sign);
            value = sign === "*" ? value * atom() : value / atom();
        }
        return value;
    };
    const atom = (): number => {
        if (source.slice(at).trimStart().startsWith("clamp(")) {
            take("clamp(");
            const low = sum();
            take(",");
            const preferred = sum();
            take(",");
            const high = sum();
            take(")");
            return Math.max(low, Math.min(preferred, high));
        }
        if (peek() === "(") {
            take("(");
            const value = sum();
            take(")");
            return value;
        }
        const number = source.slice(at).match(/^\s*(-?[\d.]+)/);
        assert.ok(number, `cannot read ${source.slice(at)}`);
        at += number[0].length;
        return Number(number[1]);
    };
    return sum();
}

test("nested radii follow the concentric rule", () => {
    const nested = [...light].filter(([name]) => name.startsWith("--radius-in-"));
    assert.ok(nested.length > 0);
    for (const [name, value] of nested) {
        const terms = value.match(/^clamp\(calc\((var\(--radius-\w+\)) \/ 2\), calc\(\1 - .+ - var\(--border-width\)\), calc\((.+) \/ 2\)\)$/);
        assert.ok(terms, `${name} is not clamp(outer / 2, outer − padding − border, height / 2)`);
        const radius = px(value);
        assert.ok(radius >= px(terms[1]) / 2, `${name} is sharper than half its outer radius`);
        assert.ok(radius <= px(terms[2]) / 2, `${name} turns into a pill`);
    }
});
