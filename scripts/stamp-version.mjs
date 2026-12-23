// Writes $RELEASE_VERSION into the three places that carry the version.
import fs from "node:fs";

const version = process.env.RELEASE_VERSION;
if (!/^\d+\.\d+\.\d+$/.test(version ?? "")) throw new Error(`Bad RELEASE_VERSION: ${version}`);

for (const file of ["package.json", "src-tauri/tauri.conf.json"]) {
  const json = JSON.parse(fs.readFileSync(file, "utf8"));
  json.version = version;
  fs.writeFileSync(file, JSON.stringify(json, null, 2) + "\n");
}
const cargo = fs.readFileSync("Cargo.toml", "utf8");
fs.writeFileSync("Cargo.toml", cargo.replace(/^version = ".*"$/m, `version = "${version}"`));
