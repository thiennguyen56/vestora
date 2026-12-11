import { NextResponse, type NextRequest } from "next/server";
import { auth0Client, isAuthConfigured } from "@/lib/auth0";

type RouteContext = { params: Promise<{ path: string[] }> };

let hasLoggedLocalAccessToken = false;

function logLocalAccessToken(accessToken: string) {
  const enabled =
    process.env.VESTORA_LOCAL_DEVELOPMENT === "true" &&
    process.env.AUTH0_LOG_ACCESS_TOKEN === "true";

  if (!enabled || hasLoggedLocalAccessToken) return;

  hasLoggedLocalAccessToken = true;
  console.warn(
    JSON.stringify({
      level: "warn",
      event: "local_auth0_access_token",
      message: "Local development access token. Disable AUTH0_LOG_ACCESS_TOKEN after copying it.",
      access_token: accessToken,
    }),
  );
}

async function forwardToApi(request: NextRequest, context: RouteContext) {
  if (!isAuthConfigured()) {
    return NextResponse.json({ error: "authentication is not configured" }, { status: 503 });
  }

  const apiBaseUrl = process.env.VESTORA_API_URL;
  if (!apiBaseUrl) {
    return NextResponse.json({ error: "API endpoint is not configured" }, { status: 503 });
  }

  let accessToken: string;
  try {
    ({ token: accessToken } = await auth0Client().getAccessToken());
  } catch {
    return NextResponse.json({ error: "sign in is required" }, { status: 401 });
  }
  logLocalAccessToken(accessToken);

  const { path } = await context.params;
  const apiUrl = new URL(`/api/${path.map(encodeURIComponent).join("/")}`, apiBaseUrl);
  apiUrl.search = new URL(request.url).search;

  const headers = new Headers(request.headers);
  headers.delete("authorization");
  headers.delete("connection");
  headers.delete("content-length");
  headers.delete("cookie");
  headers.delete("host");
  headers.set("authorization", `Bearer ${accessToken}`);

  const hasBody = !["GET", "HEAD"].includes(request.method);
  let upstream: Response;
  try {
    upstream = await fetch(apiUrl, {
      method: request.method,
      headers,
      body: hasBody ? await request.arrayBuffer() : undefined,
      cache: "no-store",
    });
  } catch {
    return NextResponse.json({ error: "API is unavailable" }, { status: 502 });
  }

  const responseHeaders = new Headers();
  for (const name of ["cache-control", "content-type", "etag"]) {
    const value = upstream.headers.get(name);
    if (value) responseHeaders.set(name, value);
  }

  return new Response(upstream.body, {
    status: upstream.status,
    headers: responseHeaders,
  });
}

export const GET = forwardToApi;
export const POST = forwardToApi;
export const PUT = forwardToApi;
export const PATCH = forwardToApi;
export const DELETE = forwardToApi;
