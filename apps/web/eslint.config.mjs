import nextCoreWebVitals from "eslint-config-next/core-web-vitals";
import nextTypeScript from "eslint-config-next/typescript";

/**
 * `next lint` was removed in Next.js 16, so ESLint runs directly.
 *
 * `eslint-config-next` 16.3 publishes native flat configs, so no `FlatCompat`
 * shim is needed — importing them directly is both simpler and one fewer
 * dependency.
 */
const config = [
  {
    ignores: [".next/**", "node_modules/**", "next-env.d.ts", "coverage/**"],
  },
  ...nextCoreWebVitals,
  ...nextTypeScript,
  {
    rules: {
      // The brief forbids unjustified `any`. An inline disable with a written
      // reason remains the escape hatch.
      "@typescript-eslint/no-explicit-any": "error",
      "@typescript-eslint/no-unused-vars": [
        "error",
        { argsIgnorePattern: "^_", varsIgnorePattern: "^_" },
      ],
    },
  },
];

export default config;
