// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import type { ReactNode } from "react";
import { Button } from "../../components/ui/index.tsx";

/** The buttons of a form. They stay in view however long the form is. */
export function FormBar(props: { dirty: boolean; onDiscard: () => void; children: ReactNode }) {
  return (
    <div className="sticky bottom-0 z-10 -mx-6 flex items-center gap-2 border-line border-t bg-paper px-6 py-3">
      {props.children}
      {props.dirty && (
        <span className="order-first mr-auto flex items-center gap-1 text-lamp">
          Not saved yet
          <Button look="ghost" className="h-7! px-2! text-soft" onClick={props.onDiscard}>
            Discard
          </Button>
        </span>
      )}
    </div>
  );
}
