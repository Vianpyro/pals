<script lang="ts">
    import type { Attachment } from "svelte/attachments";
    import type { MathNode } from "./math.ts";

    let { formula }: { formula: readonly MathNode[] } = $props();

    const draw =
        (nodes: readonly MathNode[]): Attachment<MathMLElement> =>
        (math) => {
            const elementOf = (node: MathNode): Element => {
                const element = document.createElementNS(math.namespaceURI, node.tag);
                element.append(...("text" in node ? [node.text] : node.children.map(elementOf)));
                return element;
            };
            math.replaceChildren(...nodes.map(elementOf));
        };
</script>

<!-- Display style, because an inline fraction is too small to read -->
<math displaystyle="true" {@attach draw(formula)}></math>
