import { useState } from "react";
import { Globe, Sun } from "lucide-react";
import { Options, Toggle, usePreferences } from "./preferences";
import { useWorkspacePortfolio } from "./workspace-portfolio";

const tabs = [
  "General",
  "Portfolio",
  "Market data",
  "Exchange rates",
  "Security",
];

export default function Settings() {
  const { settings, save, name } = usePreferences();
  const {
    portfolios,
    selectedPortfolioId,
    selectPortfolio,
    openPortfolioForm,
  } = useWorkspacePortfolio();
  const [changes, setDraft] = useState<typeof settings>();
  const draft = changes ?? settings;
  const [tab, setTab] = useState("General");
  const [message, setMessage] = useState("");
  function update(changes: Partial<typeof settings>) {
    setDraft({ ...draft, ...changes });
    setMessage("");
  }
  function submit() {
    try {
      save(draft);
      setMessage("Saved in this browser.");
    } catch {
      setMessage("Browser storage unavailable. Changes were not saved.");
    }
  }

  return (
    <div className="settings">
      <h1>Settings</h1>
      <p className="mt-2 text-secondary">
        Manage display preferences for this browser and review your portfolio
        settings.
      </p>
      <nav className="tabs" aria-label="Settings sections">
        {tabs.map((item) => (
          <button
            key={item}
            aria-pressed={tab === item}
            onClick={() => setTab(item)}
          >
            {item}
          </button>
        ))}
      </nav>
      {tab === "General" ? (
        <>
          <section className="panel">
            <h2>
              <Globe />
              Regional preferences
            </h2>
            <div className="setting">
              Language <span>English</span>
            </div>
            <label className="setting">
              Time zone
              <select
                value={draft.zone}
                onChange={(e) => update({ zone: e.target.value })}
              >
                <option value="Asia/Ho_Chi_Minh">
                  Ho Chi Minh City (UTC+7)
                </option>
                <option value="UTC">UTC</option>
                <option value="Asia/Singapore">Singapore</option>
                <option value="America/New_York">New York</option>
                <option value="Europe/London">London</option>
              </select>
            </label>
            <label className="setting">
              Number format
              <select
                value={draft.locale}
                onChange={(e) => update({ locale: e.target.value })}
              >
                <option value="en-US">1,234,567.89</option>
                <option value="vi-VN">1.234.567,89</option>
              </select>
            </label>
          </section>
          <section className="panel">
            <h2>
              <Sun />
              Appearance
            </h2>
            <div className="setting">
              Theme{" "}
              <Options
                label="Theme"
                items={["Light", "Dark", "System"]}
                value={draft.theme}
                change={(theme) => update({ theme })}
              />
            </div>
            <div className="setting">
              Table density{" "}
              <Options
                label="Density"
                items={["Comfortable", "Compact"]}
                value={draft.density}
                change={(density) => update({ density })}
              />
            </div>
            <div className="setting">
              Hide balances on startup{" "}
              <Toggle
                label="Hide balances on startup"
                checked={draft.private}
                change={() => update({ private: !draft.private })}
              />
            </div>
          </section>
          <div className="flex flex-wrap items-center justify-end gap-3">
            <span role="status" className="text-sm">
              {message}
            </span>
            <button
              className="button-secondary"
              onClick={() => {
                setDraft(settings);
                setMessage("");
              }}
            >
              Cancel
            </button>
            <button className="button-primary" onClick={submit}>
              Save changes
            </button>
          </div>
        </>
      ) : (
        <section className="panel space-y-4">
          <h2>{tab}</h2>
          {tab === "Portfolio" && (
            <>
              <label className="setting">
                Current portfolio
                <select
                  value={selectedPortfolioId}
                  onChange={(e) => selectPortfolio(e.target.value)}
                >
                  <option value="" disabled>
                    Choose portfolio
                  </option>
                  {portfolios.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name} · {p.reporting_currency}
                    </option>
                  ))}
                </select>
              </label>
              <button className="button-secondary" onClick={openPortfolioForm}>
                Create portfolio
              </button>
            </>
          )}
          {tab === "Market data" && (
            <>
              <p>
                BTC and BNB use automatic quotes when available. Manual prices take priority on the same date.
              </p>
              <a href="/market-data" className="button-secondary">
                Manage prices
              </a>
            </>
          )}
          {tab === "Exchange rates" && (
            <>
              <p>
                Portfolio reporting uses USD. Each posted trade retains its
                recorded conversion. Display currency changes only the
                dashboard.
              </p>
              <a href="/imports" className="button-secondary">
                Review workbook rates
              </a>
            </>
          )}
          {tab === "Security" && (
            <>
              <p>Signed in as {name} via Auth0.</p>
              <a href="/auth/logout" className="button-secondary">
                Sign out
              </a>
            </>
          )}
        </section>
      )}
    </div>
  );
}
