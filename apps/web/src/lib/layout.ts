// How the exercise screen shares its room between the statement, the code and the results (spec D56, D62)

export type Pane = "statement" | "code" | "results";
/** The results under or beside the code: their latest verdict alone, or with what explains it */
export type Drawer = "folded" | "open";
/** What the open results show: the latest run, or every run */
export type Tab = "latest" | "history";

export type Layout =
    | { kind: "split"; drawer: Drawer }
    | { kind: "focus"; pane: "statement"; drawer: Drawer }
    /** The code keeps the results beside it: a submission must show its verdict. `back`: how the panes find them */
    | { kind: "focus"; pane: "code"; drawer: Drawer; back: Drawer }
    | { kind: "focus"; pane: "results" };

export const START: Layout = { kind: "split", drawer: "folded" };

export const drawerOf = (layout: Layout): Drawer => ("drawer" in layout ? layout.drawer : "open");

export function focusOn(layout: Layout, pane: Pane): Layout {
    switch (pane) {
        case "statement":
            return { kind: "focus", pane, drawer: drawerOf(layout) };
        case "code":
            return { kind: "focus", pane, drawer: "folded", back: drawerOf(layout) };
        case "results":
            return { kind: "focus", pane };
    }
}

export const leaveFocus = (layout: Layout): Layout => ({ kind: "split", drawer: "back" in layout ? layout.back : drawerOf(layout) });

export const hasFocus = (layout: Layout, pane: Pane) => layout.kind === "focus" && layout.pane === pane;

export function withDrawer(layout: Layout, drawer: Drawer): Layout {
    if (!("drawer" in layout)) return drawer === "open" ? layout : { kind: "split", drawer };
    // Opened or folded while the code is alone: so the panes find them too
    return "back" in layout ? { ...layout, drawer, back: drawer } : { ...layout, drawer };
}

/** Back to the panes when the code is hidden: a draft that is not saved is told beside it */
export const withCode = (layout: Layout): Layout =>
    layout.kind === "split" || layout.pane === "code" ? layout : leaveFocus(layout);
