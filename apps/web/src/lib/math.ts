// The formulas of course content, a LaTeX subset turned into MathML the browser draws alone (architecture, Markdown).
// Anything outside it is refused rather than guessed, Typst notation first, because `$tau$` is not t × a × u.

export type MathNode =
    | { tag: "mi" | "mn" | "mo" | "mtext"; text: string }
    | { tag: "mrow" | "mfrac" | "msqrt" | "mroot" | "msub" | "msup" | "msubsup"; children: MathNode[] };

const THIN_SPACE = "\u2009";
const MAX_DEPTH = 20;

const IDENTIFIERS: Record<string, string> = {
    alpha: "α", beta: "β", gamma: "γ", delta: "δ", epsilon: "ϵ", varepsilon: "ε", zeta: "ζ", eta: "η", theta: "θ",
    iota: "ι", kappa: "κ", lambda: "λ", mu: "μ", nu: "ν", xi: "ξ", pi: "π", rho: "ρ", sigma: "σ", tau: "τ",
    upsilon: "υ", phi: "ϕ", varphi: "φ", chi: "χ", psi: "ψ", omega: "ω",
    Gamma: "Γ", Delta: "Δ", Theta: "Θ", Lambda: "Λ", Xi: "Ξ", Pi: "Π", Sigma: "Σ", Phi: "Φ", Psi: "Ψ", Omega: "Ω",
    infty: "∞", emptyset: "∅", ldots: "…", dots: "…", cdots: "⋯",
    log: "log", ln: "ln", exp: "exp", sin: "sin", cos: "cos", tan: "tan", min: "min", max: "max", gcd: "gcd", lim: "lim",
};

const OPERATORS: Record<string, string> = {
    cdot: "⋅", times: "×", div: "÷", pm: "±", mp: "∓", oplus: "⊕", bmod: "mod",
    le: "≤", leq: "≤", ge: "≥", geq: "≥", ne: "≠", neq: "≠", approx: "≈", equiv: "≡", ll: "≪", gg: "≫",
    in: "∈", notin: "∉", subset: "⊂", subseteq: "⊆", cup: "∪", cap: "∩", setminus: "∖", forall: "∀", exists: "∃",
    land: "∧", lor: "∨", neg: "¬", lnot: "¬", mid: "∣", sum: "∑", prod: "∏",
    to: "→", rightarrow: "→", leftarrow: "←", mapsto: "↦", Rightarrow: "⇒", Leftrightarrow: "⇔", iff: "⇔",
    lfloor: "⌊", rfloor: "⌋", lceil: "⌈", rceil: "⌉", langle: "⟨", rangle: "⟩",
};

const CHARACTERS: Record<string, string> = {
    "-": "−", "*": "∗", "'": "′", "\\{": "{", "\\}": "}", "\\%": "%",
    ...Object.fromEntries([..."+/=<>()[]|,;:!."].map((character) => [character, character])),
};

const SPACES: Record<string, string> = { "\\,": THIN_SPACE, "\;": "\u2005", "\\quad": "\u2003" };
const SETS: Record<string, string> = { N: "ℕ", Z: "ℤ", Q: "ℚ", R: "ℝ", C: "ℂ" };

// Own keys only, so `\constructor` names nothing
const find = (names: Record<string, string>, name: string) => (Object.hasOwn(names, name) ? names[name] : undefined);

const TOKEN = /\\(text|mathrm|operatorname|mathbb)\{([^{}\\]*)\}|\\[A-Za-z]+|\\.|\d+(?:\.\d+)?|[A-Za-z]+|\S/g;

const row = (children: MathNode[]): MathNode => ({ tag: "mrow", children });

function isFunction(node: MathNode): boolean {
    if ("text" in node) return node.tag === "mi" && node.text.length > 1;
    return (node.tag === "msub" || node.tag === "msup" || node.tag === "msubsup") && isFunction(node.children[0]);
}

/** The formula's nodes, or null when it is not one */
export function parseFormula(source: string): MathNode[] | null {
    const tokens = [...source.matchAll(TOKEN)];
    let at = 0;
    let depth = 0;

    const peek = () => tokens.at(at)?.[0];
    const refuse = (): never => {
        throw new SyntaxError(source);
    };
    const expect = (token: string) => (peek() === token ? at++ : refuse());

    function nodesUntil(end: string | undefined): MathNode[] {
        if (++depth > MAX_DEPTH) refuse();
        const nodes: MathNode[] = [];
        while (peek() !== end) {
            for (const node of scripted()) {
                const before = nodes.at(-1);
                if (before && before.tag !== "mo" && node.tag !== "mo" && (isFunction(before) || isFunction(node))) {
                    nodes.push({ tag: "mtext", text: THIN_SPACE });
                }
                nodes.push(node);
            }
        }
        at++;
        depth--;
        return nodes;
    }

    function group(): MathNode {
        expect("{");
        return row(nodesUntil("}"));
    }

    function delimiter(): MathNode {
        const token = peek() ?? refuse();
        at++;
        const text = find(CHARACTERS, token) ?? find(OPERATORS, token.slice(1));
        return text && /^[()[\]|{}⌊⌋⌈⌉⟨⟩]$/.test(text) ? { tag: "mo", text } : refuse();
    }

    // One node, or the variables of a product written without spaces; a script belongs to the last
    function atoms(): MathNode[] {
        if (peek() === "{") return [group()];
        const [token, styled, argument] = tokens.at(at) ?? refuse();
        at++;
        if (styled === "mathbb") return [{ tag: "mi", text: find(SETS, argument) ?? refuse() }];
        if (styled) return [{ tag: styled === "operatorname" ? "mi" : "mtext", text: argument }];
        if (/^\d/.test(token)) return [{ tag: "mn", text: token }];
        if (/^[A-Za-z]/.test(token)) {
            const name = token.length > 2 || find(IDENTIFIERS, token) || find(OPERATORS, token);
            return name ? refuse() : [...token].map((text) => ({ tag: "mi", text }));
        }
        if (token === "\\frac") return [{ tag: "mfrac", children: [group(), group()] }];
        if (token === "\\sqrt") {
            if (peek() !== "[") return [{ tag: "msqrt", children: [group()] }];
            at++;
            const index = row(nodesUntil("]"));
            return [{ tag: "mroot", children: [group(), index] }];
        }
        if (token === "\\left") {
            const open = delimiter();
            return [row([open, ...nodesUntil("\\right"), delimiter()])];
        }
        // A bare bar has no side, but these two do
        if (token === "\\lvert") return [row([{ tag: "mo", text: "|" }, ...nodesUntil("\\rvert"), { tag: "mo", text: "|" }])];
        const space = find(SPACES, token);
        if (space) return [{ tag: "mtext", text: space }];
        const character = find(CHARACTERS, token);
        if (character) return [{ tag: "mo", text: character }];
        const name = token.startsWith("\\") ? token.slice(1) : refuse();
        const identifier = find(IDENTIFIERS, name);
        return [identifier ? { tag: "mi", text: identifier } : { tag: "mo", text: find(OPERATORS, name) ?? refuse() }];
    }

    // LaTeX takes one character without braces, so `x_10` would lose its zero
    function script(): MathNode {
        const token = peek() ?? refuse();
        if (/^\w{2,}|^[\^_]/.test(token)) refuse();
        const [node] = atoms();
        return node;
    }

    function scripted(): MathNode[] {
        const nodes = atoms();
        const scripts: { _?: MathNode; "^"?: MathNode } = {};
        for (let mark = peek(); mark === "_" || mark === "^"; mark = peek()) {
            if (scripts[mark]) refuse();
            at++;
            scripts[mark] = script();
        }
        const { _: below, "^": above } = scripts;
        const base = nodes[nodes.length - 1];
        if (below && above) nodes[nodes.length - 1] = { tag: "msubsup", children: [base, below, above] };
        else if (below) nodes[nodes.length - 1] = { tag: "msub", children: [base, below] };
        else if (above) nodes[nodes.length - 1] = { tag: "msup", children: [base, above] };
        return nodes;
    }

    try {
        const nodes = nodesUntil(undefined);
        return nodes.length > 0 ? nodes : null;
    } catch (error) {
        if (error instanceof SyntaxError) return null;
        throw error;
    }
}
