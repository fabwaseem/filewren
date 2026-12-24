// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
// Downloads PDFium and the language files for text recognition from their own projects and checks every one
// against a pinned SHA-256. Nothing is kept that does not match. Run: node tools/fetch.mjs [platform]
// Platforms: win32-x64, linux-x64, darwin-arm64, darwin-x64. The default is this computer.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..", "src-tauri", "resources");
const PDFIUM = "chromium%2F8179";
const pdfium = {
  "win32-x64": ["win-x64", "836a77c9053f624839c66010cddea7b675628a36b8831d2330178bb169d241b6", "bin/pdfium.dll"],
  "linux-x64": ["linux-x64", "b4766a6bf2856efbcc6c3cc7d6ae9022bdc6bb36ddc1acdd92d1f1873f773f4b", "lib/libpdfium.so"],
  "darwin-arm64": ["mac-arm64", "44b7c6f55dd33454d0909728bd0adf6c86a8e141b36f07a6b6f50e228e1dfb46", "lib/libpdfium.dylib"],
  "darwin-x64": ["mac-x64", "b29bbfe37efcad5b443fa3556c0485ec96fc1992d5b19d84df49d48fbed1d0d2", "lib/libpdfium.dylib"],
};
// github.com/tesseract-ocr/tessdata_fast at this commit
const TESSDATA = "87416418657359cb625c412a48b6e1d6d41c29bd";
const languages = {
  deu: "19d219bbb6672c869d20a9636c6816a81eb9a71796cb93ebe0cb1530e2cdb22d",
  eng: "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2",
  fra: "ced037562e8c80c13122dece28dd477d399af80911a28791a66a63ac1e3445ca",
  ita: "b8f89e1e785118dac4d51ae042c029a64edb5c3ee42ef73027a6d412748d8827",
  nld: "ced0e5e046a84c908a6aa7accbef9a232c4a5d9a8276691b81c6ee64d02963f6",
  pol: "c4476cdbc0e33d898d32345122b7be1cbf85ace15f920f06c7714756e1ef79b2",
  por: "c4932b937207a9514b7514d518b931a99938c02a28a5a5a553f8599ed58b7deb",
  spa: "6f2e04d02774a18f01bed44b1111f2cd7f3ba7ac9dc4373cd3f898a40ea6b464",
};

const sha = (data) => createHash("sha256").update(data).digest("hex");

async function get(url, want) {
  let why;
  for (let i = 0; i < 4; i++) {
    try {
      const r = await fetch(url);
      if (!r.ok) throw new Error(`${r.status} ${r.statusText}`);
      const data = Buffer.from(await r.arrayBuffer());
      if (sha(data) === want) return data;
      why = new Error(`${url} does not match its pinned SHA-256: ${sha(data)}`);
    } catch (e) {
      why = e;
    }
    await new Promise((r) => setTimeout(r, 2000 * (i + 1)));
  }
  throw why;
}

const platform = process.argv[2] ?? `${process.platform}-${process.arch}`;
const lib = pdfium[platform];
if (!lib) throw new Error(`No PDFium is pinned for ${platform}. Known: ${Object.keys(pdfium).join(", ")}`);

const dir = join(root, "pdfium");
mkdirSync(dir, { recursive: true });
const name = lib[2].split("/").pop();
const mark = join(dir, `${name}.from`);
const from = `${lib[0]} ${lib[1]}`;
if (!existsSync(join(dir, name)) || !existsSync(mark) || readFileSync(mark, "utf8") !== `${from} ${sha(readFileSync(join(dir, name)))}`) {
  const data = await get(`https://github.com/bblanchon/pdfium-binaries/releases/download/${PDFIUM}/pdfium-${lib[0]}.tgz`, lib[1]);
  const tmp = mkdtempSync(join(dir, ".unpack-"));
  writeFileSync(join(tmp, "pdfium.tgz"), data);
  // Relative names, because the tar of Git for Windows takes "C:" for a computer.
  execFileSync("tar", ["-xzf", "pdfium.tgz", lib[2]], { cwd: tmp });
  renameSync(join(tmp, lib[2]), join(dir, name));
  rmSync(tmp, { recursive: true });
  writeFileSync(mark, `${from} ${sha(readFileSync(join(dir, name)))}`);
}
console.log(`PDFium for ${platform}: ready`);

const words = join(root, "tessdata");
mkdirSync(words, { recursive: true });
for (const [code, want] of Object.entries(languages)) {
  const to = join(words, `${code}.traineddata`);
  if (existsSync(to) && sha(readFileSync(to)) === want) continue;
  writeFileSync(to, await get(`https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/${TESSDATA}/${code}.traineddata`, want));
}
console.log(`${Object.keys(languages).length} languages: ready`);
