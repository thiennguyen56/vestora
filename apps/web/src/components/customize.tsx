import { useEffect, useRef, useState } from "react";
import { ChevronDown, ChevronUp, GripVertical, X } from "lucide-react";
import { Options, Toggle } from "./preferences";

export const groups = ["Asset class", "Asset", "Account"];
export const periods = ["1M", "3M", "6M", "YTD", "All"];
const names = [
  "Wealth summary",
  "Invested capital",
  "Cost allocation",
  "Top holdings",
  "Recent activity",
];
export const defaultLayout = {
  currency: "VND",
  period: "YTD",
  group: groups[0],
  widgets: names.map((name) => ({ name, visible: name !== "Recent activity" })),
};
export type Layout = typeof defaultLayout;
export function readLayout(key: string): Layout {
  try {
    const layout: Layout = JSON.parse(localStorage.getItem(key) || "null");
    if (
      layout &&
      names.every((name) => layout.widgets.some((w) => w.name === name)) &&
      layout.widgets.length === names.length &&
      groups.includes(layout.group) &&
      periods.includes(layout.period) &&
      ["VND", "USD", "Both"].includes(layout.currency)
    )
      return layout;
  } catch {
    /* Use defaults if storage is unavailable. */
  }
  return defaultLayout;
}

export default function Customize({
  layout,
  name,
  close,
  save,
}: {
  layout: Layout;
  name: string;
  close: () => void;
  save: (value: Layout) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const drag = useRef(-1);
  const [draft, setDraft] = useState(layout);
  const [error, setError] = useState("");
  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  function move(from: number, to: number) {
    if (from < 0 || from === to) return;
    const widgets = [...draft.widgets];
    widgets.splice(to, 0, widgets.splice(from, 1)[0]);
    setDraft({ ...draft, widgets });
  }

  return (
    <dialog
      ref={dialog}
      className="drawer"
      aria-labelledby="drawer-title"
      onCancel={close}
      onClick={(e) => {
        if (e.target === e.currentTarget) close();
      }}
    >
      <div className="flex min-h-full flex-col">
        <header className="flex justify-between gap-2 border-b border-rule p-6">
          <div className="min-w-0">
            <h2 id="drawer-title">Customize dashboard</h2>
            <p className="truncate text-secondary">{name}</p>
          </div>
          <button className="icon-button" aria-label="Close" onClick={close}>
            <X />
          </button>
        </header>
        <div className="flex-1 p-6">
          <h3>Display currency</h3>
          <Options
            label="Display currency"
            items={["VND", "USD", "Both"]}
            value={draft.currency}
            change={(currency) => setDraft({ ...draft, currency })}
          />
          <p className="mt-2 text-sm text-secondary">
            Display only. Your ledger stays unchanged.
          </p>
          <h3 className="mt-5">Default period</h3>
          <Options
            label="Default period"
            items={periods}
            value={draft.period}
            change={(period) => setDraft({ ...draft, period })}
          />
          <label className="mt-5 block font-semibold">
            Group allocation by
            <select
              className="mt-2 w-full"
              value={draft.group}
              onChange={(e) => setDraft({ ...draft, group: e.target.value })}
            >
              {groups.map((g) => (
                <option key={g}>{g}</option>
              ))}
            </select>
          </label>
          <h2 className="mt-6 border-t border-rule pt-5">Dashboard widgets</h2>
          <p className="mb-3 text-sm text-secondary">
            Drag or use the arrows to reorder.
          </p>
          {draft.widgets.map((w, i) => (
            <div
              className="widget-row"
              draggable
              key={w.name}
              onDragStart={() => {
                drag.current = i;
              }}
              onDragEnd={() => {
                drag.current = -1;
              }}
              onDragOver={(e) => e.preventDefault()}
              onDrop={(e) => {
                e.preventDefault();
                move(drag.current, i);
              }}
            >
              <GripVertical size={17} className="cursor-grab text-muted" />
              <span className="flex-1">{w.name}</span>
              <button
                aria-label={"Move up " + w.name}
                disabled={!i}
                onClick={() => move(i, i - 1)}
              >
                <ChevronUp size={16} />
              </button>
              <button
                aria-label={"Move down " + w.name}
                disabled={i === names.length - 1}
                onClick={() => move(i, i + 1)}
              >
                <ChevronDown size={16} />
              </button>
              <Toggle
                label={w.name}
                checked={w.visible}
                change={() =>
                  setDraft({
                    ...draft,
                    widgets: draft.widgets.map((item) =>
                      item === w ? { ...item, visible: !item.visible } : item,
                    ),
                  })
                }
              />
            </div>
          ))}
          {error && <p role="alert">{error}</p>}
        </div>
        <footer className="sticky bottom-0 flex items-center justify-between border-t border-rule bg-surface p-5">
          <button
            className="text-sm underline"
            onClick={() => setDraft(defaultLayout)}
          >
            Reset to default
          </button>
          <button
            disabled={!draft.widgets.some((w) => w.visible)}
            className="button-primary"
            onClick={() => {
              try {
                save(draft);
              } catch {
                setError("Could not save layout. Check browser storage.");
              }
            }}
          >
            Save layout
          </button>
        </footer>
      </div>
    </dialog>
  );
}
