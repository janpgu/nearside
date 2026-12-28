import js from "@eslint/js";
import ts from "typescript-eslint";
import hooks from "eslint-plugin-react-hooks";

export default [
  js.configs.recommended,
  // Includes no-floating-promises and no-misused-promises.
  ...ts.configs.recommendedTypeChecked,
  hooks.configs.flat.recommended,
  { languageOptions: { parserOptions: { projectService: true } } },
  // Plain scripts are not part of the TypeScript project.
  { files: ["**/*.mjs"], ...ts.configs.disableTypeChecked },
  {
    files: ["src/**/*.test.{ts,tsx}", "src/App.harness.tsx"],
    rules: {
      // Only an async callback makes React's act() flush pending promises.
      "@typescript-eslint/require-await": "off",
      // Vitest types asymmetric matchers such as expect.any() as any.
      "@typescript-eslint/no-unsafe-assignment": "off",
      // expect(object.method) reads a mock without calling it.
      "@typescript-eslint/unbound-method": "off",
      // Tauri rejects with the plain value a command returns, so mocks do too.
      "@typescript-eslint/only-throw-error": "off",
    },
  },
];
