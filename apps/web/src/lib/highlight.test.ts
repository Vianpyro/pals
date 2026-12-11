import assert from "node:assert/strict";
import { test } from "node:test";
import { highlight, loadLanguage } from "./highlight.ts";

const classOf = async (text: string, language: string, part: string) =>
    (await highlight(text, language)).find((token) => token.text === part)?.classes;

test("colours code in the language its fence names", async () => {
    assert.equal(await classOf("def f():\n    return 42", "python", "return"), "tok-keyword");
    assert.equal(await classOf("int main(void) { return 0; }", "c", "return"), "tok-keyword");
    assert.equal(await classOf("class Main {}", "java", "class"), "tok-keyword");
});

test("a language goes by its name, an alias or an extension, in any case", async () => {
    for (const name of ["Python", "py", "C", "c++", "cpp", "C#", "rs", "kotlin", "ts"]) assert.ok(await loadLanguage(name), name);
});

test("keeps every character, whatever the language", async () => {
    const text = "\n  x = '''a\n\n\tb'''\n# é <b>\n";
    for (const language of ["python", "c", "console", null]) {
        const tokens = await highlight(text, language);
        assert.equal(tokens.map((token) => token.text).join(""), text);
    }
});

test("plain at once without a language, and plain in one nobody knows", async () => {
    assert.deepEqual(highlight("return", null), [{ text: "return", classes: "" }]);
    assert.deepEqual(await highlight("return", "console"), [{ text: "return", classes: "" }]);
    // Not guessed from a part of the name
    assert.equal(await loadLanguage("not-python"), null);
});
