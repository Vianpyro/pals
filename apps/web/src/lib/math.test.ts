import assert from "node:assert/strict";
import { test } from "node:test";
import { parseFormula, type MathNode } from "./math.ts";

const drawn = (nodes: readonly MathNode[]): string =>
    nodes.map((node) => ("text" in node ? node.text : `${node.tag}(${node.children.map((child) => drawn([child])).join(" ")})`)).join(" ");

const formula = (source: string) => {
    const nodes = parseFormula(source);
    return nodes && drawn(nodes);
};

test("letters next to each other are a product, each its own variable", () => {
    assert.deepEqual(parseFormula("4ac"), [
        { tag: "mn", text: "4" },
        { tag: "mi", text: "a" },
        { tag: "mi", text: "c" },
    ]);
});

test("scripts, fractions and roots nest", () => {
    assert.equal(formula("-2^{62}"), "− msup(2 mrow(62))");
    assert.equal(formula("x_i^2"), "msubsup(x i 2)");
    assert.equal(formula("x^2_i"), "msubsup(x i 2)");
    assert.equal(formula("\\frac{-b}{2a}"), "mfrac(mrow(− b) mrow(2 a))");
    assert.equal(formula("\\sqrt{x}"), "msqrt(mrow(x))");
    assert.equal(formula("\\sqrt[3]{x}"), "mroot(mrow(x) mrow(3))");
    assert.equal(formula("10^\\alpha"), "msup(10 α)");
});

test("commands are named symbols", () => {
    assert.equal(formula("0 \\le r < \\lvert b \\rvert"), "0 ≤ r < mrow(| b |)");
    assert.equal(formula("\\left( \\frac{a}{b} \\right)"), "mrow(( mfrac(mrow(a) mrow(b)) ))");
    assert.equal(formula("\\tau \\in \\mathbb{N}"), "τ ∈ ℕ");
    assert.equal(formula("\\text{prix total} = p"), "prix total = p");
});

test("a function name is set apart from what it applies to", () => {
    assert.equal(formula("n \\log_2 n"), "n \u2009 msub(log 2) \u2009 n");
    assert.equal(formula("\\log(n)"), "log ( n )");
});

test("what is not LaTeX is refused, never drawn as something else", () => {
    // Typst's notation: LaTeX would draw each letter as a variable, and only the first digit as an index
    for (const typst of ["tau", "pi * r", "sqrt(x)", "abs(b)", "S_10", "2^62"]) assert.equal(parseFormula(typst), null, typst);
    for (const broken of ["", "a @ b", "\\write18{ls}", "\\frac{a}", "{a", "a}", "x^", "^2", "x^2^3", "\\left( a", "\\right)", "a & b"]) {
        assert.equal(parseFormula(broken), null, broken);
    }
});

test("a formula nested beyond reason is refused", () => {
    assert.equal(parseFormula("{".repeat(50_000) + "x" + "}".repeat(50_000)), null);
});
