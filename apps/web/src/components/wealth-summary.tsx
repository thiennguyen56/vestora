import DecimalLight from "decimal.js-light";
import { useAmounts } from "./preferences";
import type { HoldingsData } from "./holdings";

const Decimal = DecimalLight.clone({ precision: 50 });
type Cash = { currency: string; amount: string };

export default function WealthSummary({
  data,
  currency,
  cash,
}: {
  data: HoldingsData;
  currency: string;
  cash: Cash[];
}) {
  const money = useAmounts();
  const currencies = currency === "Both" ? ["VND", "USD"] : [currency];
  const balances = new Map<string, InstanceType<typeof Decimal>>();
  for (const balance of cash) {
    const previous = balances.get(balance.currency) ?? new Decimal(0);
    balances.set(balance.currency, previous.plus(balance.amount));
  }

  return (
    <section className="panel wealth-summary" aria-label="Portfolio summary">
      {currencies.map((unit) => {
        const vnd = unit === "VND";
        const digits = vnd ? 0 : 2;
        const market = vnd ? data.market_vnd : data.market_usd;
        const basis = vnd ? data.total_vnd : data.total_usd;
        const gain =
          market != null && basis != null
            ? new Decimal(market).minus(basis)
            : null;
        const percent =
          gain && basis != null && new Decimal(basis).gt(0)
            ? gain.times(100).div(basis).toFixed(2)
            : null;
        const review = data.positions.filter(
          (p) =>
            (vnd ? p.market_vnd : p.market_usd) == null ||
            (vnd ? p.cost_basis_vnd : p.cost_basis) == null,
        );
        const priced = data.positions.filter(
          (p) => (vnd ? p.market_vnd : p.market_usd) != null,
        );
        const subtotal = priced.reduce(
          (sum, p) => sum.plus((vnd ? p.market_vnd : p.market_usd)!),
          new Decimal(0),
        );
        return (
          <div key={unit} className="wealth-unit">
            <dl className="wealth-metrics">
              <div>
                <dt>Holdings market value</dt>
                <dd>
                  {money(market, digits)} <small>{unit}</small>
                </dd>
              </div>
              <div>
                <dt>Remaining cost basis</dt>
                <dd>
                  {money(basis, digits)} <small>{unit}</small>
                </dd>
              </div>
              <div>
                <dt>Unrealized P&amp;L</dt>
                <dd>
                  {money(gain?.toFixed() ?? null, digits)} <small>{unit}</small>
                </dd>
                {percent !== null && <span>{money(percent)}%</span>}
              </div>
            </dl>
            <p className="wealth-coverage">
              {priced.length} of {data.positions.length} positions priced in{" "}
              {unit}
              {priced.length > 0 && market == null && (
                <>
                  {" "}
                  · Priced subtotal {money(subtotal.toFixed(), digits)} {unit}
                </>
              )}
            </p>
            {review.length > 0 && (
              <details className="wealth-review">
                <summary>
                  Review {review.length} incomplete{" "}
                  {review.length === 1 ? "position" : "positions"}
                </summary>
                <ul>
                  {review.map((p) => {
                    const missing = [];
                    if ((vnd ? p.market_vnd : p.market_usd) == null)
                      missing.push("valuation");
                    if ((vnd ? p.cost_basis_vnd : p.cost_basis) == null)
                      missing.push("cost basis");
                    return (
                      <li key={p.account_id + p.asset_id}>
                        <a
                          href={`/holdings#position-${p.account_id}-${p.asset_id}`}
                        >
                          {p.symbol} · {p.account_name}
                        </a>{" "}
                        · {unit} {missing.join(" and ")} unavailable
                      </li>
                    );
                  })}
                </ul>
              </details>
            )}
          </div>
        );
      })}
      <div className="wealth-cash">
        <span>Ledger cash</span>
        {balances.size ? (
          Array.from(balances, ([unit, value]) => (
            <b key={unit}>
              {money(value.toFixed(), unit === "VND" ? 0 : 2)} {unit}
            </b>
          ))
        ) : (
          <span>No cash balance</span>
        )}
      </div>
    </section>
  );
}
