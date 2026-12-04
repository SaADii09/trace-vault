/** @type {import('next').NextConfig} */
// NOTE: Do NOT use `next dev --turbo` (Turbopack) anywhere.
// Turbopack is deliberately avoided for Node 26 + Next 14.2 compatibility (see plan section 6);
// the webpack pipeline below is the pinned, supported configuration.
const nextConfig = {
  output: "standalone",
  images: {
    remotePatterns: [],
  },
  // Dev-only same-origin proxies for the Rust proxy (:8080) and Python
  // replay (:8000) services. The services set no CORS headers, so the
  // browser must stay on the Next.js origin; Playwright points
  // NEXT_PUBLIC_PROXY_URL / NEXT_PUBLIC_REPLAY_URL at these paths.
  async rewrites() {
    if (process.env.NODE_ENV === "development") {
      return [
        {
          source: "/api/proxy/:path*",
          destination:
            process.env.PROXY_REWRITE_URL ?? "http://localhost:8080/:path*",
        },
        {
          source: "/api/replay/:path*",
          destination:
            process.env.REPLAY_REWRITE_URL ?? "http://localhost:8000/:path*",
        },
      ];
    }
    return [];
  },
};

module.exports = nextConfig;
