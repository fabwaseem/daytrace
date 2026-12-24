// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { AnimatePresence, motion } from "motion/react";
import { Close } from "../../components/ui/icons.tsx";
import { Button, IconButton } from "../../components/ui/index.tsx";
import { undoLast } from "../../lib/data.ts";
import { ipc } from "../../lib/ipc.ts";
import { complain, dismiss, useApp } from "../../lib/store.ts";

export function Toaster() {
  const toasts = useApp((s) => s.toasts);
  return (
    <div
      className="pointer-events-none fixed inset-x-0 bottom-5 z-50 flex flex-col items-center gap-2"
      role="status"
    >
      <AnimatePresence initial={false}>
        {toasts.map((t) => (
          <motion.div
            key={t.id}
            layout
            initial={{ opacity: 0, y: 10 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.16, ease: "easeOut" }}
            className={`pointer-events-auto flex max-w-[560px] items-center gap-3 rounded-[7px] border py-1.5 pr-1.5 pl-3.5 shadow-float ${
              t.tone === "bad" ? "border-bad bg-bad-bg" : "border-line bg-raised"
            }`}
          >
            <span className="min-w-0 break-words py-1">{t.text}</span>
            {t.undo && (
              <Button
                look="ghost"
                className="h-7! px-2.5! text-tide"
                onClick={() => {
                  dismiss(t.id);
                  void undoLast();
                }}
              >
                Undo
              </Button>
            )}
            {t.file && (
              <span className="flex">
                {(
                  [
                    ["Open", "saved"],
                    ["Show in folder", "savedFolder"],
                  ] as const
                ).map(([label, place]) => (
                  <Button
                    key={place}
                    look="ghost"
                    className="h-7! px-2.5! text-tide"
                    onClick={() => {
                      dismiss(t.id);
                      void ipc.openPlace(place).catch(complain);
                    }}
                  >
                    {label}
                  </Button>
                ))}
              </span>
            )}
            <IconButton label="Dismiss" onClick={() => dismiss(t.id)}>
              <Close />
            </IconButton>
          </motion.div>
        ))}
      </AnimatePresence>
    </div>
  );
}
