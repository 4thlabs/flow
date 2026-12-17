import { readdirSync } from "node:fs";
import babelParser from "@babel/eslint-parser";
import stylistic from "@stylistic/eslint-plugin";
import reactHooks from "eslint-plugin-react-hooks";

/**
 * The rules of `docs/web.md` that need no types, and the blank lines Prettier cannot hold, since it keeps the blank
 * lines it is given but never adds one. Parsed with Babel, since typescript-eslint does not run on TypeScript 7: the
 * rules that read types are oxlint's, in `.oxlintrc.json`.
 */
const parserFor = plugins => ({
  parser: babelParser,
  parserOptions: {
    requireConfigFile: false,
    babelOptions: { babelrc: false, configFile: false, parserOpts: { plugins } },
  },
});

const blankLines = [
  "error",
  { blankLine: "always", prev: "*", next: "return" },
  { blankLine: "always", prev: ["multiline-block-like", "multiline-expression"], next: "*" },
  { blankLine: "always", prev: ["const", "let"], next: "*" },
  { blankLine: "any", prev: ["singleline-const", "singleline-let"], next: ["singleline-const", "singleline-let"] },
];

/** The rules of hooks and the React compiler's, and the core rules that need no types. */
const pageRules = {
  ...reactHooks.configs["recommended-latest"].rules,
  curly: ["error", "all"],
  eqeqeq: ["error", "always", { null: "ignore" }],
  "no-console": ["error", { allow: ["warn", "error"] }],
  "no-implicit-coercion": "error",
  "no-param-reassign": "error",
  "prefer-const": "error",
};

/** What has no state is module functions and consts: no class made only of static members. */
const staticOnlyClass = {
  selector: "ClassDeclaration[superClass=null] > ClassBody:not(:has(> [static=false]))",
  message: "A class made only of static members: write module functions and consts, or a class with instances.",
};

/** orval's `use*` hooks stay in `#libs/api`: a component calls `useQuery` on the options of its module's `api/`. */
const orvalHooks = {
  regex: "^#libs/api$",
  importNamePattern: "^use[A-Z]",
  message: "orval's hooks stay in #libs/api: call useQuery on the options of the module's api/.",
};

/** The words are read through Paraglide's `m`, whose ids `tsc` checks, never from the catalog itself. */
const catalogFile = {
  regex: "(^|/)messages/[^/]+\\.json$",
  message: "Read the words with m, from #paraglide/messages.js, never from messages/en.json.",
};

/** No `..` segment, so that every import names its module, which the rules below read. */
const parentSegment = {
  regex: "(^|/)\\.\\.(/|$)",
  message: "Import with #modules/..., #libs/... or #..., not a .. segment, so that the rules see every import.",
};

/** A module's helpers are pure, and tested without rendering: no React, no component and no TanStack. */
const helperPatterns = [
  { regex: "^react(-[^/]+)?(/|$)", message: "A module's helpers render nothing: no React." },
  { regex: "^(lucide-react(/|$)|@base-ui/|@xyflow/)", message: "A module's helpers render nothing: no components." },
  { regex: "^@tanstack/", message: "A module's helpers are pure: no TanStack." },
  {
    regex: "^#libs/api$",
    allowImportNamePattern: "^[A-Z]",
    message: "A module's helpers take only the types of #libs/api.",
  },
];

/** The modules of the page, each a folder of `src/modules`: a new one is held by the rules below as it is added. */
const pageModules = readdirSync(new URL("src/modules/", import.meta.url), { withFileTypes: true })
  .filter(entry => entry.isDirectory())
  .map(entry => entry.name);

/**
 * A module imports only `common`, `#libs/...`, `#paraglide/`, its own files and packages, and a test `#mock/` too. The
 * routes compose the modules.
 */
function modulePatterns(module, { tests }) {
  const allowed = ["libs/", "paraglide/", "modules/common/", `modules/${module}/`, ...(tests ? ["mock/"] : [])];

  return [
    orvalHooks,
    catalogFile,
    parentSegment,
    {
      regex: `^#(?!${allowed.join("|")})`,
      message: `A module imports only common, #libs and #paraglide: ${module} may not import another module, a route or the wiring. Compose them in a route.`,
    },
  ];
}

const moduleBlocks = pageModules.flatMap(module => [
  {
    files: [`src/modules/${module}/**/*.{ts,tsx}`],
    rules: { "no-restricted-imports": ["error", { patterns: modulePatterns(module, { tests: false }) }] },
  },
  {
    files: [`src/modules/${module}/**/*.test.{ts,tsx}`],
    rules: { "no-restricted-imports": ["error", { patterns: modulePatterns(module, { tests: true }) }] },
  },
  {
    files: [`src/modules/${module}/helpers/**/*.{ts,tsx}`],
    ignores: [`src/modules/${module}/helpers/**/*.test.{ts,tsx}`],
    // Flat config does not merge a rule's options across blocks: the module's patterns are given again here.
    rules: {
      "no-restricted-imports": [
        "error",
        { patterns: [...modulePatterns(module, { tests: false }), ...helperPatterns] },
      ],
    },
  },
]);

export default [
  {
    ignores: [
      "src/modules/common/ui/**",
      "src/libs/api/generated.ts",
      "src/libs/api/generated.msw.ts",
      "src/routeTree.gen.ts",
      "src/paraglide/**",
    ],
  },
  {
    files: ["src/**/*.ts"],
    languageOptions: parserFor(["typescript"]),
  },
  {
    files: ["src/**/*.tsx"],
    languageOptions: parserFor(["typescript", "jsx"]),
  },
  {
    files: ["src/**/*.{ts,tsx}"],
    linterOptions: { reportUnusedDisableDirectives: "off" },
    plugins: { "@stylistic": stylistic, "react-hooks": reactHooks },
    rules: {
      ...pageRules,
      "@stylistic/padding-line-between-statements": blankLines,
      "no-restricted-imports": ["error", { patterns: [catalogFile] }],
      "no-restricted-syntax": ["error", staticOnlyClass],
    },
  },
  ...moduleBlocks,
  // The routes and the wiring compose the modules: no orval hook, no `..` segment, no catalog.
  {
    files: ["src/routes/**/*.{ts,tsx}", "src/*.{ts,tsx}"],
    rules: { "no-restricted-imports": ["error", { patterns: [orvalHooks, parentSegment, catalogFile] }] },
  },
];
