// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { Autocomplete } from "@base-ui/react/autocomplete";
import { Dialog } from "@base-ui/react/dialog";
import { Menu } from "@base-ui/react/menu";
import { Switch } from "@base-ui/react/switch";
import { Tooltip } from "@base-ui/react/tooltip";
import clsx from "clsx";
import {
  type ButtonHTMLAttributes,
  type ComponentProps,
  type FormEvent,
  type ReactElement,
  type ReactNode,
  type Ref,
  useEffect,
  useState,
} from "react";
import { keyNames } from "@/lib/system";
import { Icon, type IconName } from "./icons";

export { Icon, type IconName, Wren } from "./icons";

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  look?: "plain" | "ink" | "bare";
  icon?: IconName;
  ref?: Ref<HTMLButtonElement>;
};
export function Button({ look = "plain", icon, className, children, ...p }: ButtonProps) {
  return (
    <button type="button" className={clsx("btn", look === "ink" && "btn-ink", look === "bare" && "btn-bare", className)} {...p}>
      {icon && <Icon name={icon} size={16} />}
      {children}
    </button>
  );
}

export function Hint({ text, keys, children }: { text: string; keys?: string; children: ReactElement }) {
  return (
    <Tooltip.Root>
      <Tooltip.Trigger render={children} />
      <Tooltip.Portal>
        <Tooltip.Positioner sideOffset={6} className="z-50">
          <Tooltip.Popup className="popup flex items-center gap-2 px-2 py-1 text-xs font-semibold">
            {text}
            {keys && <span className="key">{keyNames(keys)}</span>}
          </Tooltip.Popup>
        </Tooltip.Positioner>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

export function IconButton({
  icon,
  label,
  keys,
  className,
  ...p
}: Omit<ButtonProps, "look"> & { icon: IconName; label: string; keys?: string }) {
  return (
    <Hint text={label} keys={keys}>
      <button type="button" aria-label={label} className={clsx("icon-btn", className)} {...p}>
        <Icon name={icon} />
      </button>
    </Hint>
  );
}

export interface Choice {
  label: string;
  icon?: IconName;
  keys?: string;
  note?: string;
  disabled?: boolean;
  run: () => void;
}
export function MenuButton({
  children,
  choices,
  align = "start",
  side,
}: {
  children: ReactElement;
  choices: (Choice | null)[];
  align?: "start" | "end";
  side?: "top" | "bottom";
}) {
  return (
    <Menu.Root>
      <Menu.Trigger render={children} />
      <Menu.Portal>
        <Menu.Positioner sideOffset={4} align={align} side={side} className="z-50">
          <Menu.Popup className="popup max-h-[70vh] min-w-52 max-w-80 overflow-y-auto">
            {choices.map((c, i) =>
              c ? (
                <Menu.Item key={c.label} className="item" disabled={c.disabled} onClick={c.run}>
                  {c.icon && <Icon name={c.icon} size={16} />}
                  <span className="min-w-0 flex-1">
                    {c.label}
                    {c.note && <span className="soft block text-xs">{c.note}</span>}
                  </span>
                  {c.keys && <span className="soft text-xs">{keyNames(c.keys)}</span>}
                </Menu.Item>
              ) : (
                <Menu.Separator key={`s${i}`} className="rule" />
              ),
            )}
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
  );
}

export function Sheet({
  open,
  onClose,
  title,
  children,
  footer,
  width = 460,
  onSubmit,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  children: ReactNode;
  footer?: ReactNode;
  width?: number;
  onSubmit?: () => void;
}) {
  const submit = (e: FormEvent) => {
    e.preventDefault();
    onSubmit?.();
  };
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 z-40 bg-black/35 transition-opacity duration-150 data-ending-style:opacity-0 data-starting-style:opacity-0" />
        <Dialog.Popup
          className="popup fixed top-1/2 left-1/2 z-40 flex max-h-[calc(100vh-64px)] max-w-[calc(100vw-40px)] -translate-x-1/2 -translate-y-1/2 flex-col !p-0"
          style={{ width }}
        >
          <form className="flex min-h-0 flex-col" onSubmit={submit}>
            <header className="flex items-center gap-3 px-5 pt-4 pb-1">
              <Dialog.Title className="flex-1 text-lg">{title}</Dialog.Title>
              <Dialog.Close className="icon-btn -mr-2" aria-label="Close">
                <Icon name="close" />
              </Dialog.Close>
            </header>
            <div className="min-h-0 overflow-y-auto px-5 pt-1 pb-4">{children}</div>
            {footer && <footer className="flex justify-end gap-2 border-line border-t px-5 py-3">{footer}</footer>}
          </form>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

export function Toggle({ on, set, label, disabled }: { on: boolean; set: (v: boolean) => void; label: string; disabled?: boolean }) {
  return (
    <Switch.Root checked={on} onCheckedChange={set} aria-label={label} className="toggle" disabled={disabled}>
      <Switch.Thumb />
    </Switch.Root>
  );
}

/** Free text with suggestions from what is already in the archive. */
export function Suggest({
  value,
  set,
  items,
  label,
  className,
  onPick,
  strict,
  ...p
}: {
  value: string;
  set: (v: string) => void;
  items: string[];
  label: string;
  /** A suggestion was chosen, by mouse or Enter. */
  onPick?: (v: string) => void;
  /** Highlight the first match, so Enter takes it. */
  strict?: boolean;
} & Omit<ComponentProps<"input">, "value" | "onChange" | "defaultValue">) {
  const [open, setOpen] = useState(false);
  // Emptying the field ends the search. Clicking it or pressing the down arrow still shows everything.
  useEffect(() => {
    if (!value) setOpen(false);
  }, [value]);
  // An open list hides the rest of the window from screen readers, so an empty one must not stay open.
  const some = items.some((i) => i.toLowerCase().includes(value.trim().toLowerCase()));
  return (
    <Autocomplete.Root
      items={items}
      open={open && some}
      onOpenChange={setOpen}
      value={value}
      onValueChange={(v, d) => {
        set(v);
        if (d.reason === "item-press") onPick?.(v);
      }}
      limit={9}
      openOnInputClick
      autoHighlight={strict}
    >
      <Autocomplete.Input aria-label={label} className={className} spellCheck={false} {...p} />
      <Autocomplete.Portal>
        <Autocomplete.Positioner className="z-50 outline-none" sideOffset={3} align="start">
          <Autocomplete.Popup className="popup max-h-72 w-(--anchor-width) min-w-44 overflow-y-auto data-empty:hidden">
            <Autocomplete.List>
              {(v: string) => (
                <Autocomplete.Item key={v} value={v} className="item">
                  <span className="truncate">{v}</span>
                </Autocomplete.Item>
              )}
            </Autocomplete.List>
          </Autocomplete.Popup>
        </Autocomplete.Positioner>
      </Autocomplete.Portal>
    </Autocomplete.Root>
  );
}

export function Select({
  value,
  set,
  options,
  label,
  className,
}: {
  value: string;
  set: (v: string) => void;
  options: [string, string][];
  label: string;
  className?: string;
}) {
  return (
    <select aria-label={label} className={clsx("field pr-6", className)} value={value} onChange={(e) => set(e.target.value)}>
      {options.map(([v, t]) => (
        <option key={v} value={v}>
          {t}
        </option>
      ))}
    </select>
  );
}

export function Empty({ title, children, icon }: { title: string; children?: ReactNode; icon?: IconName }) {
  return (
    <div className="m-auto flex max-w-sm flex-col items-center gap-2 p-8 text-center">
      {icon && <Icon name={icon} size={30} className="mb-1 flex-none text-edge" />}
      <h2>{title}</h2>
      <div className="soft flex flex-col items-center gap-3 text-pretty">{children}</div>
    </div>
  );
}
