import { ChartNoAxesCombined, ShieldCheck } from "lucide-react";

export default function SignInPage({ configurationIncomplete = false }: { configurationIncomplete?: boolean }) {
  return (
    <main className="flex min-h-screen items-center justify-center px-5 py-12">
      <section className="surface-card w-full max-w-[430px] p-7 sm:p-9">
        <div className="flex items-center gap-3 text-forest">
          <span className="brand-mark bg-forest-deep text-[#e2eadc]"><ChartNoAxesCombined size={19} strokeWidth={1.8} /></span>
          <span className="font-display text-[23px] tracking-[-0.04em]">vestora</span>
        </div>
        <p className="eyebrow mt-9 text-forest">PRIVATE PORTFOLIO</p>
        <h1 className="mt-2 font-display text-[32px] tracking-[-0.035em] text-ink">
          {configurationIncomplete ? "Auth0 setup needed." : "Sign in to continue."}
        </h1>
        <p className="mt-3 text-sm leading-6 text-secondary">
          {configurationIncomplete
            ? "Auth0 settings are incomplete. Add the required AUTH0_* values to the app environment and restart Vestora."
            : "Your portfolio is private. Sign in securely to open your workspace."}
        </p>
        {!configurationIncomplete && <a className="button-primary mt-7 min-h-11 w-full" href="/auth/login?returnTo=%2F">Continue with Auth0</a>}
        {!configurationIncomplete && <p className="mt-5 flex items-center justify-center gap-2 text-[11px] text-muted"><ShieldCheck size={14} className="text-forest" /> Your credentials are handled by Auth0.</p>}
      </section>
    </main>
  );
}
