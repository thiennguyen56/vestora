import { notFound } from "next/navigation";
import Workspace from "@/components/workspace";

const pages = {
  holdings: "Holdings",
  transactions: "Transactions",
  allocation: "Allocation",
  assets: "Assets",
  settings: "Settings",
  "market-data": "Market data",
} as const;

export default async function Page({
  params,
}: {
  params: Promise<{ view: string }>;
}) {
  const { view } = await params;
  if (!Object.hasOwn(pages, view)) notFound();
  return <Workspace page={pages[view as keyof typeof pages]} />;
}
