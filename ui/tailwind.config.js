const palette = (name, shades) => Object.fromEntries(
  shades.map((shade) => [shade, `rgb(var(--${name}-${shade}) / <alpha-value>)`]),
);

/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  darkMode: "class",
  theme: {
    extend: {
      colors: {
        neutral: palette("neutral", [100, 200, 300, 400, 500, 600, 700, 800, 900, 950]),
        sky: palette("sky", [100, 400, 800, 900]),
        emerald: palette("emerald", [400, 500]),
        red: palette("red", [400]),
      },
    },
  },
  plugins: [],
};
