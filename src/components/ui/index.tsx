// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { ContextMenu as BaseContext } from "@base-ui/react/context-menu";
import { Dialog as BaseDialog } from "@base-ui/react/dialog";
import { Menu as BaseMenu } from "@base-ui/react/menu";
import { Select as BaseSelect } from "@base-ui/react/select";
import { Switch as BaseSwitch } from "@base-ui/react/switch";
import { type ButtonHTMLAttributes, type ReactElement, type ReactNode, type Ref, useId, useRef } from "react";
import { Check, Close, Down } from "./icons.tsx";

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  look?: "plain" | "main" | "bad" | "ghost";
  ref?: Ref<HTMLButtonElement>;
};
export function Button({ look = "plain", className = "", ...rest }: ButtonProps) {
  const kind = { plain: "", main: "btn-main", bad: "btn-bad", ghost: "btn-plain" }[look];
  return <button type="button" className={`btn ${kind} ${className}`} {...rest} />;
}
export function IconButton({ label, className = "", ...rest }: ButtonProps & { label: string }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={`btn btn-plain btn-icon ${className}`}
      {...rest}
    />
  );
}

export const Kbd = ({ children }: { children: ReactNode }) => <kbd className="kbd">{children}</kbd>;

export const Swatch = ({ color }: { color: string | null | undefined }) => (
  <span
    data-swatch=""
    className="swatch"
    style={{ background: color ? `var(--${color})` : "var(--quiet)" }}
  />
);

export interface Option {
  value: string;
  label: string;
  color?: string;
}
export function Select(props: {
  label: string;
  value: string;
  options: Option[];
  onChange: (v: string) => void;
  hideLabel?: boolean;
  className?: string;
}) {
  const current = props.options.find((o) => o.value === props.value);
  return (
    <div className="min-w-0">
      <BaseSelect.Root
        items={props.options}
        value={props.value}
        onValueChange={(v) => props.onChange(String(v ?? ""))}
      >
        {!props.hideLabel && (
          <BaseSelect.Label className="mb-1 block text-soft text-xs">{props.label}</BaseSelect.Label>
        )}
        <BaseSelect.Trigger
          aria-label={props.hideLabel ? props.label : undefined}
          className={`btn justify-between! px-2.5! font-normal! ${props.className ?? "w-full"}`}
        >
          <span className="flex min-w-0 items-center gap-2">
            {current?.color !== undefined && <Swatch color={current.color} />}
            <BaseSelect.Value className="truncate" />
          </span>
          <BaseSelect.Icon className="text-soft">
            <Down />
          </BaseSelect.Icon>
        </BaseSelect.Trigger>
        <BaseSelect.Portal>
          <BaseSelect.Positioner sideOffset={4} alignItemWithTrigger={false} className="z-50">
            <BaseSelect.Popup className="popup max-h-[min(22rem,var(--available-height))] min-w-(--anchor-width) overflow-y-auto py-1">
              <BaseSelect.List>
                {props.options.map((o) => (
                  <BaseSelect.Item key={o.value} value={o.value} className="item">
                    {o.color !== undefined && <Swatch color={o.color} />}
                    <BaseSelect.ItemText className="flex-1 pr-4">{o.label}</BaseSelect.ItemText>
                    <BaseSelect.ItemIndicator>
                      <Check />
                    </BaseSelect.ItemIndicator>
                  </BaseSelect.Item>
                ))}
              </BaseSelect.List>
            </BaseSelect.Popup>
          </BaseSelect.Positioner>
        </BaseSelect.Portal>
      </BaseSelect.Root>
    </div>
  );
}

export function Switch(props: {
  label: string;
  hint?: ReactNode;
  checked: boolean;
  onChange: (on: boolean) => void;
  hideLabel?: boolean;
  disabled?: boolean;
}) {
  const id = useId();
  const control = (
    <BaseSwitch.Root
      checked={props.checked}
      disabled={props.disabled}
      onCheckedChange={props.onChange}
      aria-label={props.hideLabel ? props.label : undefined}
      aria-labelledby={props.hideLabel ? undefined : id}
      className="flex h-[18px] w-8 flex-none rounded-full border border-quiet bg-paper p-px transition-colors duration-150 hover:border-tide data-disabled:opacity-50 data-checked:border-tide data-checked:bg-tide"
    >
      <BaseSwitch.Thumb className="size-3.5 rounded-full bg-quiet transition-transform duration-150 data-checked:translate-x-3.5 data-checked:bg-on-tide" />
    </BaseSwitch.Root>
  );
  if (props.hideLabel) return control;
  return (
    <div className="flex items-start justify-between gap-6">
      <div>
        <div id={id}>{props.label}</div>
        {props.hint && <div className="mt-0.5 max-w-[62ch] text-soft text-xs">{props.hint}</div>}
      </div>
      {control}
    </div>
  );
}

export function Field(props: {
  label: string;
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  hint?: string;
  error?: string | null;
  autoFocus?: boolean;
  suffix?: string;
  className?: string;
  list?: string[];
}) {
  const id = useId();
  const note = props.error ?? props.hint;
  return (
    <div className={props.className}>
      <label htmlFor={id} className="mb-1 block text-soft text-xs">
        {props.label}
      </label>
      <div className="flex items-center gap-2">
        <input
          id={id}
          className="field"
          value={props.value}
          placeholder={props.placeholder}
          aria-invalid={props.error ? true : undefined}
          aria-describedby={note ? `${id}-n` : undefined}
          // biome-ignore lint/a11y/noAutofocus: only used for the first field of a dialog
          autoFocus={props.autoFocus}
          list={props.list ? `${id}-l` : undefined}
          onChange={(e) => props.onChange(e.target.value)}
        />
        {props.suffix && <span className="text-soft">{props.suffix}</span>}
      </div>
      {props.list && (
        <datalist id={`${id}-l`}>
          {props.list.map((o) => (
            <option key={o} value={o} />
          ))}
        </datalist>
      )}
      {note && (
        <div id={`${id}-n`} className={`mt-1 text-xs ${props.error ? "text-bad" : "text-soft"}`}>
          {note}
        </div>
      )}
    </div>
  );
}

export function Area(props: {
  label: string;
  value: string;
  onChange: (v: string) => void;
  rows: number;
  placeholder?: string;
}) {
  const id = useId();
  return (
    <div>
      <label htmlFor={id} className="mb-1 block text-soft text-xs">
        {props.label}
      </label>
      <textarea
        id={id}
        className="field block"
        rows={props.rows}
        maxLength={600}
        value={props.value}
        placeholder={props.placeholder}
        onChange={(e) => props.onChange(e.target.value)}
      />
    </div>
  );
}

export function Segmented<T extends string>(props: {
  label: string;
  value: T;
  options: [T, string][];
  onChange: (v: T) => void;
}) {
  return (
    <fieldset aria-label={props.label} className="inline-flex rounded-ctl border border-line bg-raised p-0.5">
      {props.options.map(([v, label]) => (
        <button
          key={v}
          type="button"
          aria-pressed={v === props.value}
          onClick={() => props.onChange(v)}
          className="h-6 rounded-[3px] px-2.5 text-soft hover:text-ink aria-pressed:bg-picked aria-pressed:text-ink"
        >
          {label}
        </button>
      ))}
    </fieldset>
  );
}

// Where the keyboard was before a dialog or menu took it. Those live outside of main.
let last: Element | null = null;
document.addEventListener("focusin", (e) => {
  if (e.target instanceof Element && e.target.closest("main, header")) last = e.target;
});
const goBack = () =>
  last instanceof HTMLElement && last.isConnected
    ? last
    : document.querySelector<HTMLElement>("main [role=listbox], main button");

export function Dialog(given: {
  open: boolean;
  onClose: () => void;
  title: string;
  children: ReactNode;
  width?: number;
  description?: string;
  hideTitle?: boolean;
}) {
  // While it fades out, a dialog keeps what it showed.
  const shown = useRef(given);
  if (given.open) shown.current = given;
  const props = { ...shown.current, open: given.open };
  return (
    <BaseDialog.Root open={props.open} onOpenChange={(o) => !o && props.onClose()}>
      <BaseDialog.Portal>
        <BaseDialog.Backdrop className="fixed inset-0 z-40 bg-(--scrim) transition-opacity duration-150 data-ending-style:opacity-0 data-starting-style:opacity-0" />
        <BaseDialog.Popup
          finalFocus={goBack}
          style={{ width: props.width ?? 440 }}
          className="popup fixed top-[12vh] left-1/2 z-40 flex max-h-[80vh] max-w-[calc(100vw-48px)] -translate-x-1/2 flex-col rounded-dlg!"
        >
          <div className={props.hideTitle ? "sr-only" : "flex items-start justify-between gap-4 px-5 pt-4"}>
            <div>
              <BaseDialog.Title className="font-figure text-xl leading-tight">{props.title}</BaseDialog.Title>
              {props.description && (
                <BaseDialog.Description className="mt-1 text-soft">
                  {props.description}
                </BaseDialog.Description>
              )}
            </div>
            {!props.hideTitle && (
              <BaseDialog.Close render={<IconButton label="Close" className="-mr-1.5" />}>
                <Close />
              </BaseDialog.Close>
            )}
          </div>
          {props.children}
        </BaseDialog.Popup>
      </BaseDialog.Portal>
    </BaseDialog.Root>
  );
}

export function Confirm(props: {
  open: boolean;
  title: string;
  text: ReactNode;
  action: string;
  onConfirm: () => void;
  onClose: () => void;
}) {
  return (
    <Dialog open={props.open} onClose={props.onClose} title={props.title} width={420}>
      <div className="px-5 pt-2 text-soft">{props.text}</div>
      <div className="flex justify-end gap-2 px-5 py-4">
        <Button onClick={props.onClose}>Cancel</Button>
        <Button
          look="bad"
          onClick={() => {
            props.onClose();
            props.onConfirm();
          }}
        >
          {props.action}
        </Button>
      </div>
    </Dialog>
  );
}

export type MenuEntry =
  | { label: string; onSelect: () => void; keys?: string; disabled?: boolean; bad?: boolean }
  | "line"
  | { heading: string };

function entries(items: MenuEntry[], Part: typeof BaseMenu | typeof BaseContext) {
  return items.map((m, i) => {
    // biome-ignore lint/suspicious/noArrayIndexKey: menus are rebuilt whole
    if (m === "line") return <Part.Separator key={i} className="my-1 h-px bg-line" />;
    if ("heading" in m) {
      return (
        <div key={m.heading} className="px-3.5 pt-1.5 pb-1 text-soft text-xs">
          {m.heading}
        </div>
      );
    }
    return (
      <Part.Item
        key={m.label}
        disabled={m.disabled}
        onClick={m.onSelect}
        className={`item ${m.bad ? "text-bad" : ""}`}
      >
        <span className="flex-1 pr-6">{m.label}</span>
        {m.keys && <span className="text-soft text-xs">{m.keys}</span>}
      </Part.Item>
    );
  });
}

export function Menu(props: {
  trigger: ReactElement;
  items: MenuEntry[];
  align?: "start" | "end";
  children?: ReactNode;
}) {
  return (
    <BaseMenu.Root>
      <BaseMenu.Trigger render={props.trigger} />
      <BaseMenu.Portal>
        <BaseMenu.Positioner sideOffset={5} align={props.align ?? "end"} className="z-50">
          <BaseMenu.Popup className="popup min-w-48 py-1">{entries(props.items, BaseMenu)}</BaseMenu.Popup>
        </BaseMenu.Positioner>
      </BaseMenu.Portal>
    </BaseMenu.Root>
  );
}

export function ContextMenu(props: { items: MenuEntry[]; children: ReactElement }) {
  return (
    <BaseContext.Root>
      <BaseContext.Trigger render={props.children} />
      <BaseContext.Portal>
        <BaseContext.Positioner className="z-50">
          <BaseContext.Popup className="popup min-w-52 py-1">
            {entries(props.items, BaseContext)}
          </BaseContext.Popup>
        </BaseContext.Positioner>
      </BaseContext.Portal>
    </BaseContext.Root>
  );
}

/** An empty or failed screen: what it is, and what to do. */
export function Notice(props: { title: string; text: ReactNode; children?: ReactNode }) {
  return (
    <div className="flex h-full flex-col items-start justify-center px-[max(2.5rem,12%)] py-10">
      <h2 className="font-figure text-2xl">{props.title}</h2>
      <p className="mt-2 max-w-[56ch] text-soft">{props.text}</p>
      {props.children && <div className="mt-5 flex gap-2">{props.children}</div>}
    </div>
  );
}

export function Failed({ error, retry }: { error: unknown; retry: () => void }) {
  return (
    <Notice title="This could not be loaded" text={error instanceof Error ? error.message : String(error)}>
      <Button onClick={retry}>Try again</Button>
    </Notice>
  );
}
