// Stands in for @pals/ui/api in the demo's build (vite.demo.config.js)
import { server } from "./instance.ts";

export const {
    signInOptions,
    openIdStart,
    signIn,
    signOut,
    preferences,
    chooseTheme,
    spaces,
    capabilities,
    catalog,
    exercises,
    results,
    resultsFile,
    statement,
    visibleCases,
    history,
    draft,
    saveDraft,
    submit,
    progress,
} = server.api;
