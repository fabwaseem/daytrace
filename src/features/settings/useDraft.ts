// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useRef, useState } from "react";

/** A text setting: saved when typing pauses, and when the screen closes. */
export function useDraft(value: string, save: (v: string) => void): [string, (v: string) => void] {
  const [text, setText] = useState(value);
  const latest = useRef({ text, value, save });
  latest.current = { text, value, save };
  // biome-ignore lint/correctness/useExhaustiveDependencies: typing restarts the wait
  useEffect(() => {
    const t = setTimeout(() => {
      const l = latest.current;
      if (l.text !== l.value) l.save(l.text);
    }, 700);
    return () => clearTimeout(t);
  }, [text]);
  useEffect(
    () => () => {
      const l = latest.current;
      if (l.text !== l.value) l.save(l.text);
    },
    [],
  );
  return [text, setText];
}
