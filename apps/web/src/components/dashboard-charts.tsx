import DecimalLight from "decimal.js-light";
import {
  Area,
  AreaChart,
  CartesianGrid,
  Pie,
  PieChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { groups, periods } from "./customize";
import { Options, useAmounts, usePreferences } from "./preferences";
import type { Position } from "./holdings";

export type Activity = {
  id: string;
  date: string;
  kind: string;
  account: string;
  symbol: string | null;
  quantity: string | null;
  amount: string | null;
  currency: string | null;
  cost_usd: string | null;
  cost_vnd: string | null;
  reversed: boolean;
};
export type Asset = {
  id: string;
  asset_type: string;
  name: string;
  quote_currency: string;
};
const Decimal = DecimalLight.clone({ precision: 50 });
const colors = [
  "#006b49",
  "#72d8aa",
  "#819bff",
  "#f9b930",
  "#ca7796",
  "#61798b",
];
const workbookClasses: Record<string, string> = {
  FUEVFVND: "VN ETFs",
  E1VFVN30: "VN ETFs",
  SPY: "US ETF",
  TCBF: "Bond funds",
  VCBFFIF: "Bond funds",
};

export function Allocation({
  positions,
  assets,
  group,
  change,
  usd,
}: {
  positions: Position[];
  assets: Asset[];
  group: string;
  change: (group: string) => void;
  usd: boolean;
}) {
  const sums = new Map<string, DecimalLight>();
  const { hidden } = usePreferences();
  let complete = true;
  for (const p of positions) {
    const type = assets.find((a) => a.id === p.asset_id)?.asset_type || "Other";
    const category =
      workbookClasses[p.symbol] || type[0].toUpperCase() + type.slice(1);
    const key =
      group === "Account"
        ? p.account_name
        : group === "Asset"
          ? p.symbol
          : category;
    const amount = usd ? p.cost_basis : p.cost_basis_vnd;
    if (amount == null) {
      complete = false;
      break;
    }
    sums.set(key, (sums.get(key) || new Decimal(0)).plus(amount));
  }
  const total = [...sums.values()].reduce((a, b) => a.plus(b), new Decimal(0));
  const slices = total.gt(0)
    ? [...sums]
        .sort((a, b) => b[1].cmp(a[1]))
        .map(([name, value], i) => ({
          name,
          value: value.div(total).times(100).toNumber(),
          fill: colors[i % colors.length],
        }))
    : [];

  return (
    <section className="panel allocation">
      <div className="panel-head">
        <h2>Cost allocation</h2>
        <select
          aria-label="Group allocation by"
          value={group}
          onChange={(e) => change(e.target.value)}
        >
          {groups.map((g) => (
            <option key={g}>{g}</option>
          ))}
        </select>
      </div>
      {!complete || !slices.length ? (
        <p className="empty">
          Allocation requires a complete {usd ? "USD" : "VND"} cost basis.
        </p>
      ) : (
        <div className="allocation-body">
          <div className="relative size-[174px] shrink-0">
            <PieChart width={174} height={174}>
              <Pie
                data={slices}
                dataKey="value"
                innerRadius={54}
                outerRadius={82}
                startAngle={90}
                endAngle={-270}
                paddingAngle={1}
                isAnimationActive={false}
              />
            </PieChart>
            <div className="donut-label">
              <b className="text-3xl">
                {new Set(positions.map((p) => p.asset_id)).size}
              </b>
              assets
            </div>
          </div>
          <div className="legend">
            {slices.map((slice) => (
              <div key={slice.name} className="min-w-0">
                <span style={{ background: slice.fill }} />
                <div className="min-w-0 break-words">
                  {slice.name}
                  <b className="block">
                    {hidden ? "••••" : slice.value.toFixed(1) + "%"}
                  </b>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}
    </section>
  );
}

function cutoff(period: string, zone: string) {
  const today = new Intl.DateTimeFormat("sv-SE", { timeZone: zone }).format(
    new Date(),
  );
  if (period === "All") return "";
  if (period === "YTD") return today.slice(0, 4) + "-01-01";
  const date = new Date(today);
  const day = date.getUTCDate();
  date.setUTCMonth(date.getUTCMonth() - parseInt(period), 1);
  const end = new Date(
    Date.UTC(date.getUTCFullYear(), date.getUTCMonth() + 1, 0),
  );
  date.setUTCDate(Math.min(day, end.getUTCDate()));
  return date.toISOString().slice(0, 10);
}

export function Capital({
  activity,
  period,
  change,
  usd,
}: {
  activity: Activity[];
  period: string;
  change: (period: string) => void;
  usd: boolean;
}) {
  const { settings, hidden } = usePreferences();
  const money = useAmounts();
  const start = cutoff(period, settings.zone);
  const currency = usd ? "USD" : "VND";
  const daily = new Map<string, string>();
  let sum = new Decimal(0);
  let missing = false;
  for (const t of [...activity].reverse()) {
    if (t.reversed || !["buy", "opening_balance"].includes(t.kind)) continue;
    const amount = usd ? t.cost_usd : t.cost_vnd;
    if (amount == null) {
      missing = true;
      break;
    }
    sum = sum.plus(amount);
    daily.set(t.date < start ? start : t.date, sum.toFixed());
  }
  const today = new Intl.DateTimeFormat("sv-SE", {
    timeZone: settings.zone,
  }).format(new Date());
  if (daily.size && [...daily.keys()].at(-1)! < today)
    daily.set(today, sum.toFixed());
  // Only chart coordinates use JS numbers. Tooltips retain the original decimals.
  const points = [...daily].map(([date, amount]) => ({
    date: Date.parse(date),
    y: Number(amount),
    amount,
  }));
  const label = (ms: number) =>
    new Date(ms).toLocaleDateString(settings.locale, {
      month: "short",
      day: period === "1M" ? "numeric" : undefined,
      timeZone: "UTC",
    });
  return (
    <section className="panel capital">
      <div className="panel-head">
        <h2>Invested capital</h2>
        <Options
          label="Chart period"
          items={periods}
          value={period}
          change={change}
        />
      </div>
      <p className="text-xs text-secondary">
        Cumulative purchases and opening balances · {currency}
      </p>
      {hidden || missing || !points.length ? (
        <p className="empty">
          {hidden
            ? "Balances hidden"
            : missing
              ? "Historical " + currency + " costs are incomplete."
              : "No posted purchases yet."}
        </p>
      ) : (
        <div className="mt-5 h-[205px]">
          <ResponsiveContainer width="100%" height="100%">
            <AreaChart data={points} margin={{ left: 0, right: 14, top: 6 }}>
              <defs>
                <linearGradient id="capital" x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0%" stopColor="#42c489" stopOpacity=".4" />
                  <stop offset="100%" stopColor="#42c489" stopOpacity=".04" />
                </linearGradient>
              </defs>
              <CartesianGrid vertical={false} stroke="var(--rule)" />
              <XAxis
                type="number"
                domain={["dataMin", "dataMax"]}
                dataKey="date"
                axisLine={false}
                tickLine={false}
                tickFormatter={label}
                minTickGap={32}
              />
              <YAxis
                width={54}
                axisLine={false}
                tickLine={false}
                tickFormatter={(v) =>
                  Intl.NumberFormat(settings.locale, {
                    notation: "compact",
                  }).format(v)
                }
              />
              <Tooltip
                content={({ active, payload }) => {
                  const point = payload?.[0]?.payload;
                  return active && point ? (
                    <div className="rounded-lg border border-rule bg-surface p-3 text-sm">
                      {new Date(point.date).toISOString().slice(0, 10)}
                      <br />
                      {money(point.amount, usd ? 2 : 0)} {currency}
                    </div>
                  ) : null;
                }}
              />
              <Area
                type="stepAfter"
                dataKey="y"
                stroke="#078151"
                strokeWidth={2.6}
                fill="url(#capital)"
                isAnimationActive={false}
                dot={points.length === 1}
              />
            </AreaChart>
          </ResponsiveContainer>
        </div>
      )}
    </section>
  );
}
