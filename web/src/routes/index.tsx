import { createFileRoute, redirect } from "@tanstack/react-router";

/** `/`: the workflows, the one section of the page. */
export const Route = createFileRoute("/")({
  beforeLoad: () => {
    throw redirect({ to: "/workflows", replace: true });
  },
});
