"use client";

import { useEffect, useState } from "react";
import DecimalLight from "decimal.js-light";
import {
  ArrowRight,
  Plus,
  SlidersHorizontal,
} from "lucide-react";
import WorkspaceShell, { type Page } from "./workspace-shell";
import { useWorkspacePortfolio } from "./workspace-portfolio";
import WealthSummary from "./wealth-summary";
import MarketQuotes from "./market-quotes";
import Holdings, { type HoldingsData } from "./holdings";
import {
  Allocation,
  Capital,
  type Activity,
  type Asset,
} from "./dashboard-charts";
import Customize, { readLayout } from "./customize";
import Settings from "./settings";
import { useAmounts, usePreferences } from "./preferences";

type Cash = {
  account_id: string;
  account_name: string;
  currency: string;
  amount: string;
};
type Data = {
  holdings: HoldingsData;
  assets: Asset[];
  activity: Activity[];
  cash: Cash[];
};

async function api<T>(path: string) {
  const response = await fetch("/api/backend/portfolios/" + path, {
    cache: "no-store",
  });
  if (!response.ok)
    throw new Error(
      "Could not load " + path.split("/").pop() + " (" + response.status + ").",
    );
  return response.json() as Promise<T>;
}

function ActivityList({
  items,
  recent = false,
}: {
  items: Activity[];
  recent?: boolean;
}) {
  const money = useAmounts();
  const { hidden } = usePreferences();
  const [query, setQuery] = useState("");
  const rows = recent
    ? items.slice(0, 5)
    : items.filter((t) =>
        [t.symbol, t.account, t.date, t.kind.replaceAll("_", " ")]
          .join(" ")
          .toLowerCase()
          .includes(query.trim().toLowerCase()),
      );
  return (
    <section className="panel">
      <div className="panel-head mb-4">
        <h2>{recent ? "Recent activity" : "Ledger activity"}</h2>
        {recent ? (
          <a className="more" href="/transactions">
            View all <ArrowRight size={16} />
          </a>
        ) : (
          <input
            type="search"
            aria-label="Search transactions"
            placeholder="Search transactions"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        )}
      </div>
      {!rows.length ? (
        <p className="empty">No matching transactions.</p>
      ) : (
        <div className="table-scroll">
          <table className="data-table">
            <thead>
              <tr>
                <th>Date</th>
                <th>Type</th>
                <th>Asset</th>
                <th>Account</th>
                <th className="text-right">Quantity</th>
                <th className="text-right">Amount</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((t) => (
                <tr key={t.id}>
                  <td>{t.date}</td>
                  <td className="capitalize">
                    {t.kind.replaceAll("_", " ")}
                    {t.reversed && " (reversed)"}
                  </td>
                  <td>{t.symbol || "—"}</td>
                  <td>{t.account}</td>
                  <td className="text-right">
                    {hidden ? "••••" : t.quantity || "—"}
                  </td>
                  <td className="text-right">
                    {t.amount
                      ? money(t.amount, t.currency === "VND" ? 0 : 2) +
                        " " +
                        t.currency
                      : "—"}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

const marks: Record<string, string> = {
  BTC: "#f48b0a",
  BNB: "#dca30a",
  SPY: "#6982e9",
  FUEVFVND: "#ac373c",
  TCBF: "#4b64bb",
  VCBFFIF: "#8356bb",
};

const Decimal = DecimalLight.clone({ precision: 50 });

function combinedCost(a: string | null, b: string | null) {
  return a == null || b == null ? null : new Decimal(a).plus(b).toFixed();
}

// Rank each asset once, even if it is held in several accounts.
function byAsset(positions: HoldingsData["positions"]) {
  type Balance = Pick<
    HoldingsData["positions"][number],
    "asset_id" | "symbol" | "quantity" | "cost_basis" | "cost_basis_vnd"
  >;
  const balances = new Map<string, Balance>();
  for (const p of positions) {
    const previous = balances.get(p.asset_id);
    balances.set(
      p.asset_id,
      previous
        ? {
            asset_id: p.asset_id,
            symbol: p.symbol,
            quantity: new Decimal(previous.quantity).plus(p.quantity).toFixed(),
            cost_basis: combinedCost(previous.cost_basis, p.cost_basis),
            cost_basis_vnd: combinedCost(
              previous.cost_basis_vnd,
              p.cost_basis_vnd,
            ),
          }
        : p,
    );
  }
  return [...balances.values()];
}

function TopHoldings({
  data,
  currency,
}: {
  data: HoldingsData;
  currency: string;
}) {
  const money = useAmounts();
  const { hidden } = usePreferences();
  const usd = currency === "USD";
  const total = usd ? data.total_usd : data.total_vnd;
  const costs = byAsset(data.positions).map((p) => ({
    ...p,
    cost: usd ? p.cost_basis : p.cost_basis_vnd,
  }));
  const rows = costs
    .sort((a, b) => new Decimal(b.cost ?? -1).cmp(a.cost ?? -1))
    .slice(0, 3);
  return (
    <section className="panel">
      <div className="panel-head mb-4">
        <h2>{total == null ? "Holdings preview" : "Top holdings"}</h2>
        <a href="/holdings" className="more">
          View all {costs.length} <ArrowRight size={16} />
        </a>
      </div>
      <div className="table-scroll">
        <table className="data-table top-holdings">
          <thead>
            <tr>
              <th>Asset</th>
              <th className="text-right">Quantity</th>
              {currency !== "USD" && <th className="text-right">Cost (VND)</th>}
              {currency !== "VND" && <th className="text-right">Cost (USD)</th>}
              <th className="text-right">Weight</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((p) => (
              <tr key={p.asset_id}>
                <td>
                  <div className="flex items-center gap-3 font-semibold">
                    <span
                      className="symbol"
                      style={{ background: marks[p.symbol] || "#06725a" }}
                    >
                      {p.symbol === "BTC" ? "₿" : p.symbol.slice(0, 2)}
                    </span>
                    {p.symbol}
                  </div>
                </td>
                <td data-label="Quantity" className="text-right">
                  {hidden
                    ? "••••"
                    : money(p.quantity, p.quantity.split(".")[1]?.length || 0)}
                </td>
                {currency !== "USD" && (
                  <td data-label="Cost (VND)" className="text-right">
                    {money(p.cost_basis_vnd, 0)}
                  </td>
                )}
                {currency !== "VND" && (
                  <td data-label="Cost (USD)" className="text-right">
                    {money(p.cost_basis)}
                  </td>
                )}
                <td data-label="Weight" className="text-right">
                  {total && p.cost && new Decimal(total).gt(0)
                    ? money(
                        new Decimal(p.cost).div(total).times(100).toFixed(1),
                        1,
                      ) + "%"
                    : "—"}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}

function Portfolio({
  page,
  id,
  name,
}: {
  page: Page;
  id: string;
  name: string;
}) {
  const key = "vestora.layout." + id;
  const [layout, setLayout] = useState(() => readLayout(key));
  const [open, setOpen] = useState(false);
  const [data, setData] = useState<Data>();
  const [error, setError] = useState("");
  const [reload, setReload] = useState(0);
  const money = useAmounts();
  const refresh = () => setReload((value) => value + 1);
  const dashboard = page === "Dashboard";
  useEffect(() => {
    if (page !== "Holdings" && page !== "Dashboard") return;
    const timer = window.setInterval(() => {
      if (!document.hidden) setReload(value => value + 1);
    }, 60_000);
    return () => window.clearInterval(timer);
  }, [page]);
  useEffect(() => {
    let active = true;
    setError("");
    Promise.all([
      api<HoldingsData>(id + "/holdings"),
      api<Asset[]>(id + "/assets"),
      dashboard || page === "Transactions"
        ? api<Activity[]>(id + "/transactions")
        : [],
      dashboard || page === "Holdings" ? api<Cash[]>(id + "/cash-balances") : [],
    ])
      .then(([holdings, assets, activity, cash]) => {
        if (active) setData({ holdings, assets, activity, cash });
      })
      .catch((reason) => {
        if (active) setError(reason.message);
      });
    return () => {
      active = false;
    };
  }, [id, reload, page, dashboard]);

  const allocation = data && (
    <Allocation
      positions={data.holdings.positions}
      assets={data.assets}
      group={layout.group}
      change={(group) => setLayout({ ...layout, group })}
      usd={layout.currency === "USD"}
    />
  );
  const visible = layout.widgets.filter((w) => w.visible);
  return (
    <>
      <header className="page-head">
        <h1>{page}</h1>
        {dashboard && (
          <div className="flex gap-2">
            <button className="button-secondary" onClick={() => setOpen(true)}>
              <SlidersHorizontal size={17} />
              Customize
            </button>
            <a className="button-primary" href="/holdings#positions">
              <Plus size={18} />
              Add prices
            </a>
          </div>
        )}
      </header>
      {open && (
        <Customize
          name={name}
          layout={layout}
          close={() => setOpen(false)}
          save={(next) => {
            localStorage.setItem(key, JSON.stringify(next));
            setLayout(next);
            setOpen(false);
          }}
        />
      )}
      {error ? (
        <p className="panel" role="alert">
          {error}{" "}
          <button className="more" onClick={refresh}>
            Retry
          </button>
        </p>
      ) : !data ? (
        <div
          className="panel h-48 animate-pulse"
          aria-label="Loading portfolio"
        />
      ) : page === "Transactions" ? (
        <ActivityList items={data.activity} />
      ) : page === "Allocation" ? (
        allocation
      ) : page === "Holdings" ? (
        <>
          <Holdings
            data={data.holdings}
            portfolioId={id}
            assets={data.assets}
            refresh={refresh}
          />
          <section className="panel mt-5">
            <h2>Cash balances</h2>
            {!data.cash.length && (
              <p className="empty">No cash movements posted.</p>
            )}
            {data.cash.map((c) => (
              <div className="setting" key={c.account_id + c.currency}>
                {c.account_name}
                <b>
                  {money(c.amount, c.currency === "VND" ? 0 : 2)} {c.currency}
                </b>
              </div>
            ))}
          </section>
        </>
      ) : (
        <>
          {!data.holdings.positions.length && (
            <section className="panel mb-5">
              <h2>No open holdings</h2>
              <a href="/imports" className="more">
                Import a workbook →
              </a>
            </section>
          )}
          <div className="dashboard-grid">
            {visible.map((w) => {
              switch (w.name) {
                case "Wealth summary":
                  return (
                    <WealthSummary
                      cash={data.cash}
                      key={w.name}
                      data={data.holdings}
                      currency={layout.currency}
                    />
                  );
                case "Invested capital":
                  return (
                    <Capital
                      key={w.name}
                      activity={data.activity}
                      period={layout.period}
                      change={(period) => setLayout({ ...layout, period })}
                      usd={layout.currency === "USD"}
                    />
                  );
                case "Cost allocation":
                  return (
                    <div className="allocation-wrap" key={w.name}>
                      {allocation}
                    </div>
                  );
                case "Top holdings":
                  return (
                    data.holdings.positions.length > 0 && (
                      <TopHoldings
                        key={w.name}
                        data={data.holdings}
                        currency={layout.currency}
                      />
                    )
                  );
                case "Recent activity":
                  return (
                    <ActivityList key={w.name} items={data.activity} recent />
                  );
              }
            })}
          </div>
        </>
      )}
    </>
  );
}

export default function PortfolioOverview({
  page,
  authenticated,
}: {
  page: Page;
  authenticated: boolean;
}) {
  const workspace = useWorkspacePortfolio();
  const portfolio = workspace.portfolios.find(
    (p) => p.id === workspace.selectedPortfolioId,
  );
  return (
    <WorkspaceShell activePage={page} authenticated={authenticated}>
      {!authenticated ? (
        <p className="panel">Sign in to view your portfolio.</p>
      ) : page === "Settings" ? (
        <Settings />
      ) : workspace.loadingPortfolios ? (
        <p role="status">Loading portfolios…</p>
      ) : workspace.portfolioError ? (
        <p role="alert">{workspace.portfolioError}</p>
      ) : portfolio && page === "Market data" ? (
        <>
          <header className="page-head"><h1>Market data</h1></header>
          <MarketQuotes key={portfolio.id} id={portfolio.id} />
        </>
      ) : portfolio ? (
        <Portfolio
          key={portfolio.id}
          page={page}
          id={portfolio.id}
          name={portfolio.name}
        />
      ) : (
        <section className="panel">
          <h2>Choose a portfolio from the sidebar</h2>
          <button
            onClick={workspace.openPortfolioForm}
            className="button-primary mt-4"
          >
            Create portfolio
          </button>
        </section>
      )}
    </WorkspaceShell>
  );
}
