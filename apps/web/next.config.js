/** @type {import('next').NextConfig} */
// NOTE: Do NOT use `next dev --turbo` (Turbopack) anywhere.
// Turbopack is deliberately avoided for Node 26 + Next 14.2 compatibility (see plan section 6);
// the webpack pipeline below is the pinned, supported configuration.
const nextConfig = {
  output: "standalone",
  images: {
    remotePatterns: [],
  },
};

module.exports = nextConfig;
