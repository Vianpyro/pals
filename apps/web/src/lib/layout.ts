// How the exercise screen shares its room between the statement, the code and the results (spec D56)

export type Pane = "statement" | "code" | "results";
/** The results under the code: their bar alone, or with what it holds */
export type Drawer = "folded" | "open";
/** What the open results show: the latest run, or every run */
export type Tab = "latest" | "history";

export type Layout =
    | { kind: "split"; drawer: Drawer }
    /** The code keeps the results under it: a submission must show its verdict */
    | { kind: "focus"; pane: "statement" | "code"; drawer: Drawer }
    | { kind: "focus"; pane: "results" };

export const START: Layout = { kind: "split", drawer: "folded" };

export const drawerOf = (layout: Layout): Drawer => ("drawer" in layout ? layout.drawer : "open");

export const focusOn = (layout: Layout, pane: Pane): Layout =>
    pane === "results" ? { kind: "focus", pane } : { kind: "focus", pane, drawer: drawerOf(layout) };

export const leaveFocus = (layout: Layout): Layout => ({ kind: "split", drawer: drawerOf(layout) });

export const hasFocus = (layout: Layout, pane: Pane) => layout.kind === "focus" && layout.pane === pane;

export function withDrawer(layout: Layout, drawer: Drawer): Layout {
    if (!("drawer" in layout)) return drawer === "open" ? layout : { kind: "split", drawer };
    return { ...layout, drawer };
}

/** Back to the panes when the code is hidden: a draft that is not saved is told beside it */
export const withCode = (layout: Layout): Layout =>
    layout.kind === "split" || layout.pane === "code" ? layout : leaveFocus(layout);
