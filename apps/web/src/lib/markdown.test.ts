import assert from "node:assert/strict";
import { test } from "node:test";
import { parseMarkdown, type Block, type Inline } from "./markdown.ts";

const flat = (content: readonly Inline[]): string =>
    content
        .map((node) => {
            if (node.kind === "text") return node.text;
            if (node.kind === "math") return "<math>";
            if (node.kind === "code") return `<c>${node.text}</c>`;
            return node.kind === "strong" ? `<b>${flat(node.content)}</b>` : `<i>${flat(node.content)}</i>`;
        })
        .join("");

function prose(source: string): string {
    const [block, ...others] = parseMarkdown(source);
    assert.equal(block.kind, "paragraph");
    assert.deepEqual(others, []);
    return flat((block as Extract<Block, { kind: "paragraph" }>).content);
}

const unmarked = (source: string) => assert.equal(prose(source), source);

const outline = (blocks: readonly Block[]): unknown[] =>
    blocks.map((block) => {
        switch (block.kind) {
            case "paragraph":
                return flat(block.content);
            case "heading":
                return [`h${block.level}`, flat(block.content)];
            case "code":
                return ["code", block.language, block.text];
            case "bullets":
                return ["ul", ...block.items.map(outline)];
            case "numbers":
                return [`ol ${block.start}`, ...block.items.map(outline)];
            case "table":
                return ["table", block.head.map(flat), ...block.rows.map((row) => row.map(flat))];
        }
    });

const read = (...lines: string[]) => outline(parseMarkdown(lines.join("\n")));

test("the lines of a paragraph follow each other, a blank line starts another", () => {
    assert.deepEqual(read("Lire deux", "entiers.", "", "Afficher."), ["Lire deux entiers.", "Afficher."]);
    assert.deepEqual(outline(parseMarkdown("a\r\nb\r\n\r\nc")), ["a b", "c"]);
    assert.deepEqual(read(""), []);
});

test("emphasis needs a word inside and none outside", () => {
    assert.equal(prose("**Entrée :** une *ligne*."), "<b>Entrée :</b> une <i>ligne</i>.");
    assert.equal(prose("on l'**appelle** (*ici*)"), "on l'<b>appelle</b> (<i>ici</i>)");
    assert.equal(prose("***dans cet ordre*** :"), "<b><i>dans cet ordre</i></b> :");
    assert.equal(prose("**quel que soit le signe de `a`**"), "<b>quel que soit le signe de <c>a</c></b>");
    assert.equal(prose("**gras et *italique***"), "<b>gras et <i>italique</i></b>");
    assert.equal(prose("**un *mot* ici**"), "<b>un <i>mot</i> ici</b>");
});

test("the asterisks of C stay asterisks", () => {
    unmarked("si diviseur vaut 0, mettre *quotient et *reste à 0");
    unmarked("la fonction prend char **argv et double **tab en paramètres");
    unmarked("(23*m/9 + d + 4) % 7 et (23*m/9 + d)");
    unmarked("0,5 * rho * pi * r");
    unmarked("double* maximum, int* minimum");
    unmarked("les caractères '*' et '*'");
    unmarked("nb_elements et _souligne_");
});

test("an unclosed mark stays as written, and keeps what it holds", () => {
    assert.equal(prose("**un *mot* ici"), "**un <i>mot</i> ici");
    assert.equal(prose("un ` seul"), "un ` seul");
});

test("code is taken as is", () => {
    assert.equal(prose("le pointeur `*p` et `**q`"), "le pointeur <c>*p</c> et <c>**q</c>");
    assert.equal(prose("``a ` b``"), "<c>a ` b</c>");
    assert.equal(prose("le `'\\0'` final"), "le <c>'\\0'</c> final");
});

test("a backslash keeps a mark as text", () => {
    assert.equal(prose("\\*pas italique\\* et \\$x\\$"), "*pas italique* et $x$");
    unmarked("un \\n final");
});

test("a formula is delimited, and shown as its source when it is not one", () => {
    assert.equal(prose("au moins $-2^{62}$."), "au moins <math>.");
    assert.equal(prose("le $n$ième mot"), "le <math>ième mot");
    assert.equal(prose("où $tau$ vaut"), "où <c>$tau$</c> vaut");
    unmarked("de 5 $ à 10 $ par personne");
    unmarked("z/4 - z/100");
});

test("HTML and links are text", () => {
    unmarked("<script>alert(1)</script> &lt; <img src=x onerror=alert(1)>");
    unmarked("[clic](javascript:alert(1))");
});

test("headings start under the page's own title", () => {
    assert.deepEqual(read("# Un", "## Deux", "### Trois", "###### Six"), [["h2", "Un"], ["h2", "Deux"], ["h3", "Trois"], ["h3", "Six"]]);
    assert.deepEqual(read("#include <stdio.h>"), ["#include <stdio.h>"]);
});

test("a code block keeps its language, its spaces and its blank lines", () => {
    assert.deepEqual(read("Par exemple :", "```c", "int a;", "", "\tint *b;", "```", "Fin."), ["Par exemple :", ["code", "c", "int a;\n\n\tint *b;"], "Fin."]);
    assert.deepEqual(read("````", "```", "````"), [["code", null, "```"]]);
    assert.deepEqual(read("```", "jamais fermé"), [["code", null, "jamais fermé"]]);
});

test("an indented block is code, unless it is a list", () => {
    assert.deepEqual(read("Programme :", "", "\tint a;", "", "\t\ta++;", "", "Fin."), ["Programme :", ["code", null, "int a;\n\n\ta++;"], "Fin."]);
    assert.deepEqual(read("    - un", "    - deux"), [["ul", ["un"], ["deux"]]]);
    assert.deepEqual(read("une phrase", "    qui continue"), ["une phrase qui continue"]);
});

test("lists hold other blocks", () => {
    assert.deepEqual(read("1. un", "", "   - a", "   - b", "", "2. deux", "   ```", "   x", "   ```", "", "Fin."), [
        ["ol 1", ["un", ["ul", ["a"], ["b"]]], ["deux", ["code", null, "x"]]],
        "Fin.",
    ]);
});

test("a list keeps its first number, and its items their following lines", () => {
    assert.deepEqual(read("3. trois,", "suite", "4. quatre"), [["ol 3", ["trois, suite"], ["quatre"]]]);
    assert.deepEqual(read("- un", "- deux", "1. autre"), [["ul", ["un"], ["deux"]], ["ol 1", ["autre"]]]);
});

test("a line that starts with a year or a minus does not cut its paragraph", () => {
    assert.deepEqual(read("publié en", "2024. Puis", "-3 aussi"), ["publié en 2024. Puis -3 aussi"]);
});

test("a table has one cell per heading", () => {
    assert.deepEqual(read("Exemples :", "| Appel | Résultat |", "|---|:-:|", "| `x || y` | $|x|$ |", "| a \\| b |", "| 1 | 2 | 3 |", "", "Fin."), [
        "Exemples :",
        ["table", ["Appel", "Résultat"], ["<c>x || y</c>", "<math>"], ["a | b", ""], ["1", "2"]],
        "Fin.",
    ]);
});

test("a bar in a sentence is not a table", () => {
    assert.deepEqual(read("a | b", "c | d"), ["a | b c | d"]);
});

test("lists nested beyond reason stay readable", () => {
    assert.ok(JSON.stringify(parseMarkdown(`${"- ".repeat(20_000)}x`)).length > 0);
});
