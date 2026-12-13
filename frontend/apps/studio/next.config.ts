import type { NextConfig } from "next";

// Studio is a client-heavy, always-dynamic application: data comes from the
// engines at request time, so Cache Components is left off.
const nextConfig: NextConfig = {
  transpilePackages: ["@intelos/brand"],
  turbopack: {
    rules: {
      "*.css": {
        loaders: ["@tailwindcss/turbopack"],
        as: "*.css",
      },
    },
  },
};

export default nextConfig;
