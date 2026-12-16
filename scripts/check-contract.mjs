#!/usr/bin/env node
// PilotDock 前后端 Tauri 契约检查（纯 Node，无依赖，可重复运行）
//
// 用法: node scripts/check-contract.mjs [--root <项目根目录>]
//   默认以脚本所在目录的上一级为项目根目录，与当前工作目录无关。
// 退出码: 有错误 1；只有警告或全过 0。
//
// 核对内容:
//   1. 前端 src/**/*.ts(x) 中每个 invoke("命令名", { ... }) 调用的命令，
//      后端 src-tauri/src/lib.rs 中必须有对应的 #[tauri::command] 函数。
//   2. 前端参数键集合与后端参数集合一致。按 Tauri 2 约定映射:
//      Rust snake_case 参数 <-> 前端 camelCase 键
//      (如 winget_id <-> wingetId、use_trash <-> useTrash、
//       display_icon <-> displayIcon、package_full_name <-> packageFullName)。
//      若命令标注了 #[tauri::command(rename_all = "...")] 则按其规则映射。
//      Tauri 注入参数 (State/AppHandle/Window/Channel 等) 不算前端参数。
//   3. 后端命令从未被前端调用 -> 警告（不失败），逐条列出供人工判断
//      （如 backup_env_now 可能确实未接线）。
//   4. generate_handler! 注册清单与 #[tauri::command] 函数集合一致:
//      漏注册、注册了不存在的命令、重复注册都报错。
//   5. 类型粗核对（能静态判定的部分）:
//      - invoke<T> 泛型 vs 后端返回类型: Result<T, E> 解包为 T，
//        Vec<X> <-> X[]、String <-> string、bool <-> boolean、
//        数值 <-> number、() <-> void、Option<T> 提示前端类型应含 null；
//        两边都是自定义结构体名时比对名字（不同只警告，可能是别名）。
//      - 参数值为字面量时（字符串/布尔/数字/数组/对象/null）与后端参数
//        类型粗对照，如 { select: "yes" } 对 bool 参数会报错。
//
// 静态核对的边界（不假装核对了）:
//   - 参数值是表达式/简写属性时只核对键名，不核对值的类型；
//     结构体字段形状（如 InstalledApp 的字段、serde_json::Value 的内部
//     结构、前端 UpgradesData 这类对 Value 的本地建模）不核对。
//   - 展开运算符 {...x}、计算属性 {[k]: v}、参数不是对象字面量、
//     命令名不是字符串字面量（动态命令名）: 报告为「无法静态核对」警告，
//     该处只做能做的部分（如已知键是否多余），不据此判缺参。
//   - 只扫描 src-tauri/src/lib.rs 中的命令；若将来命令拆到其它模块文件，
//     需同步扩展本脚本，否则会误报「后端不存在」。
//   - 前端只识别名为 invoke 的调用（含 obj.invoke 形式），
//     src/store.ts 中 invoke 包装函数的定义本身会被排除；
//     换名导入（如 import { invoke as inv } 后 inv(...)）不在识别范围。
//   - invoke 无泛型时返回值类型不核对（调用方忽略返回值是合法用法）。

import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const scriptDir = dirname(fileURLToPath(import.meta.url));
let root = resolve(scriptDir, "..");
const argv = process.argv.slice(2);
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === "--root" && argv[i + 1]) root = resolve(argv[++i]);
  else {
    console.error(`未知参数: ${argv[i]}（用法: node scripts/check-contract.mjs [--root <项目根目录>]）`);
    process.exit(2);
  }
}

const errors = []; // {file, line, cmd, msg}
const warnings = [];
let unverifiableCount = 0;
let typeChecked = 0; // 类型粗核对实际判定的处数
let typeUnchecked = 0; // 类型无法静态判定的处数

function rel(p) {
  return relative(root, p).split(sep).join("/");
}
function lineIndexOf(text) {
  const starts = [0];
  for (let i = 0; i < text.length; i++) if (text[i] === "\n") starts.push(i + 1);
  return (idx) => {
    let lo = 0, hi = starts.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (starts[mid] <= idx) lo = mid; else hi = mid - 1;
    }
    return lo + 1;
  };
}
function err(file, line, cmd, msg) { errors.push({ file, line, cmd, msg }); }
function warn(file, line, cmd, msg) { warnings.push({ file, line, cmd, msg }); }
function unverifiable(file, line, cmd, msg) {
  unverifiableCount++;
  warn(file, line, cmd, `无法静态核对: ${msg}`);
}

// ---------- 命名映射: Rust snake_case -> 前端键名 ----------
function snakeToCamel(s) {
  return s.replace(/_([a-z0-9])/g, (_, c) => c.toUpperCase()).replace(/_+$/, "");
}
function convertName(snake, renameAll) {
  switch (renameAll) {
    case undefined:
    case "camelCase": return snakeToCamel(snake);
    case "snake_case": return snake;
    case "PascalCase": { const c = snakeToCamel(snake); return c.charAt(0).toUpperCase() + c.slice(1); }
    case "kebab-case": return snake.replace(/_/g, "-");
    case "SCREAMING_SNAKE_CASE": return snake.toUpperCase();
    default: return snakeToCamel(snake);
  }
}

// ================= 前端扫描 =================

function listFrontendFiles(dir) {
  const out = [];
  for (const name of readdirSync(dir).sort()) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...listFrontendFiles(p));
    else if (/\.tsx?$/.test(name)) out.push(p);
  }
  return out;
}

// 解析一个 TS/TSX 文件中全部 invoke(...) 调用。
// 返回 [{file, line, cmd|null, generic|null, keys|null|[{name, literal}], notes:[]}]
// keys 为 null 表示参数无法静态确定；notes 里是无法静态核对的原因。
function parseFrontendFile(filePath) {
  const text = readFileSync(filePath, "utf8");
  const file = rel(filePath);
  const lineAt = lineIndexOf(text);
  const calls = [];
  let i = 0;
  const n = text.length;
  const isIdentStart = (c) => /[A-Za-z_$]/.test(c || "");
  const isIdentChar = (c) => /[A-Za-z0-9_$]/.test(c || "");

  function skipWsComments(j) {
    for (;;) {
      while (j < n && /\s/.test(text[j])) j++;
      if (text.startsWith("//", j)) { while (j < n && text[j] !== "\n") j++; continue; }
      if (text.startsWith("/*", j)) {
        const end = text.indexOf("*/", j + 2);
        j = end === -1 ? n : end + 2;
        continue;
      }
      return j;
    }
  }
  // 从引号处读字符串字面量，返回 {value, end}（end 在闭合引号之后）
  function readString(j) {
    const q = text[j];
    let k = j + 1, value = "";
    while (k < n) {
      const c = text[k];
      if (c === "\\") {
        const e = text[k + 1] || "";
        value += e === "n" ? "\n" : e === "t" ? "\t" : e;
        k += 2;
      } else if (c === q) return { value, end: k + 1 };
      else if (c === "\n") return { value, end: k };
      else { value += c; k++; }
    }
    return { value, end: k };
  }
  // 从反引号处读模板字面量；含 ${} 插值时 dynamic=true
  function readTemplate(j) {
    let k = j + 1, value = "", dynamic = false;
    while (k < n) {
      const c = text[k];
      if (c === "\\") { value += text[k + 1] || ""; k += 2; }
      else if (c === "`") return { value, dynamic, end: k + 1 };
      else if (c === "$" && text[k + 1] === "{") {
        dynamic = true;
        k = skipBalanced(k + 1, "{", "}");
      } else { value += c; k++; }
    }
    return { value, dynamic, end: k };
  }
  // j 指向开括号，返回配对闭括号之后的位置（跳过字符串/模板/注释）
  function skipBalanced(j, open, close) {
    let depth = 0, k = j;
    while (k < n) {
      const c = text[k];
      if (text.startsWith("//", k)) { while (k < n && text[k] !== "\n") k++; continue; }
      if (text.startsWith("/*", k)) { const e = text.indexOf("*/", k + 2); k = e === -1 ? n : e + 2; continue; }
      if (c === '"' || c === "'") { k = readString(k).end; continue; }
      if (c === "`") { k = readTemplate(k).end; continue; }
      if (c === open) depth++;
      else if (c === close) { depth--; if (depth === 0) return k + 1; }
      k++;
    }
    return k;
  }
  // 参数值字面量分类；非字面量返回 null
  function classifyLiteral(raw) {
    const v = raw.trim();
    if (/^(['"])/.test(v)) {
      // 整段恰好是一个字符串字面量才算
      const r = (() => {
        const q = v[0]; let k = 1;
        while (k < v.length) {
          if (v[k] === "\\") k += 2;
          else if (v[k] === q) return k + 1;
          else k++;
        }
        return -1;
      })();
      return r === v.length ? "string" : null;
    }
    if (v.startsWith("`")) return "string"; // 模板字面量（含插值）结果恒为 string
    if (v === "true" || v === "false") return "boolean";
    if (/^-?\d[\d_]*(\.\d+)?([eE][+-]?\d+)?$/.test(v)) return "number";
    if (v === "null") return "null";
    if (v === "undefined") return "undefined";
    if (v.startsWith("[")) return "array";
    if (v.startsWith("{")) return "object";
    return null;
  }
  // 解析参数对象字面量（j 指向 '{'），提取顶层键名
  function parseArgObject(j) {
    const end = skipBalanced(j, "{", "}");
    const innerStart = j + 1;
    const innerEnd = Math.max(innerStart, end - 1);
    // 按顶层逗号切分条目（跳过嵌套括号/字符串/模板/注释/正则）
    const segments = [];
    let segStart = innerStart, depth = 0, k = innerStart, prev = "{";
    const regexAllowedAfter = "(,=:[!&|?;{+-*%<>^~";
    while (k < innerEnd) {
      const c = text[k];
      if (text.startsWith("//", k)) { while (k < innerEnd && text[k] !== "\n") k++; continue; }
      if (text.startsWith("/*", k)) { const e = text.indexOf("*/", k + 2); k = e === -1 ? innerEnd : Math.min(e + 2, innerEnd); continue; }
      if (c === '"' || c === "'") { k = readString(k).end; prev = "x"; continue; }
      if (c === "`") { k = readTemplate(k).end; prev = "x"; continue; }
      if (c === "/" && regexAllowedAfter.includes(prev)) {
        // 可能是正则字面量，跳过以免其中的逗号/括号干扰切分
        let m = k + 1, inClass = false, ok = false;
        while (m < innerEnd && text[m] !== "\n") {
          if (text[m] === "\\") m += 2;
          else if (text[m] === "[") { inClass = true; m++; }
          else if (text[m] === "]") { inClass = false; m++; }
          else if (text[m] === "/" && !inClass) { ok = true; m++; break; }
          else m++;
        }
        if (ok) { while (m < innerEnd && isIdentChar(text[m])) m++; k = m; prev = "x"; continue; }
      }
      if (c === "{" || c === "[" || c === "(") depth++;
      else if (c === "}" || c === "]" || c === ")") depth--;
      else if (c === "," && depth === 0) {
        segments.push([segStart, k]);
        segStart = k + 1;
      }
      if (!/\s/.test(c)) prev = c;
      k++;
    }
    segments.push([segStart, innerEnd]);

    const keys = [];
    const notes = [];
    for (const [s, e] of segments) {
      const seg = text.slice(s, e).trim();
      if (!seg) continue;
      if (seg.startsWith("...")) { notes.push(`参数含展开运算符 (${seg.slice(0, 40)}…)，展开的键无法静态确定`); continue; }
      if (seg.startsWith("[")) { notes.push(`参数含计算属性 (${seg.slice(0, 40)}…)，键名无法静态确定`); continue; }
      let m = seg.match(/^([A-Za-z_$][\w$]*)\s*:/);
      if (m) {
        keys.push({ name: m[1], literal: classifyLiteral(seg.slice(m[0].length)) });
        continue;
      }
      m = seg.match(/^(['"])((?:\\.|(?!\1)[\s\S])*)\1\s*:/);
      if (m) {
        keys.push({ name: m[2], literal: classifyLiteral(seg.slice(m[0].length)) });
        continue;
      }
      m = seg.match(/^([A-Za-z_$][\w$]*)\s*\(/); // 方法简写 { foo() {} }
      if (m) { keys.push({ name: m[1], literal: "function" }); continue; }
      m = seg.match(/^([A-Za-z_$][\w$]*)\s*(=[\s\S]*)?$/); // 简写属性 { app }
      if (m) { keys.push({ name: m[1], literal: null }); continue; }
      notes.push(`参数条目无法静态解析: ${seg.slice(0, 40)}`);
    }
    return { keys, notes, end };
  }

  // 尝试把位置 start 处的 invoke 解析为一次调用；不是调用返回 null。
  // 成功时返回 '(' 之后的位置（主扫描从那里继续，嵌套 invoke 也能被发现）。
  function tryParseInvoke(start, prevToken) {
    if (prevToken === "function") return null; // 包装函数定义本身
    let j = skipWsComments(start + "invoke".length);
    let generic = null;
    if (text[j] === "<") {
      // 平衡尖括号提取泛型（可能含 { id: string }[]、嵌套 <>、函数类型 =>）
      let depth = 0, k = j, closed = -1;
      while (k < n) {
        const c = text[k];
        if (text.startsWith("//", k)) { while (k < n && text[k] !== "\n") k++; continue; }
        if (text.startsWith("/*", k)) { const e = text.indexOf("*/", k + 2); k = e === -1 ? n : e + 2; continue; }
        if (c === '"' || c === "'") { k = readString(k).end; continue; }
        if (c === "`") { k = readTemplate(k).end; continue; }
        if (c === "=" && text[k + 1] === ">") { k += 2; continue; }
        if (c === "<") depth++;
        else if (c === ">") { depth--; if (depth === 0) { closed = k; break; } }
        else if (c === ";" && depth === 1 && !text.slice(j, k).includes("{")) break; // 不像泛型
        k++;
      }
      if (closed === -1) return null;
      generic = text.slice(j + 1, closed).trim();
      j = skipWsComments(closed + 1);
    }
    if (text[j] !== "(") return null; // import 列表、解构 { invoke: inv }、类型引用等
    const openParen = j;
    const line = lineAt(start);
    j = skipWsComments(j + 1);

    let cmd = null;
    const notes = [];
    if (text[j] === '"' || text[j] === "'") {
      const s = readString(j);
      cmd = s.value;
      j = s.end;
    } else if (text[j] === "`") {
      const t = readTemplate(j);
      if (t.dynamic) notes.push("命令名是含插值的模板字符串，无法静态确定");
      else cmd = t.value;
      j = t.end;
    } else {
      notes.push("命令名不是字符串字面量（动态命令名），无法静态确定");
    }

    let keys = null;
    if (cmd !== null) {
      j = skipWsComments(j);
      if (text[j] === ")") {
        keys = [];
      } else if (text[j] === ",") {
        j = skipWsComments(j + 1);
        if (text[j] === "{") {
          const parsed = parseArgObject(j);
          keys = parsed.keys;
          notes.push(...parsed.notes);
        } else if (/^(undefined|null)\b/.test(text.slice(j, j + 10))) {
          keys = [];
        } else {
          notes.push("第二个参数不是对象字面量，参数键无法静态确定");
        }
      } else {
        notes.push("调用形式无法静态解析（命令名之后不是 ')' 或 ','）");
      }
    }
    calls.push({ file, line, cmd, generic, keys, notes });
    return openParen + 1;
  }

  // 主扫描：跳过注释/字符串/正则，深入模板字符串的 ${} 插值
  const regexKeywords = new Set(["return", "typeof", "case", "delete", "void", "in", "of", "instanceof", "yield", "await", "else", "do"]);
  function scanCode(stopAtBrace) {
    let braceDepth = 0;
    let prev = ""; // 上一个有意义的 token（单字符或标识符）
    while (i < n) {
      const c = text[i];
      if (text.startsWith("//", i)) { while (i < n && text[i] !== "\n") i++; continue; }
      if (text.startsWith("/*", i)) { const e = text.indexOf("*/", i + 2); i = e === -1 ? n : e + 2; continue; }
      if (c === '"' || c === "'") { i = readString(i).end; prev = "x"; continue; }
      if (c === "`") {
        i++; // 进入模板
        while (i < n) {
          if (text[i] === "\\") { i += 2; continue; }
          if (text[i] === "`") { i++; break; }
          if (text[i] === "$" && text[i + 1] === "{") {
            i += 2;
            scanCode(true);
            if (text[i] === "}") i++;
            continue;
          }
          i++;
        }
        prev = "x";
        continue;
      }
      if (c === "/" && (prev === "" || "(,=:[!&|?;{+-*%<>^~".includes(prev) || regexKeywords.has(prev))) {
        // 可能是正则字面量（启发式：前一个 token 表明这里是表达式起始处）
        let m = i + 1, inClass = false, ok = false;
        while (m < n && text[m] !== "\n") {
          if (text[m] === "\\") m += 2;
          else if (text[m] === "[") { inClass = true; m++; }
          else if (text[m] === "]") { inClass = false; m++; }
          else if (text[m] === "/" && !inClass) { ok = true; m++; break; }
          else m++;
        }
        if (ok) {
          while (m < n && isIdentChar(text[m])) m++;
          i = m; prev = "x"; continue;
        }
        // 不是正则，按除法处理，落到下面
      }
      if (c === "{") { braceDepth++; i++; prev = "{"; continue; }
      if (c === "}") {
        if (stopAtBrace && braceDepth === 0) return;
        braceDepth--; i++; prev = "}"; continue;
      }
      if (isIdentStart(c)) {
        const start = i;
        while (i < n && isIdentChar(text[i])) i++;
        const word = text.slice(start, i);
        if (word === "invoke") {
          const after = tryParseInvoke(start, prev);
          if (after !== null) { i = after; prev = "("; continue; }
        }
        prev = word;
        continue;
      }
      if (/[0-9]/.test(c)) {
        while (i < n && /[0-9a-fA-FxX._]/.test(text[i])) i++;
        prev = "0";
        continue;
      }
      if (!/\s/.test(c)) prev = c;
      i++;
    }
  }
  scanCode(false);
  return calls;
}

// ================= 后端解析 =================

// 切分顶层逗号（尊重 <> () [] {} 嵌套与 -> 中的 >）
function splitTopLevel(s) {
  const parts = [];
  let depthAngle = 0, depthParen = 0, depthBracket = 0, depthBrace = 0, start = 0;
  for (let k = 0; k < s.length; k++) {
    const c = s[k];
    if (c === "-" && s[k + 1] === ">") { k++; continue; }
    if (c === "<") depthAngle++;
    else if (c === ">") depthAngle = Math.max(0, depthAngle - 1);
    else if (c === "(") depthParen++;
    else if (c === ")") depthParen--;
    else if (c === "[") depthBracket++;
    else if (c === "]") depthBracket--;
    else if (c === "{") depthBrace++;
    else if (c === "}") depthBrace--;
    else if (c === "," && depthAngle === 0 && depthParen === 0 && depthBracket === 0 && depthBrace === 0) {
      parts.push(s.slice(start, k));
      start = k + 1;
    }
  }
  parts.push(s.slice(start));
  return parts.map((p) => p.trim()).filter(Boolean);
}

// Tauri 注入参数类型（不来自前端）
const INJECTED_TYPES = ["State", "AppHandle", "Window", "WebviewWindow", "Webview", "Channel", "Request", "Runtime"];
function isInjectedParam(type) {
  const t = type.replace(/\s+/g, "");
  return INJECTED_TYPES.some((name) => new RegExp(`(^|::)${name}(<|$)`).test(t));
}

function parseBackend(libPath) {
  const text = readFileSync(libPath, "utf8");
  const file = rel(libPath);
  const lineAt = lineIndexOf(text);
  const commands = []; // {name, line, params:[{rust, frontend, type}], returnType, renameAll}
  const n = text.length;

  function skipWs(j) { while (j < n && /\s/.test(text[j])) j++; return j; }
  // j 指向开括号，返回配对闭括号下标（跳过字符串；生命周期 'a 不当字符字面量处理）
  function matching(j, open, close) {
    let depth = 0, k = j;
    while (k < n) {
      const c = text[k];
      if (text.startsWith("//", k)) { while (k < n && text[k] !== "\n") k++; continue; }
      if (text.startsWith("/*", k)) { const e = text.indexOf("*/", k + 2); k = e === -1 ? n : e + 2; continue; }
      if (c === '"') {
        k++;
        while (k < n && text[k] !== '"') { if (text[k] === "\\") k++; k++; }
        k++;
        continue;
      }
      if (c === open) depth++;
      else if (c === close) { depth--; if (depth === 0) return k; }
      k++;
    }
    return n - 1;
  }

  const attrRe = /#\[\s*tauri::command\b([^\]]*)\]/g;
  let m;
  while ((m = attrRe.exec(text)) !== null) {
    const attrArgs = m[1] || "";
    const renameAll = (attrArgs.match(/rename_all\s*=\s*"([^"]+)"/) || [])[1];
    let j = skipWs(m.index + m[0].length);
    // 跳过后续属性、可见性、async/unsafe 等修饰，定位 fn
    for (;;) {
      if (text.startsWith("#[", j)) { j = skipWs(matching(j + 1, "[", "]") + 1); continue; }
      const word = (text.slice(j).match(/^(pub(\s*\([^)]*\))?|async|unsafe|const|extern\s+"[^"]*")\b/) || [])[0];
      if (word) { j = skipWs(j + word.length); continue; }
      break;
    }
    const fnMatch = text.slice(j).match(/^fn\s+([A-Za-z_][\w]*)/);
    if (!fnMatch) {
      err(file, lineAt(m.index), "(未知)", "#[tauri::command] 之后未解析到 fn 签名，脚本需要更新");
      continue;
    }
    const name = fnMatch[1].replace(/^r#/, "");
    const fnLine = lineAt(j);
    j = skipWs(j + fnMatch[0].length);
    if (text[j] === "<") j = skipWs(matching(j, "<", ">") + 1); // 泛型参数
    if (text[j] !== "(") {
      err(file, fnLine, name, "命令函数签名未解析到参数列表，脚本需要更新");
      continue;
    }
    const paramsEnd = matching(j, "(", ")");
    const paramsRaw = text.slice(j + 1, paramsEnd);
    j = skipWs(paramsEnd + 1);

    let returnType = "()";
    if (text.startsWith("->", j)) {
      j = skipWs(j + 2);
      const start = j;
      // 返回类型到函数体 '{' 或 ';' 为止；where 子句截断
      let k = j, depthAngle = 0;
      while (k < n) {
        const c = text[k];
        if (c === "<") depthAngle++;
        else if (c === ">") depthAngle = Math.max(0, depthAngle - 1);
        else if ((c === "{" || c === ";") && depthAngle === 0) break;
        k++;
      }
      returnType = text.slice(start, k).replace(/\s+/g, " ").trim();
      const whereIdx = returnType.search(/\bwhere\b/);
      if (whereIdx !== -1) returnType = returnType.slice(0, whereIdx).trim();
    }

    const params = [];
    for (const part of splitTopLevel(paramsRaw)) {
      const cleaned = part.replace(/#\[[^\]]*\]\s*/g, "").trim();
      if (/^(&\s*)?(mut\s+)?self\b/.test(cleaned)) continue;
      // 找分隔 name 与 type 的单个冒号（排除 ::）
      let colon = -1;
      for (let k = 0; k < cleaned.length; k++) {
        if (cleaned[k] === ":" && cleaned[k + 1] !== ":" && cleaned[k - 1] !== ":") { colon = k; break; }
      }
      if (colon === -1) {
        err(file, fnLine, name, `参数无法解析: ${cleaned}`);
        continue;
      }
      const rustName = cleaned.slice(0, colon).trim().replace(/^(mut|ref)\s+/, "").replace(/^r#/, "");
      const type = cleaned.slice(colon + 1).trim();
      if (isInjectedParam(type)) continue;
      params.push({ rust: rustName, frontend: convertName(rustName, renameAll), type });
    }
    commands.push({ name, line: fnLine, params, returnType, renameAll });
  }

  // generate_handler! 注册清单
  const registered = []; // {name, line}
  const handlerRe = /generate_handler!\s*\[/g;
  while ((m = handlerRe.exec(text)) !== null) {
    const bracket = text.indexOf("[", m.index);
    const end = matching(bracket, "[", "]");
    const inner = text.slice(bracket + 1, end);
    for (const entry of splitTopLevel(inner)) {
      const cleaned = entry.replace(/\/\/[^\n]*/g, "").trim();
      if (!cleaned) continue;
      const last = cleaned.split("::").pop().trim().replace(/^r#/, "");
      if (/^[A-Za-z_][\w]*$/.test(last)) registered.push({ name: last, line: lineAt(m.index) });
      else warn(file, lineAt(m.index), cleaned, "generate_handler! 条目无法静态解析");
    }
  }
  return { commands, registered, file };
}

// ================= 类型粗核对 =================

// Rust 类型 -> 粗类别 {kind, inner?, name?, raw}
function rustCategory(type) {
  let t = type.trim().replace(/\s+/g, " ");
  t = t.replace(/^&\s*(mut\s+)?/, "").replace(/^Box\s*<\s*([\s\S]*)>$/, "$1").trim();
  const genericOf = (re) => {
    const mm = t.match(re);
    return mm ? mm[1] : null;
  };
  let inner;
  if ((inner = genericOf(/^Result\s*<([\s\S]*)>$/)) !== null) {
    return rustCategory(splitTopLevel(inner)[0] || "()");
  }
  if ((inner = genericOf(/^Option\s*<([\s\S]*)>$/)) !== null) {
    return { kind: "option", inner: rustCategory(inner), raw: type };
  }
  if ((inner = genericOf(/^(?:Vec|VecDeque|HashSet|BTreeSet)\s*<([\s\S]*)>$/)) !== null) {
    return { kind: "array", inner: rustCategory(inner), raw: type };
  }
  if ((inner = genericOf(/^\[\s*([\s\S]*?)\s*(?:;[\s\S]*)?\]$/)) !== null) {
    return { kind: "array", inner: rustCategory(inner), raw: type };
  }
  if (/^(?:HashMap|BTreeMap)\s*</.test(t)) return { kind: "object", raw: type };
  if (t === "()" || t === "") return { kind: "void", raw: type };
  if (/^(?:String|str|char|PathBuf|Path|Cow\s*<\s*str\s*>)$/.test(t)) return { kind: "string", raw: type };
  if (t === "bool") return { kind: "boolean", raw: type };
  if (/^(?:i8|i16|i32|i64|i128|isize|u8|u16|u32|u64|u128|usize|f32|f64)$/.test(t)) return { kind: "number", raw: type };
  if (/(^|::)Value$/.test(t)) return { kind: "json", raw: type }; // serde_json::Value
  if (t.startsWith("(") && t.endsWith(")")) {
    return { kind: "tuple", elems: splitTopLevel(t.slice(1, -1)).map(rustCategory), raw: type };
  }
  const name = (t.match(/([A-Za-z_][\w]*)\s*(?:<[\s\S]*)?$/) || [])[1];
  return { kind: "custom", name: name || t, raw: type };
}

// TS 类型 -> 粗类别
function tsCategory(type) {
  let t = type.trim().replace(/\s+/g, " ");
  const promise = t.match(/^Promise\s*<([\s\S]*)>$/);
  if (promise) t = promise[1].trim();
  // 联合类型：X | null / X | undefined
  const unionParts = splitTopLevel(t.replace(/\|/g, ",")).filter(Boolean);
  // splitTopLevel 按逗号切，上面把 | 换成逗号；但对象类型里的 | 也会被换，
  // 因此仅当原类型不含 { 时才按联合处理
  if (!t.includes("{") && t.includes("|")) {
    const nonNull = unionParts.filter((p) => p !== "null" && p !== "undefined");
    if (nonNull.length === 1 && nonNull.length < unionParts.length) {
      return { kind: "option", inner: tsCategory(nonNull[0]), raw: type };
    }
    const cats = nonNull.map(tsCategory);
    if (cats.length && cats.every((c) => c.kind === cats[0].kind && ["string", "boolean", "number"].includes(c.kind))) {
      return { kind: cats[0].kind, raw: type };
    }
    return { kind: "unknown", raw: type };
  }
  if (t.endsWith("[]")) return { kind: "array", inner: tsCategory(t.slice(0, -2)), raw: type };
  const arr = t.match(/^(?:Array|ReadonlyArray)\s*<([\s\S]*)>$/);
  if (arr) return { kind: "array", inner: tsCategory(arr[1]), raw: type };
  if (t === "string" || /^(['"]).*\1$/.test(t)) return { kind: "string", raw: type };
  if (t === "boolean" || t === "true" || t === "false") return { kind: "boolean", raw: type };
  if (t === "number" || /^-?\d/.test(t)) return { kind: "number", raw: type };
  if (t === "void" || t === "undefined" || t === "never") return { kind: "void", raw: type };
  if (t === "unknown" || t === "any") return { kind: "unknown", raw: type };
  if (t === "object" || t.startsWith("{") || /^(?:Record|Map|Set)\s*</.test(t)) return { kind: "object", raw: type };
  if (t.startsWith("[") && t.endsWith("]")) {
    return { kind: "tuple", elems: splitTopLevel(t.slice(1, -1)).map(tsCategory), raw: type };
  }
  const name = (t.match(/^([A-Za-z_$][\w$]*)/) || [])[1];
  if (name) return { kind: "custom", name, raw: type };
  return { kind: "unknown", raw: type };
}

const PRIMITIVES = ["string", "boolean", "number"];
// 比较前端期望类别 a 与后端实际类别 b，返回 {status: ok|unchecked|warn|error, msg?}
function compareCategories(a, b, what) {
  if (a.kind === "unknown" || b.kind === "json") return { status: "unchecked" };
  if (b.kind === "option") {
    if (a.kind === "option") return compareCategories(a.inner, b.inner, what);
    const inner = compareCategories(a, b.inner, what);
    if (inner.status === "error") return inner;
    if (inner.status === "unchecked") return inner;
    return { status: "warn", msg: `${what}: 后端类型 ${b.raw} 可能为 null，前端类型 ${a.raw} 未包含 null` };
  }
  if (a.kind === "option") return compareCategories(a.inner, b, what);
  if (a.kind === "void") {
    return b.kind === "void"
      ? { status: "ok" }
      : { status: "warn", msg: `${what}: 前端标注 void，但后端返回 ${b.raw}（返回值被忽略或标注不准确）` };
  }
  if (b.kind === "void") {
    return { status: "error", msg: `${what}: 前端期望 ${a.raw}，但后端无返回值 (${b.raw})` };
  }
  if (PRIMITIVES.includes(a.kind) && PRIMITIVES.includes(b.kind)) {
    return a.kind === b.kind
      ? { status: "ok" }
      : { status: "error", msg: `${what}: 前端 ${a.raw} 与后端 ${b.raw} 基本类型不一致` };
  }
  if (a.kind === "array" && b.kind === "array") return compareCategories(a.inner, b.inner, what);
  if (a.kind === "tuple" && b.kind === "tuple") {
    if (a.elems.length !== b.elems.length) {
      return { status: "warn", msg: `${what}: 元组长度前端 ${a.elems.length} 与后端 ${b.elems.length} 不一致` };
    }
    for (let k = 0; k < a.elems.length; k++) {
      const r = compareCategories(a.elems[k], b.elems[k], what);
      if (r.status !== "ok") return r;
    }
    return { status: "ok" };
  }
  if (a.kind === "custom" && b.kind === "custom") {
    return a.name === b.name
      ? { status: "ok" }
      : { status: "warn", msg: `${what}: 前端类型名 ${a.name} 与后端结构体 ${b.name} 不同（可能是别名，请人工确认）` };
  }
  if (a.kind === "object" && (b.kind === "object" || b.kind === "custom")) return { status: "unchecked" };
  if (a.kind === "custom" && b.kind === "object") return { status: "unchecked" };
  if (a.kind === "custom" || b.kind === "custom") {
    // 自定义结构体可能有 serde transparent/枚举等特殊序列化，只能警告
    return { status: "warn", msg: `${what}: 前端 ${a.raw} 与后端 ${b.raw} 类别不同（涉及自定义类型，无法静态断定，请人工确认）` };
  }
  return { status: "error", msg: `${what}: 前端 ${a.raw} 与后端 ${b.raw} 类别不一致` };
}

// 参数字面量 vs 后端参数类型
function compareLiteral(literal, rustType, what) {
  const b = rustCategory(rustType);
  if (literal === "undefined") {
    return b.kind === "option" || b.kind === "json"
      ? { status: "ok" }
      : { status: "error", msg: `${what}: 传了 undefined，但后端参数类型 ${rustType} 不接受缺失值` };
  }
  if (literal === "null") {
    return b.kind === "option" || b.kind === "json"
      ? { status: "ok" }
      : { status: "error", msg: `${what}: 传了 null，但后端参数类型 ${rustType} 不是 Option` };
  }
  if (literal === "function") {
    return { status: "error", msg: `${what}: 参数值是函数，无法序列化传给后端 ${rustType}` };
  }
  const a = { kind: literal, raw: `字面量(${literal})` };
  if (b.kind === "option") return compareLiteral(literal, b.inner.raw, what);
  if (b.kind === "json") return { status: "unchecked" };
  if (b.kind === "custom") {
    // 对象字面量对结构体是常规用法（字段形状不核对）；标量对结构体可能是枚举，警告
    return literal === "object"
      ? { status: "unchecked" }
      : { status: "warn", msg: `${what}: 字面量 ${literal} 传给后端自定义类型 ${rustType}，无法静态断定（可能是枚举，请人工确认）` };
  }
  if (literal === "array" && b.kind === "tuple") return { status: "unchecked" };
  return compareCategories(a, b, what);
}

// ================= 主流程 =================

const srcDir = join(root, "src");
const libPath = join(root, "src-tauri", "src", "lib.rs");
if (!existsSync(srcDir) || !existsSync(libPath)) {
  console.error(`[ERROR] 项目结构不完整: 需要 ${rel(srcDir)}/ 与 ${rel(libPath)}（root=${root}）`);
  process.exit(1);
}

const frontendFiles = listFrontendFiles(srcDir);
const calls = frontendFiles.flatMap(parseFrontendFile);
const { commands, registered, file: libFile } = parseBackend(libPath);

if (calls.length === 0) err("src/", 0, "(无)", "前端未扫描到任何 invoke 调用，扫描可能失效，拒绝假装通过");
if (commands.length === 0) err(libFile, 0, "(无)", "后端未解析到任何 #[tauri::command]，解析可能失效，拒绝假装通过");

// 后端命令表（查重复定义）
const commandByName = new Map();
for (const cmd of commands) {
  if (commandByName.has(cmd.name)) {
    err(libFile, cmd.line, cmd.name, `命令重复定义（首次定义在 ${libFile}:${commandByName.get(cmd.name).line}）`);
  } else commandByName.set(cmd.name, cmd);
}

// 注册清单核对
const registeredSet = new Set();
for (const reg of registered) {
  if (registeredSet.has(reg.name)) err(libFile, reg.line, reg.name, "generate_handler! 中重复注册");
  registeredSet.add(reg.name);
  if (!commandByName.has(reg.name)) {
    err(libFile, reg.line, reg.name, "generate_handler! 注册了不存在的命令（无对应 #[tauri::command] 函数）");
  }
}
const callSitesByCmd = new Map();
for (const call of calls) {
  if (!call.cmd) continue;
  if (!callSitesByCmd.has(call.cmd)) callSitesByCmd.set(call.cmd, []);
  callSitesByCmd.get(call.cmd).push(call);
}
for (const cmd of commandByName.values()) {
  if (!registeredSet.has(cmd.name)) {
    const sites = callSitesByCmd.get(cmd.name) || [];
    const impact = sites.length
      ? `前端有 ${sites.length} 处调用（首处 ${sites[0].file}:${sites[0].line}），运行时将失败`
      : "前端未调用";
    err(libFile, cmd.line, cmd.name, `命令未在 generate_handler! 中注册（漏注册）；${impact}`);
  }
}

// 前端调用逐处核对
for (const call of calls) {
  for (const note of call.notes) unverifiable(call.file, call.line, call.cmd || "(动态命令名)", note);
  if (!call.cmd) continue;
  const cmd = commandByName.get(call.cmd);
  if (!cmd) {
    err(call.file, call.line, call.cmd, "前端调用的命令在后端不存在（lib.rs 中无对应 #[tauri::command]）");
    continue;
  }

  // 参数键集合
  if (call.keys !== null) {
    const expected = new Map(cmd.params.map((p) => [p.frontend, p]));
    const seen = new Set();
    const dup = [];
    for (const k of call.keys) {
      if (seen.has(k.name)) dup.push(k.name);
      seen.add(k.name);
    }
    if (dup.length) err(call.file, call.line, call.cmd, `参数对象含重复键: ${[...new Set(dup)].join(", ")}`);
    const extra = [...seen].filter((k) => !expected.has(k));
    const hasUnverifiableKeys = call.notes.length > 0;
    const missing = hasUnverifiableKeys ? [] : [...expected.keys()].filter((k) => !seen.has(k));
    if (extra.length || missing.length) {
      const fmt = (arr) => arr.join(", ") || "无";
      err(
        call.file, call.line, call.cmd,
        `参数键与后端不一致: 缺少 [${fmt(missing)}]，多余 [${fmt(extra)}]` +
        `（前端传 [${fmt([...seen])}]，后端期望 [${fmt([...expected.keys()])}]` +
        (cmd.params.some((p) => p.rust !== p.frontend)
          ? `，Rust 参数 [${cmd.params.map((p) => p.rust).join(", ")}]`
          : "") + "）"
      );
    }
    // 字面量参数类型粗核对
    for (const k of call.keys) {
      const param = expected.get(k.name);
      if (!param) continue;
      if (k.literal === null) { typeUnchecked++; continue; }
      const r = compareLiteral(k.literal, param.type, `参数 ${k.name}`);
      if (r.status === "unchecked") typeUnchecked++;
      else {
        typeChecked++;
        if (r.status === "error") err(call.file, call.line, call.cmd, r.msg);
        else if (r.status === "warn") warn(call.file, call.line, call.cmd, r.msg);
      }
    }
  }

  // 返回值类型粗核对
  if (call.generic === null) {
    typeUnchecked++; // 无泛型：调用方不声明期望类型，不核对
  } else {
    const r = compareCategories(tsCategory(call.generic), rustCategory(cmd.returnType), "返回值");
    if (r.status === "unchecked") typeUnchecked++;
    else {
      typeChecked++;
      if (r.status === "error") err(call.file, call.line, call.cmd, r.msg);
      else if (r.status === "warn") warn(call.file, call.line, call.cmd, r.msg);
    }
  }
}

// 后端从未被前端调用 -> 警告
for (const cmd of commandByName.values()) {
  if (!callSitesByCmd.has(cmd.name)) {
    warn(libFile, cmd.line, cmd.name, "后端命令从未被前端调用（可能未接线或已废弃，请人工判断）");
  }
}

// ================= 输出 =================

const byLocation = (a, b) =>
  a.file.localeCompare(b.file) || a.line - b.line || a.cmd.localeCompare(b.cmd) || a.msg.localeCompare(b.msg);
errors.sort(byLocation);
warnings.sort(byLocation);

console.log("PilotDock Tauri 前后端契约检查");
console.log(
  `前端 invoke 调用 ${calls.length} 处（${frontendFiles.length} 个文件） | ` +
  `后端命令 ${commandByName.size} 个 | generate_handler! 注册 ${registeredSet.size} 个`
);
for (const e of errors) console.log(`[ERROR] ${e.file}:${e.line} ${e.cmd} ${e.msg}`);
for (const w of warnings) console.log(`[WARN] ${w.file}:${w.line} ${w.cmd} ${w.msg}`);
console.log(
  `汇总: 错误 ${errors.length}，警告 ${warnings.length}（其中无法静态核对 ${unverifiableCount}），` +
  `类型粗核对（返回值 + 字面量参数）判定 ${typeChecked} 处 / 无法判定 ${typeUnchecked} 处`
);
if (errors.length > 0) {
  console.log("结果: FAIL（存在契约不一致）");
  process.exit(1);
}
console.log(warnings.length > 0 ? "结果: PASS（有警告，请人工确认）" : "结果: PASS");
