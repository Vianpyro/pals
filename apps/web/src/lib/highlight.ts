// One set of grammars for the editor and the code blocks of statements (ADR-0034, spec D50), each its own
// chunk, loaded by the first code in that language. The catalog (ADR-0013) is covered by name, so adding a
// language changes nothing here.
import { LanguageDescription, LanguageSupport, LRLanguage } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { highlightCode, styleTags, tagHighlighter, tags, type Highlighter, type Tag } from "@lezer/highlight";

/** A piece of code and the classes syntax.css colours, none for plain text */
export type Token = { text: string; classes: string };

const { definition, function: called } = tags;

/** What syntax.css colours, by role */
const roles = tagHighlighter([
    { tag: tags.keyword, class: "tok-keyword" },
    { tag: [tags.string, tags.special(tags.string)], class: "tok-string" },
    { tag: [tags.escape, tags.regexp], class: "tok-escape" },
    { tag: [tags.literal, tags.number, tags.bool, tags.null, tags.atom], class: "tok-number" },
    {
        tag: [
            called(tags.variableName),
            called(tags.propertyName),
            called(definition(tags.variableName)),
            called(definition(tags.propertyName)),
        ],
        class: "tok-function",
    },
    { tag: [tags.typeName, tags.className, tags.namespace], class: "tok-type" },
    { tag: [tags.propertyName, tags.attributeName], class: "tok-property" },
    { tag: [tags.meta, tags.macroName], class: "tok-meta" },
    { tag: tags.operator, class: "tok-operator" },
    // The dot of a.b, which would be the only coloured punctuation
    { tag: tags.derefOperator, class: "tok-punctuation" },
    { tag: tags.comment, class: "tok-comment" },
]);

// The simpler grammars (Kotlin, C#) mark a definition without saying of what; one colour beats none
const definitions = tagHighlighter([{ tag: definition(tags.variableName), class: "tok-function" }], { scope: ({ name }) => name === "Document" });

export const HIGHLIGHTERS: readonly Highlighter[] = [roles, definitions];

// What a grammar knows from where a name stands, but does not tell. A language without an entry is coloured all the same.
const PRECISIONS: Record<string, Record<string, Tag>> = {
    Python: {
        "TypeDef/VariableName TypeDef/MemberExpression/VariableName TypeDef/MemberExpression/Subscript/VariableName": tags.typeName,
        "ClassDefinition/ArgList/VariableName": tags.className,
        "Decorator/VariableName": tags.annotation,
    },
    Java: {
        "ClassDeclaration/Definition InterfaceDeclaration/Definition EnumDeclaration/Definition": definition(tags.className),
        "TypeParameter/Definition ConstructorDeclaration/Definition": definition(tags.className),
        "MethodDeclaration/Definition": called(definition(tags.variableName)),
    },
    "C++": { "FunctionDeclarator/FieldIdentifier": called(definition(tags.propertyName)) },
    Go: { "MethodDecl/FieldName CallExpr/SelectorExpr/FieldName": called(tags.propertyName) },
};

async function load(known: LanguageDescription): Promise<LanguageSupport> {
    const support = await known.load();
    const precisions = PRECISIONS[known.name];
    if (!precisions || !(support.language instanceof LRLanguage)) return support;
    return new LanguageSupport(support.language.configure({ props: [styleTags(precisions)] }), support.support);
}

/** By name, alias or file extension, as a statement's fence may write it. Null means plain text, either unknown or a grammar that did not arrive. */
export async function loadLanguage(name: string): Promise<LanguageSupport | null> {
    const tag = name.toLowerCase();
    const known = LanguageDescription.matchLanguageName(languages, tag, false) ?? LanguageDescription.matchFilename(languages, `.${tag}`);
    try {
        return known ? await load(known) : null;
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
        HIGHLIGHTERS,
        (text, classes) => tokens.push({ text, classes }),
        () => tokens.push({ text: "\n", classes: "" }),
    );
    return tokens;
}

/** Code with no language is plain at once, never after a wait */
export const highlight = (text: string, language: string | null): Token[] | Promise<Token[]> =>
    language === null ? plain(text) : tokenize(text, language);
