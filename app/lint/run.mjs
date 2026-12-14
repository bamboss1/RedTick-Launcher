import { ESLint } from "eslint"
import parser from "@typescript-eslint/parser"
const lint = new ESLint({
  overrideConfigFile:true,
  overrideConfig:[{
    files:["src/**/*.{ts,tsx}","tests/**/*.mjs","tests/**/*.js","tests/**/*.ts","vite.config.ts"],
    languageOptions:{parser, parserOptions:{ecmaFeatures:{jsx:true}}},
    rules:{
      "no-async-promise-executor":"error","no-unreachable":"error","no-dupe-keys":"error",
      "no-dupe-args":"error","no-duplicate-case":"error","no-self-assign":"error",
      "no-unsafe-finally":"error","no-fallthrough":"error","no-cond-assign":"error",
      "no-constant-binary-expression":"error","no-eval":"error","no-new-func":"error",
      "no-debugger":"error","no-empty":["error",{allowEmptyCatch:true}]
    }
  }]
})
const results=await lint.lintFiles(["src","tests","vite.config.ts"])
console.log((await lint.loadFormatter("stylish")).format(results))
console.log("Checked", results.length, "files")
if(results.some(r=>r.errorCount)) process.exitCode=1
