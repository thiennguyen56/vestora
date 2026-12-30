import { useAmounts, usePreferences } from "./preferences";
import { useEffect, useState, type FormEvent } from "react";

export type Position = {
  account_id: string;
  account_name: string;
  asset_id: string;
  symbol: string;
  quantity: string;
  cost_basis: string | null;
  cost_basis_vnd: string | null;
  market_vnd: string | null;
  market_usd: string | null;
  observed_on: string | null;
  price_source: string | null;
  price: string | null;
  vnd_per_usd: string | null;
};

export type HoldingsData = {
  positions: Position[];
  total_vnd: string | null;
  total_usd: string | null;
  market_vnd: string | null;
  market_usd: string | null;
  pending_tcbf: {
    quantity: string;
    cost_vnd: string;
    combined_vnd: string | null;
  } | null;
};

type Props = {
  data: HoldingsData;
  portfolioId: string;
  assets: { id: string; name: string; quote_currency: string }[];
  refresh: () => void;
};

export default function Holdings({
  data,
  portfolioId,
  assets,
  refresh,
}: Props) {
  const money = useAmounts();
  const { hidden } = usePreferences();
  const [editing, setEditing] = useState<Position | null>(null);
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const currency = assets.find(
    (a) => a.id === editing?.asset_id,
  )?.quote_currency;
  const pending = data.pending_tcbf;
  useEffect(() => {
    const anchor = window.location.hash.slice(1);
    if (anchor.startsWith("position-")) document.getElementById(anchor)?.scrollIntoView({block: "center"});
  }, [portfolioId]);

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!editing || saving) return;
    const fields = Object.fromEntries(new FormData(event.currentTarget));
    setSaving(true);
    setError("");
    try {
      const result = await fetch(
        `/api/backend/portfolios/${portfolioId}/assets/${editing.asset_id}/prices`,
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ ...fields, quote_currency: currency }),
        },
      );
      if (!result.ok) {
        setError(
          result.status === 400
            ? "Use positive values and a date between the last trade and today."
            : "Could not save this price. Please try again.",
        );
        return;
      }
      setEditing(null);
      refresh();
    } catch {
      setError("Could not reach Vestora. Please try again.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <section id="positions" className="surface-card mt-5 overflow-hidden">
      <div className="px-5 py-5 sm:px-6">
        <h2 className="text-lg font-semibold">Open positions</h2>
        <p className="mt-1 text-xs leading-5 text-secondary">
          Original VND costs include fees. Historical USD uses each trade’s
          recorded FX. Market values use your latest dated prices.
        </p>
      </div>
      {data.positions.length === 0 ? (
        <p className="px-6 pb-5 text-sm text-secondary">
          No posted holdings yet.
        </p>
      ) : (
        <div className="table-scroll">
          <table className="data-table holding-values tabular">
            <thead>
              <tr>
                <th>Asset / Account</th>
                <th className="text-right">Quantity</th>
                <th className="text-right">Cost basis</th>
                <th className="text-right">Unit price</th>
                <th className="text-right">Market value</th>
              </tr>
            </thead>
            <tbody>
              {data.positions.map((p) => {
                const asset = assets.find((a) => a.id === p.asset_id);
                const quote = asset?.quote_currency;
                const fractional =
                  p.price?.split(".")[1]?.replace(/0+$/, "").length ?? 0;
                const digits = Math.max(
                  quote === "USD" ? 2 : 0,
                  Math.min(8, fractional),
                );
                return (
                  <tr id={`position-${p.account_id}-${p.asset_id}`} key={p.account_id + p.asset_id}>
                    <td>
                      <strong title={asset?.name}>{p.symbol}</strong>
                      <small className="block text-secondary">
                        {p.account_name}
                      </small>
                    </td>
                    <td data-label="Quantity" className="text-right">
                      {money(p.quantity, p.quantity.split(".")[1]?.length ?? 0)}
                    </td>
                    <td
                      data-label="Cost basis"
                      className="text-right"
                      title={
                        hidden ? undefined : (p.cost_basis_vnd ?? undefined)
                      }
                    >
                      {money(p.cost_basis_vnd, 0)} VND
                      <small className="block text-secondary">
                        {money(p.cost_basis)} USD
                      </small>
                    </td>
                    <td data-label="Unit price" className="text-right">
                      {p.price && (
                        <>
                          <div>
                            {money(p.price, digits)} {quote}
                          </div>
                          <small className="block text-secondary">
                            {p.observed_on}
                          </small>
                          <small className="block text-secondary">
                            {p.price_source}
                          </small>
                        </>
                      )}
                      {quote === "USD" || quote === "VND" ? (
                        <button
                          disabled={saving}
                          className="text-xs font-medium text-forest underline underline-offset-4"
                          onClick={() => {
                            setEditing(p);
                            setError("");
                          }}
                        >
                          {p.price ? "Review price" : "Add price"}
                        </button>
                      ) : (
                        "—"
                      )}
                    </td>
                    <td data-label="Market value" className="text-right">
                      <strong>{money(p.market_vnd, 0)} VND</strong>
                      <small className="block text-secondary">
                        {money(p.market_usd)} USD
                      </small>
                    </td>
                  </tr>
                );
              })}
            </tbody>
            <tfoot className="border-t border-rule bg-canvas font-semibold">
              <tr>
                <td colSpan={2}>Posted holdings</td>
                <td data-label="Cost basis" className="text-right">
                  {money(data.total_vnd, 0)} VND
                  <small className="block text-secondary">
                    {money(data.total_usd)} USD
                  </small>
                </td>
                <td aria-hidden="true"></td>
                <td data-label="Market value" className="text-right">
                  {money(data.market_vnd, 0)} VND
                  <small className="block text-secondary">
                    {money(data.market_usd)} USD
                  </small>
                </td>
              </tr>
            </tfoot>
          </table>
        </div>
      )}
      {data.positions.length > 0 &&
        (data.market_vnd == null || data.market_usd == null) && (
          <p className="px-6 py-3 text-xs text-secondary">
            A market total appears when every position has a price and any
            required exchange rate. Missing values are shown as a dash.
          </p>
        )}
      {data.total_usd == null && (
        <p className="px-6 py-3 text-xs text-secondary">
          USD total unavailable. A dash in the USD cost column means the
          historical exchange rate is unknown.
        </p>
      )}
      {data.total_vnd == null && (
        <p className="px-6 py-3 text-xs text-secondary">
          VND total unavailable because some positions lack a complete VND cost
          history.
        </p>
      )}
      {pending && (
        <div className="border-t border-rule bg-[#fffbf0] px-6 py-4 text-sm">
          <strong>TCBF · Pending ledger entry</strong>
          <p className="mt-1 text-secondary">
            Excel lists {hidden ? "••••" : pending.quantity} units costing{" "}
            {money(pending.cost_vnd, 0)} VND without a purchase date. This
            holding is excluded from posted totals.
          </p>
          {pending.combined_vnd && (
            <p className="mt-2 font-semibold tabular">
              Including TCBF · {money(pending.combined_vnd, 0)} VND
            </p>
          )}
        </div>
      )}
      {editing && (
        <form
          ref={(form) => {
            if (form && !form.contains(document.activeElement))
              form.scrollIntoView({ block: "nearest" });
          }}
          key={editing.asset_id}
          onSubmit={save}
          className="space-y-3 border-t border-rule p-5 text-sm"
        >
          <h3 className="font-semibold">
            {editing.symbol} · Manual price for all accounts
          </h3>
          {!hidden && editing.price && (
            <p className="break-words text-xs text-secondary">
              {editing.observed_on} · {editing.price} {currency} per unit ·{" "}
              {editing.price_source}{" "}
              {editing.vnd_per_usd && `· ${editing.vnd_per_usd} VND per USD`}
            </p>
          )}
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4 [&_input]:mt-1 [&_input]:block [&_input]:w-full [&_input]:rounded-lg [&_input]:border [&_input]:border-rule [&_input]:p-2">
            <label>
              Price date
              <input
                required
                name="observed_on"
                type="date"
                min={editing.observed_on ?? undefined}
              />
            </label>
            <label>
              Unit price ({currency})
              <input required name="price" inputMode="decimal" />
            </label>
            {currency === "VND" && (
              <label>
                VND per USD
                <input required name="vnd_per_usd" inputMode="decimal" />
              </label>
            )}
            <label>
              Price and FX source
              <input required name="source" maxLength={200} />
            </label>
          </div>
          {error && (
            <p role="alert" className="text-red-800">
              {error}
            </p>
          )}
          <div className="flex gap-2">
            <button className="button-primary" disabled={saving}>
              Save price
            </button>
            <button
              type="button"
              disabled={saving}
              className="button-secondary"
              onClick={() => setEditing(null)}
            >
              Cancel
            </button>
          </div>
        </form>
      )}
    </section>
  );
}
