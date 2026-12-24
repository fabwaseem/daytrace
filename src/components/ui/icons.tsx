// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import type { ReactNode, SVGProps } from "react";

function make(children: ReactNode) {
  return (props: SVGProps<SVGSVGElement>) => {
    return (
      <svg
        width="16"
        height="16"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
        {...props}
      >
        {children}
      </svg>
    );
  };
}

export const Search = make(
  <>
    <circle cx="7" cy="7" r="4.3" />
    <path d="m10.3 10.3 3.2 3.2" />
  </>,
);
export const Gear = make(
  <>
    <path d="M2 4.5h6M11.5 4.5H14M2 11.5h2.5M8 11.5h6" />
    <circle cx="9.7" cy="4.5" r="1.8" />
    <circle cx="6.2" cy="11.5" r="1.8" />
  </>,
);
export const Left = make(<path d="M10 3.5 5.5 8l4.5 4.5" />);
export const Right = make(<path d="M6 3.5 10.5 8 6 12.5" />);
export const Down = make(<path d="m4 6 4 4 4-4" />);
export const Check = make(<path d="m3 8.5 3.2 3.2L13 4.8" />);
export const Close = make(<path d="m4 4 8 8M12 4l-8 8" />);
export const Plus = make(<path d="M8 3v10M3 8h10" />);
export const Pause = make(<path d="M5.5 3.5v9M10.5 3.5v9" />);
export const Play = make(<path d="M5 3.2v9.6L12.6 8Z" />);
export const Target = make(
  <>
    <circle cx="8" cy="8" r="5.5" />
    <circle cx="8" cy="8" r="2" />
  </>,
);
export const More = make(<path d="M3.5 8h.01M8 8h.01M12.5 8h.01" strokeWidth="2.2" />);
export const Pencil = make(<path d="m3 13 .6-2.8L10.8 3l2.2 2.2-7.2 7.2L3 13Z" />);
export const Trash = make(<path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.3 4.5l.6 8.5h6.2l.6-8.5" />);
export const Lock = make(
  <>
    <rect x="3.5" y="7" width="9" height="6.5" rx="1.2" />
    <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />
  </>,
);
