/**
 * The cookie in which shadcn's `SidebarProvider` writes whether the sidebar is open, as `true` or `false`. Its name is
 * the `SIDEBAR_COOKIE_NAME` of `ui/sidebar.tsx`, which does not export it.
 */
const sidebarCookie = "sidebar_state";

/** Whether the sidebar opens, from the page's `document.cookie`: open, unless its cookie says it was folded. */
export function sidebarOpens(cookies: string): boolean {
  return !cookies.split(";").some(cookie => cookie.trim() === `${sidebarCookie}=false`);
}
