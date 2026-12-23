import type { ReactNode } from "react";

/** A name in a panel, which selects what it names. */
export function SelectButton({ onClick, children }: { onClick: () => void; children: ReactNode }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="cursor-pointer font-semibold text-primary underline-offset-4 hover:underline"
    >
      {children}
    </button>
  );
}
