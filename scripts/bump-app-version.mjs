import fs from "node:fs";

const next = process.argv[2];
if (!next || !/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(next)) {
  console.error("Usage: node scripts/bump-app-version.mjs <semver>");
  process.exit(1);
}

const confPath = "src-tauri/tauri.conf.json";
const conf = JSON.parse(fs.readFileSync(confPath, "utf8"));
const previous = conf.version;
conf.version = next;
fs.writeFileSync(confPath, `${JSON.stringify(conf, null, 2)}\n`);

const cargoPath = "src-tauri/Cargo.toml";
const cargo = fs.readFileSync(cargoPath, "utf8");
const updatedCargo = cargo.replace(
  /(^\[package\][\s\S]*?^version = ")[^"]+(")/m,
  `$1${next}$2`,
);
if (updatedCargo === cargo) {
  console.error("Could not update version in src-tauri/Cargo.toml");
  process.exit(1);
}
fs.writeFileSync(cargoPath, updatedCargo);

const lockPath = "src-tauri/Cargo.lock";
const lock = fs.readFileSync(lockPath, "utf8");
const updatedLock = lock.replace(
  /(name = "ssdp"\nversion = ")[^"]+(")/,
  `$1${next}$2`,
);
if (updatedLock === lock) {
  console.error("Could not update version in src-tauri/Cargo.lock");
  process.exit(1);
}
fs.writeFileSync(lockPath, updatedLock);

const htmlPath = "ui/index.html";
const html = fs.readFileSync(htmlPath, "utf8");
const updatedHtml = html.replace(
  /(id="version" class="mono-meta">v)[^<]+(<)/,
  `$1${next}$2`,
);
if (updatedHtml !== html) fs.writeFileSync(htmlPath, updatedHtml);

const mainPath = "ui/main.js";
const main = fs.readFileSync(mainPath, "utf8");
const updatedMain = main.replace(
  /(settings\.version \|\| ")[^"]+(")/,
  `$1${next}$2`,
);
if (updatedMain !== main) fs.writeFileSync(mainPath, updatedMain);

console.log(`App version bumped: ${previous} -> ${next}`);
console.log("Next:");
console.log(`  git add -A && git commit -m "Release v${next}"`);
console.log(`  git tag v${next} && git push origin main --follow-tags`);
