import fs from "node:fs";

const repo = process.env.GITHUB_REPOSITORY;
if (!repo || !repo.includes("/")) {
  console.error("GITHUB_REPOSITORY is required (owner/repo).");
  process.exit(1);
}

const configPath = "src-tauri/tauri.conf.json";
const config = JSON.parse(fs.readFileSync(configPath, "utf8"));
const tag = process.env.GITHUB_REF_NAME;
const refType = process.env.GITHUB_REF_TYPE;

if (refType === "tag" && tag && tag !== `v${config.version}`) {
  console.error(`Tag ${tag} does not match app version v${config.version}.`);
  process.exit(1);
}

config.plugins = config.plugins || {};
config.plugins.updater = config.plugins.updater || {};
config.plugins.updater.endpoints = [
  `https://github.com/${repo}/releases/latest/download/latest.json`,
];

fs.writeFileSync(configPath, `${JSON.stringify(config, null, 2)}\n`);
console.log(`Updater endpoint set to https://github.com/${repo}/releases/latest/download/latest.json`);
