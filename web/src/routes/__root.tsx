import { createRootRouteWithContext, Link, Outlet } from "@tanstack/react-router";
import { m } from "#paraglide/messages.js";
import type { RouterContext } from "#router.ts";

/** The frame of every page: flow's name, and the link to the workflows. */
function Shell() {
  return (
    <div className="flex min-h-svh flex-col">
      <header className="flex items-center gap-6 border-b px-6 py-3">
        <Link to="/" className="text-lg font-bold text-primary">
          {m.common_shell_title()}
        </Link>
        <nav>
          <Link to="/workflows" className="text-sm" activeProps={{ className: "font-semibold" }}>
            {m.common_shell_workflows_link()}
          </Link>
        </nav>
      </header>
      <main className="flex flex-1 flex-col">
        <Outlet />
      </main>
    </div>
  );
}

/** The root of every route, which hands them the router's context, in the frame. */
export const Route = createRootRouteWithContext<RouterContext>()({ component: Shell });
