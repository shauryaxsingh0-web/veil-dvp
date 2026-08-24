import type { Metadata, Viewport } from "next";
import { TopBar } from "@/components/shell/TopBar";
import { Footer } from "@/components/shell/Footer";
import { getAdapter } from "@/lib/adapter";
import "./globals.css";
import "./components.css";

export const metadata: Metadata = {
  title: {
    default: "Viel DVP — atomic settlement on Solana",
    template: "%s · Viel DVP",
  },
  description:
    "An experimental Solana DvP protocol for tokenised assets with exact confidential Token-2022 payment verification.",
  applicationName: "Viel DVP",
  icons: {
    icon: [{ url: "/icon.svg", type: "image/svg+xml" }],
  },
  // No open-graph image: an unaudited prototype should not be presenting a
  // marketing card to social platforms.
  robots: { index: false, follow: false },
};

export const viewport: Viewport = {
  themeColor: "#fbfaf7",
  width: "device-width",
  initialScale: 1,
};

export default async function RootLayout({ children }: { children: React.ReactNode }) {
  const network = await getAdapter().network();

  return (
    <html lang="en-GB">
      <body>
        <a className="skip-link" href="#main">
          Skip to content
        </a>
        <div className="shell">
          <TopBar network={network} />
          <main id="main">{children}</main>
          <Footer />
        </div>
      </body>
    </html>
  );
}
