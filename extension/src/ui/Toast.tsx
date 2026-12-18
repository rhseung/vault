import { Glyph } from "./Glyph";

import type { ReactNode } from "react";

export function Toast({ message, trailing }: { message: string; trailing?: ReactNode }) {
  return (
    <div className="toast" role="status">
      <Glyph />
      <span>{message}</span>
      {trailing === undefined ? null : <span className="toast__trailing">{trailing}</span>}
    </div>
  );
}
