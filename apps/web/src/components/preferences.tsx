"use client";

import {
  createContext,
  useContext,
  useEffect,
  useState,
  type ReactNode,
} from "react";

export const defaults = {
  theme: "Light",
  density: "Comfortable",
  locale: "en-US",
  zone: "Asia/Ho_Chi_Minh",
  private: false,
};
type Preferences = typeof defaults;

const PreferencesContext = createContext({
  name: "",
  hidden: false,
  settings: defaults,
  setHidden: (_: boolean) => {},
  save: (_: Preferences) => {},
});

export function PreferencesProvider({
  userId,
  name,
  children,
}: {
  userId: string;
  name: string;
  children: ReactNode;
}) {
  const key = "vestora.display." + userId;
  const [settings, setSettings] = useState(defaults);
  const [hidden, setHidden] = useState(true);

  useEffect(() => {
    try {
      const saved = {
        ...defaults,
        ...JSON.parse(localStorage.getItem(key) || "{}"),
      };
      setSettings(saved);
      setHidden(saved.private);
    } catch {
      setHidden(true);
    }
  }, [key]);

  useEffect(() => {
    const system = matchMedia("(prefers-color-scheme: dark)");
    function apply() {
      document.documentElement.classList.toggle(
        "dark-ui",
        settings.theme === "Dark" ||
          (settings.theme === "System" && system.matches),
      );
      document.documentElement.classList.toggle(
        "compact",
        settings.density === "Compact",
      );
    }
    apply();
    system.addEventListener("change", apply);
    return () => system.removeEventListener("change", apply);
  }, [settings]);

  function save(next: Preferences) {
    localStorage.setItem(key, JSON.stringify(next));
    setSettings(next);
    setHidden(next.private);
  }

  return (
    <PreferencesContext.Provider
      value={{ name, hidden, setHidden, settings, save }}
    >
      {children}
    </PreferencesContext.Provider>
  );
}

export function usePreferences() {
  return useContext(PreferencesContext);
}

export function useAmounts() {
  const { hidden, settings } = usePreferences();
  return (value: string | null, digits = 2) => {
    if (hidden) return "••••";
    if (value == null) return "—";
    const formatter = new Intl.NumberFormat(settings.locale, {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    });
    return (formatter.format as (v: string | number) => string)(value);
  };
}

export function Options({
  items,
  value,
  change,
  label,
}: {
  items: string[];
  value: string;
  change: (item: string) => void;
  label: string;
}) {
  return (
    <div role="group" aria-label={label} className="segments">
      {items.map((item) => (
        <button
          key={item}
          aria-pressed={item === value}
          onClick={() => change(item)}
        >
          {item}
        </button>
      ))}
    </div>
  );
}

export function Toggle({
  label,
  checked,
  change,
}: {
  label: string;
  checked: boolean;
  change: () => void;
}) {
  return (
    <button
      role="switch"
      aria-label={label}
      aria-checked={checked}
      className="toggle"
      onClick={change}
    >
      <span />
    </button>
  );
}
