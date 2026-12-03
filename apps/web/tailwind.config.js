/** @type {import('tailwindcss').Config} */
// Required so the @tailwind directives in src/app/globals.css compile (Tailwind 3.4 pipeline).
module.exports = {
  content: ["./src/**/*.{js,ts,jsx,tsx,mdx}"],
  theme: {
    extend: {},
  },
  plugins: [],
};
