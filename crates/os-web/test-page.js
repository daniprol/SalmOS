// Opens the demo in the Chrome of this computer and waits until SalmOS has drawn its first picture:
//
//   npm install --no-save playwright-core && node crates/os-web/test-page.js http://127.0.0.1:8000/
"use strict";
const { chromium } = require("playwright-core");

async function test(address) {
  const browser = await chromium.launch({ channel: "chrome" });
  const page = await browser.newPage();
  page.on("console", (line) => console.log(line.text()));
  page.on("pageerror", (error) => console.log(error.stack));
  await page.goto(address);
  // The buttons of the examples appear together with the picture.
  await page.getByRole("button", { name: "Split trip costs" }).waitFor({ timeout: 60_000 });
  await browser.close();
}

test(process.argv[2]).catch((error) => {
  console.error(error);
  process.exit(1);
});
