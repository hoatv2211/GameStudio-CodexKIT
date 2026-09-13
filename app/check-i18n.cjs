/*
 * Build-time guard for the English-first locale contract.
 * This intentionally reads source text instead of importing TypeScript so it can
 * run before the frontend bundle exists and without adding a runtime loader.
 */
const fs = require('node:fs');
const path = require('node:path');

const root = path.resolve(__dirname, 'src', 'i18n');
const englishPath = path.join(root, 'en-US.ts');
const vietnamesePath = path.join(root, 'vi-VN.ts');

function read(file) {
  if (!fs.existsSync(file)) throw new Error(`Missing locale catalog: ${file}`);
  return fs.readFileSync(file, 'utf8');
}

function keys(source, file) {
  // Catalog keys are deliberately flat quoted properties. Restricting the
  // matcher to property lines avoids treating prose/comments as translations.
  const result = [];
  const pattern = /^\s*['"]([^'"]+)['"]\s*:/gm;
  for (const match of source.matchAll(pattern)) result.push(match[1]);
  const duplicates = result.filter((key, index) => result.indexOf(key) !== index);
  if (duplicates.length) throw new Error(`Duplicate keys in ${file}: ${[...new Set(duplicates)].join(', ')}`);
  return result;
}

function catalogValues(source, file) {
  const result = new Map();
  const pattern = /^\s*['"]([^'"]+)['"]\s*:\s*'((?:\\.|[^'])*)',?\s*$/gm;
  for (const match of source.matchAll(pattern)) result.set(match[1], match[2]);
  if (result.size !== keys(source, file).length) {
    throw new Error(`Locale values in ${file} must remain single-line quoted strings.`);
  }
  return result;
}

function placeholders(value) {
  return [...value.matchAll(/\{([a-zA-Z0-9_.-]+)\}/g)]
    .map((match) => match[1])
    .sort();
}

function assertExactParity() {
  const english = read(englishPath);
  const vietnamese = read(vietnamesePath);
  const englishKeys = keys(english, englishPath);
  const vietnameseKeys = keys(vietnamese, vietnamesePath);
  const englishSet = new Set(englishKeys);
  const vietnameseSet = new Set(vietnameseKeys);
  const missing = englishKeys.filter((key) => !vietnameseSet.has(key));
  const extra = vietnameseKeys.filter((key) => !englishSet.has(key));
  if (missing.length || extra.length || englishKeys.length !== vietnameseKeys.length) {
    throw new Error([
      'Locale catalog parity failed.',
      `Missing Vietnamese keys: ${missing.join(', ') || 'none'}`,
      `Extra Vietnamese keys: ${extra.join(', ') || 'none'}`,
      `English count: ${englishKeys.length}; Vietnamese count: ${vietnameseKeys.length}`,
    ].join('\n'));
  }

  const englishValues = catalogValues(english, englishPath);
  const vietnameseValues = catalogValues(vietnamese, vietnamesePath);
  for (const key of englishKeys) {
    const englishValue = englishValues.get(key);
    const vietnameseValue = vietnameseValues.get(key);
    if (!vietnameseValue || !vietnameseValue.trim()) {
      throw new Error(`Empty Vietnamese translation: ${key}`);
    }
    if (JSON.stringify(placeholders(englishValue)) !== JSON.stringify(placeholders(vietnameseValue))) {
      throw new Error(`Interpolation placeholder drift: ${key}`);
    }
  }

  const fallbackMarkers = /\b(?:MISSING_TRANSLATION|missing translation|undefined|null)\b|\[\s*missing\s*\]/i;
  for (const [file, source] of [[englishPath, english], [vietnamesePath, vietnamese]]) {
    if (fallbackMarkers.test(source)) throw new Error(`Visible fallback marker found in ${file}`);
  }

  // Native locale persistence must stay behind the typed bridge. A raw browser
  // storage call would silently diverge from the Tauri workspace settings.
  const sourceRoot = path.resolve(__dirname, 'src');
  const offenders = [];
  function walk(directory) {
    for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
      const full = path.join(directory, entry.name);
      if (entry.isDirectory()) walk(full);
      else if (/\.(?:ts|tsx)$/.test(entry.name) && !full.includes(`${path.sep}test${path.sep}`)) {
        const text = fs.readFileSync(full, 'utf8');
        if (/\b(?:localStorage|sessionStorage)\b/.test(text)) offenders.push(path.relative(__dirname, full));
      }
    }
  }
  walk(sourceRoot);
  if (offenders.length) throw new Error(`Raw browser storage is not allowed for locale/state persistence: ${offenders.join(', ')}`);

  return { count: englishKeys.length };
}

try {
  const result = assertExactParity();
  console.log(`i18n parity PASS: ${result.count} keys; placeholders match; no fallback markers or raw browser storage.`);
} catch (error) {
  console.error(`i18n parity FAIL: ${error instanceof Error ? error.message : String(error)}`);
  process.exitCode = 1;
}
