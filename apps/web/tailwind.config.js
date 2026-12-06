/** @type {import('tailwindcss').Config} */
// TraceVault design system — "a vault of receipts you can audit".
// Bespoke identity layer (Task #23): archive-teal on ink with warm paper,
// hairline ledger rules, Fraunces display + IBM Plex Sans body + IBM Plex
// Mono for ids/metrics. No shared kit with the other fleet repos — this is
// this app's own system.
module.exports = {
  content: ["./src/**/*.{js,ts,jsx,tsx,mdx}"],
  theme: {
    extend: {
      colors: {
        // Ink family — the vault's dark surfaces.
        ink: {
          DEFAULT: "#0A0F0D",
          700: "#16211D",
          600: "#24332D",
          500: "#35443E",
        },
        // Paper family — warm light surfaces (warm, not white-box slop).
        paper: {
          DEFAULT: "#FAF9F6",
          raised: "#FFFFFF",
          sunken: "#F1EEE7",
        },
        // Archive-teal family — the single signature accent.
        teal: {
          50: "#EFF7F5",
          100: "#D7EBE6",
          200: "#AFD8CF",
          300: "#7FC2B4",
          400: "#4AA494",
          500: "#1E8A7D",
          600: "#0F766E", // signature archive-teal
          700: "#0C5F59",
          800: "#0A4B46",
          900: "#073832",
        },
        // Hairlines — 1px ledger rules at consistent opacity.
        hairline: "rgba(10, 15, 13, 0.10)",
        "hairline-strong": "rgba(10, 15, 13, 0.18)",
        "hairline-invert": "rgba(250, 249, 246, 0.14)",
        // Semantic verdict colors (AA-checked on paper).
        verdict: {
          allow: "#0F766E",
          deny: "#B42318",
          warn: "#B54708",
          info: "#1B2A4A",
        },
      },
      fontFamily: {
        display: ["var(--font-display)", "Georgia", "serif"],
        sans: ["var(--font-sans)", "system-ui", "sans-serif"],
        mono: ["var(--font-mono)", "ui-monospace", "SFMono-Regular", "monospace"],
      },
      fontSize: {
        // Bespoke modular scale (~1.25 ratio on body 16px).
        "display-sm": ["1.75rem", { lineHeight: "2rem", letterSpacing: "-0.01em" }],
        "display-md": ["2.25rem", { lineHeight: "2.5rem", letterSpacing: "-0.015em" }],
        "display-lg": ["3rem", { lineHeight: "3.25rem", letterSpacing: "-0.02em" }],
      },
      borderRadius: {
        // One radii token family: 6px controls, 10px surfaces.
        control: "6px",
        surface: "10px",
      },
      boxShadow: {
        // Depth that survives print: no soup, one hairline lift.
        lift: "0 1px 2px rgba(10, 15, 13, 0.05)",
        pop: "0 4px 16px rgba(10, 15, 13, 0.10)",
      },
      maxWidth: {
        vault: "72rem",
      },
      keyframes: {
        "fade-rise": {
          "0%": { opacity: "0", transform: "translateY(4px)" },
          "100%": { opacity: "1", transform: "translateY(0)" },
        },
      },
      animation: {
        "fade-rise": "fade-rise 240ms ease-out both",
      },
    },
  },
  plugins: [],
};