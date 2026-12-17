import { m } from "#paraglide/messages.js";

/** What a read that is not there yet shows in its place. */
export function QueryPending() {
  return <p className="p-6 text-sm text-muted-foreground">{m.common_query_loading()}</p>;
}

/** What a read that failed shows in its place: the server's words. */
export function QueryFailed({ error }: { error: Error }) {
  return (
    <p role="alert" className="p-6 text-sm whitespace-pre-wrap text-destructive">
      {m.common_query_failed({ message: error.message })}
    </p>
  );
}
