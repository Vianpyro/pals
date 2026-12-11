// One set of grammars for the editor and the code blocks of statements (ADR-0034, spec D50), each a chunk of
// its own, loaded by the first code in that language. The catalog (ADR-0013) is covered by name: adding a
// language changes nothing here.
import { LanguageDescription, type LanguageSupport } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { classHighlighter, highlightCode } from "@lezer/highlight";

/** A piece of code and the classes syntax.css colours, none for plain text */
export type Token = { text: string; classes: string };

/** By name, alias or file extension, as the fence of a statement may write it. Null is plain text: unknown, or a grammar that did not arrive. */
export async function loadLanguage(name: string): Promise<LanguageSupport | null> {
    const tag = name.toLowerCase();
    const known = LanguageDescription.matchLanguageName(languages, tag, false) ?? LanguageDescription.matchFilename(languages, `.${tag}`);
    try {
        return (await known?.load()) ?? null;
    } catch {
        return null;
    }
}

const plain = (text: string): Token[] => [{ text, classes: "" }];

async function tokenize(text: string, name: string): Promise<Token[]> {
    const support = await loadLanguage(name);
    if (!support) return plain(text);
    const tokens: Token[] = [];
    highlightCode(
        text,
        support.language.parser.parse(text),
        classHighlighter,
        (text, classes) => tokens.push({ text, classes }),
        () => tokens.push({ text: "\n", classes: "" }),
    );
    return tokens;
}

/** Code with no language is plain at once, never after a wait */
export const highlight = (text: string, language: string | null): Token[] | Promise<Token[]> =>
    language === null ? plain(text) : tokenize(text, language);
