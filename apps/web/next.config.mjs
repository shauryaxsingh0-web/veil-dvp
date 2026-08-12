/** @type {import('next').NextConfig} */
const nextConfig = {
  reactStrictMode: true,
  async redirects() {
    return [
      {
        source: "/market/:path*",
        destination: "/settlements/new",
        permanent: false,
      },
      {
        source: "/assets/:path*",
        destination: "/",
        permanent: false,
      },
    ];
  },
};
export default nextConfig;
