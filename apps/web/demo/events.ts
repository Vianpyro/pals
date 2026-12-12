// Stands in for @pals/ui/events in the demo's build (vite.demo.config.js)
import type * as Events from "@pals/ui/events";
import { server } from "./instance.ts";

// Typed as the real one: the type checker refuses any drift from it
export const followRuns: typeof Events.followRuns = server.followRuns;
