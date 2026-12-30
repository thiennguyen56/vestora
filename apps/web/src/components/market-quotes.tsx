import { useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { usePreferences } from "./preferences";

type Close = {
  date: string;
  symbol: string;
  price: string;
  observed_at: string;
};

type Quote = {
  pair: string;
  provider: string | null;
  observed_at: string | null;
  price: string | null;
  stale: boolean;
  status: string;
  attempted_at: string;
};

export default function MarketQuotes({ id }: { id: string }) {
  const url = "/api/backend/portfolios/" + id + "/market-quotes";
  const [quotes, setQuotes] = useState<Quote[]>([]);
  const [closes, setCloses] = useState<Close[]>([]);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const { settings } = usePreferences();
  const timestamp = new Intl.DateTimeFormat(settings.locale, {
    dateStyle: "medium",
    timeStyle: "short",
    timeZone: settings.zone,
  });

  async function load(signal?: AbortSignal) {
    const options = { cache: "no-store", signal } as const;
    const [response, history] = await Promise.all([
      fetch(url, options),
      fetch("/api/backend/portfolios/" + id + "/daily-closes", options),
    ]);
    if (!response.ok || !history.ok) throw new Error();
    setQuotes(await response.json());
    setCloses(await history.json());
  }

  useEffect(() => {
    const controller = new AbortController();
    load(controller.signal).catch(() => {
      if (!controller.signal.aborted)
        setMessage("Could not load reference prices.");
    });
    return () => controller.abort();
  }, [url]);

  async function update() {
    setBusy(true);
    setMessage("");
    try {
      const result = await fetch(url, { method: "POST" });
      if (!result.ok) throw new Error();
      await load();
      setMessage(
        "Latest results shown. Requests within one minute reuse the last check.",
      );
    } catch {
      setMessage("Could not refresh prices. Please try again.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <section className="panel">
        <div className="panel-head">
          <h2>Reference prices</h2>
          <button className="button-primary" disabled={busy} onClick={update}>
            <RefreshCw size={16} className={busy ? "animate-spin" : ""} />
            {busy ? "Refreshing…" : "Refresh prices"}
          </button>
        </div>
        <p className="my-3 text-sm text-secondary">
          OKX provides spot prices. We convert
          USDT to VND with CoinGecko’s rate. USD values use Frankfurter’s USD/VND rate. Trade history stays
          unchanged.
        </p>
        {quotes.length > 0 && (
          <div className="table-scroll">
            <table className="data-table">
              <thead>
                <tr>
                  <th>Pair</th>
                  <th>Source</th>
                  <th className="text-right">Price</th>
                  <th>As of</th>
                  <th>Last check</th>
                </tr>
              </thead>
              <tbody>
                {quotes.map((q) => (
                  <tr key={q.pair}>
                    <td className="font-semibold">{q.pair}</td>
                    <td>{q.provider ?? "—"}</td>
                    <td className="text-right">{q.price ?? "—"}</td>
                    <td>
                      {q.observed_at
                        ? q.pair === "USD/VND"
                          ? q.observed_at.slice(0, 10)
                          : timestamp.format(new Date(q.observed_at))
                        : "Unavailable"}
                      {q.stale && <strong> · Stale</strong>}
                    </td>
                    <td>
                      {q.status}
                      <small className="block text-secondary">
                        {timestamp.format(new Date(q.attempted_at))}
                      </small>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
        <p role="status" className="mt-2 text-sm text-secondary">
          {message}
        </p>
        <p className="mt-2 text-xs text-secondary">
          Times in {settings.zone}. Stale inputs disable automatic valuation.
          Manual prices win on the same date. Only holdings linked to OKX use XSPY.
          Ordinary SPY, TCBF and VCBFFIF require manual prices.
        </p>
      </section>
      <section className="panel mt-5">
        <div className="panel-head">
          <h2>Vietnamese closing prices</h2>
          <span className="text-sm text-secondary">FireAnt · VND per unit</span>
        </div>
        <p className="my-3 text-sm text-secondary">
          Vietnamese stock and ETF closes are checked after 15:15 Vietnam time on
          weekdays. Refreshing during trading hours won’t record a close.
        </p>
        {!closes.length ? (
          <p className="text-sm">No closing prices recorded yet.</p>
        ) : (
          <div className="table-scroll max-h-72">
            <table className="data-table">
              <thead className="sticky top-0">
                <tr>
                  <th>Trading date</th>
                  <th>Instrument</th>
                  <th className="text-right">Close (VND)</th>
                  <th>Quote time (UTC+7)</th>
                </tr>
              </thead>
              <tbody>
                {closes.map((c) => (
                  <tr key={c.date + c.symbol}>
                    <td>{c.date}</td>
                    <td className="font-semibold">{c.symbol}</td>
                    <td className="text-right">{c.price}</td>
                    <td>
                      {new Date(c.observed_at).toLocaleTimeString("en-GB", {
                        timeZone: "Asia/Ho_Chi_Minh",
                      })}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </>
  );
}
