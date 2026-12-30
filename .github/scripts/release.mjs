import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";

const { version } = JSON.parse(readFileSync("package.json", "utf8"));
const tag = `v${version}`;
const dryRun = process.env.GITHUB_EVENT_NAME === "workflow_dispatch" && process.env.GITHUB_REF === "refs/heads/main";
if (!dryRun && process.env.GITHUB_REF_NAME !== tag) throw new Error(`Expected tag ${tag}`);
const stable = !version.includes("-");
const [mode, directory, target] = process.argv.slice(2);
const out = resolve(directory);
const app = "Cliparo_aarch64.app.tar.gz";
const dmg = `Cliparo_${version}_aarch64.dmg`;
const exe = `Cliparo_${version}_x64-setup.exe`;
const msi = `Cliparo_${version}_x64_en-US.msi`;

function stage(file, name = basename(file)) {
  const packagePath = resolve(process.env.CARGO_TARGET_DIR || "src-tauri/target", target, "release/bundle", file);
  if (name !== dmg) {
    execFileSync("cargo", [
      "test", "--manifest-path", "src-tauri/Cargo.toml", "--lib", "--locked",
      "updater::tests::signed_release_package", "--", "--ignored", "--exact",
    ], { stdio: "inherit", env: { ...process.env, CLIPARO_TEST_PACKAGE: packagePath } });
    copyFileSync(`${packagePath}.sig`, join(out, `${name}.sig`));
  }
  copyFileSync(packagePath, join(out, name));
}

function asset(name) {
  if (!statSync(join(out, name)).size) throw new Error(`Empty artifact: ${name}`);
  const signature = readFileSync(join(out, `${name}.sig`), "utf8").trim();
  if (!signature) throw new Error(`Missing signature: ${name}`);
  const url = `https://github.com/${process.env.GITHUB_REPOSITORY}/releases/download/${tag}/${name}`;
  return { url, signature };
}

if (mode === "stage") {
  mkdirSync(out, { recursive: true });
  if (target === "aarch64-apple-darwin") {
    stage("macos/Cliparo.app.tar.gz", app);
    stage(`dmg/${dmg}`);
  } else if (target === "x86_64-pc-windows-msvc") {
    stage(`nsis/${exe}`);
    if (stable) stage(`msi/${msi}`);
  } else {
    throw new Error(`Unknown target: ${target}`);
  }
} else if (mode === "manifest") {
  if (!statSync(join(out, dmg)).size) throw new Error("Empty disk image");
  const mac = asset(app);
  const nsis = asset(exe);
  if (stable) {
    const platforms = {
      "darwin-aarch64": mac,
      "windows-x86_64": nsis,
      "windows-x86_64-nsis": nsis,
      "windows-x86_64-msi": asset(msi),
    };
    const manifest = { version, pub_date: new Date().toISOString(), platforms };
    writeFileSync(join(out, "latest.json"), JSON.stringify(manifest, null, 2) + "\n");
  }
} else {
  throw new Error("Expected stage or manifest");
}
