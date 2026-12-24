import { createRootRouteWithContext, Link, Outlet, useMatchRoute } from "@tanstack/react-router";
import { Workflow, type LucideIcon } from "lucide-react";
import { useState } from "react";
import flowIcon from "#assets/flow.svg";
import { sidebarOpens } from "#modules/common/helpers/sidebar-state.ts";
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarHeader,
  SidebarInset,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarProvider,
  SidebarRail,
  SidebarTrigger,
  useSidebar,
} from "#modules/common/ui/sidebar.tsx";
import { TooltipProvider } from "#modules/common/ui/tooltip.tsx";
import { m } from "#paraglide/messages.js";
import type { RouterContext } from "#router.ts";
import type { FileRouteTypes } from "#routeTree.gen.ts";

/** A page that takes no parameter, as a section of the menu is. */
type SectionPath = Exclude<FileRouteTypes["to"], `${string}$${string}`>;

/** A section of the page, as the menu shows it: its page, its icon and its word. */
type Section = {
  to: SectionPath;
  icon: LucideIcon;
  label: () => string;
};

/** The sections of the page, in the order of the menu: a new section adds its line here. */
const sections: Section[] = [{ to: "/workflows", icon: Workflow, label: m.common_shell_menu_workflows }];

/**
 * The entry of a section: active on its page and on every page under it, and named by a tooltip once folded. Its
 * `Link` gives itself `aria-current`, by the same rule as the router's match. On a narrow screen, where the sidebar is
 * a sheet over the page, a click closes it, as the page it opens is under it.
 */
function SectionEntry({ section }: { section: Section }) {
  const matchRoute = useMatchRoute();
  const { setOpenMobile } = useSidebar();
  const isActive = matchRoute({ to: section.to, fuzzy: true }) !== false;
  const label = section.label();

  return (
    <SidebarMenuItem>
      <SidebarMenuButton
        isActive={isActive}
        tooltip={label}
        render={<Link to={section.to} />}
        onClick={() => setOpenMobile(false)}
      >
        <section.icon />
        <span>{label}</span>
      </SidebarMenuButton>
    </SidebarMenuItem>
  );
}

/** The head of the sidebar: flow's icon and name, a link to the start, which keeps the name once folded. */
function ShellHead() {
  const { setOpenMobile } = useSidebar();

  return (
    <SidebarMenuItem>
      <SidebarMenuButton size="lg" render={<Link to="/" />} onClick={() => setOpenMobile(false)}>
        <img src={flowIcon} alt="" className="size-8 shrink-0" />
        <span className="text-lg font-semibold text-foreground">{m.common_shell_title()}</span>
      </SidebarMenuButton>
    </SidebarMenuItem>
  );
}

/**
 * The frame of every page: a sidebar with flow's icon and name, then the menu of its sections. It folds down to its
 * icons, and remembers it in shadcn's cookie; on a narrow screen it opens over the page, from a bar at its top.
 */
function Shell() {
  const [defaultOpen] = useState(() => sidebarOpens(document.cookie));
  const fold = m.common_shell_fold();

  return (
    <TooltipProvider>
      <SidebarProvider defaultOpen={defaultOpen}>
        <Sidebar collapsible="icon">
          <SidebarHeader>
            <SidebarMenu>
              <ShellHead />
            </SidebarMenu>
          </SidebarHeader>
          <SidebarContent>
            <SidebarGroup>
              <nav aria-label={m.common_shell_menu()}>
                <SidebarMenu>
                  {sections.map(section => (
                    <SectionEntry key={section.to} section={section} />
                  ))}
                </SidebarMenu>
              </nav>
            </SidebarGroup>
          </SidebarContent>
          <SidebarFooter>
            <SidebarTrigger aria-label={fold} />
          </SidebarFooter>
          <SidebarRail />
        </Sidebar>
        {/* A flex item of the sidebar's row: without min-w-0, a long guard widens it and the page scrolls sideways. */}
        <SidebarInset className="min-w-0">
          <div className="flex items-center gap-2 border-b px-2 py-1 md:hidden">
            <SidebarTrigger aria-label={fold} />
            <img src={flowIcon} alt="" className="size-5" />
            <span className="font-semibold text-foreground">{m.common_shell_title()}</span>
          </div>
          <Outlet />
        </SidebarInset>
      </SidebarProvider>
    </TooltipProvider>
  );
}

/** The root of every route, which hands them the router's context, in the frame. */
export const Route = createRootRouteWithContext<RouterContext>()({ component: Shell });
