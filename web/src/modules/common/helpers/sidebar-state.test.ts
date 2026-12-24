import { describe, expect, it } from "vitest";
import { sidebarOpens } from "#modules/common/helpers/sidebar-state.ts";

describe("sidebarOpens", () => {
  it("opens the sidebar when no cookie says otherwise", () => {
    expect(sidebarOpens("")).toBe(true);
    expect(sidebarOpens("theme=dark")).toBe(true);
    expect(sidebarOpens("sidebar_state=true")).toBe(true);
  });

  it("keeps it folded when its cookie says so, among the others", () => {
    expect(sidebarOpens("sidebar_state=false")).toBe(false);
    expect(sidebarOpens("theme=dark; sidebar_state=false; lang=en")).toBe(false);
  });

  it("reads its own cookie only", () => {
    expect(sidebarOpens("other_sidebar_state=false")).toBe(true);
  });
});
