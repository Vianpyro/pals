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

/** Each coloured word of `text` with its role; a word seen twice keeps every role it had */
async function rolesOf(text: string, language: string) {
    const found: Record<string, string> = {};
    for (const { text: part, classes } of await highlight(text, language)) {
        const role = classes.replaceAll("tok-", "") || "plain";
        for (const word of part.match(/\w+/g) ?? []) found[word] = found[word] && found[word] !== role ? `${found[word]}, ${role}` : role;
    }
    return found;
}

test("a Python function has one colour where it is defined and where it is called", async () => {
    const { print, sum, map, input, split, test, def } = await rolesOf("print(sum(map(int, input().split())))\ndef test():\n    print(1 + 1)\ntest()", "python");
    assert.deepEqual({ print, sum, map, input, split, test }, { print: "function", sum: "function", map: "function", input: "function", split: "function", test: "function" });
    assert.equal(def, "keyword");
});

test("Python tells types, properties, constants and decorators", async () => {
    const roles = await rolesOf("@cached\nclass Foo(Base):\n    def go(self, a: int) -> list[str]:\n        self.size = None\n        return a", "python");
    assert.deepEqual(roles, {
        cached: "meta", class: "keyword", Foo: "type", Base: "type", def: "keyword", go: "function", self: "plain",
        a: "plain", int: "type", list: "type", str: "type", size: "property", None: "number", return: "keyword",
    });
});

test("Java tells a class, a method and a parameter apart", async () => {
    const roles = await rolesOf("class Foo extends Bar { int go(String s) { return s.length() + max(1); } Foo() { } }", "java");
    assert.deepEqual(roles, {
        class: "keyword", Foo: "type", extends: "keyword", Bar: "type", int: "type", go: "function", String: "type", s: "plain",
        return: "keyword", length: "function", max: "function", "1": "number",
    });
});

test("so do C, C++, Go, Rust and JavaScript, each with its own grammar", async () => {
    const c = await rolesOf("int main(void) { struct p q; q.x = f(1); }", "c");
    assert.deepEqual([c.int, c.main, c.p, c.q, c.x, c.f], ["type", "function", "type", "plain", "property", "function"]);
    const cpp = await rolesOf("class A { int go(int a) { return b.size(); } };", "c++");
    assert.deepEqual([cpp.A, cpp.go, cpp.a, cpp.size], ["type", "function", "plain", "function"]);
    const go = await rolesOf("package main\nfunc (p *T) Go(a int) { fmt.Println(a, p.n) }", "go");
    assert.deepEqual([go.Go, go.T, go.Println, go.n], ["function", "type", "function", "property"]);
    const rust = await rolesOf("fn go(a: u32) { let v = f(a); v.len() }", "rust");
    assert.deepEqual([rust.go, rust.u32, rust.v, rust.f, rust.len], ["function", "type", "plain", "function", "function"]);
    const js = await rolesOf("function g(x) { return new Foo(x).y.z(null); }", "js");
    assert.deepEqual([js.g, js.x, js.Foo, js.y, js.z, js.null], ["function", "plain", "type", "property", "function", "number"]);
});

test("a simpler grammar still colours what it defines", async () => {
    assert.equal((await rolesOf("fun go(a: Int) = a", "kotlin")).go, "function");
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
