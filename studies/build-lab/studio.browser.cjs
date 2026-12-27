const assert = require("node:assert/strict");
const { chromium } = require(process.env.PLAYWRIGHT_PATH || "playwright");
const base = process.env.SITE_URL || "http://127.0.0.1:8000";

(async () => {
  const browser = await chromium.launch({ chromiumSandbox: true, executablePath: process.env.CHROMIUM_PATH });
  try {
    for (const touch of [false, true]) {
      const page = await browser.newPage({
        viewport: touch ? { width: 390, height: 844 } : { width: 1360, height: 896 },
        hasTouch: touch,
        reducedMotion: touch ? "reduce" : "no-preference",
      });
      const errors = [];
      page.on("pageerror", (e) => errors.push(e.message));
      page.setDefaultTimeout(18000);
      await page.goto(`${base}/build/?font=work`);
      const activate = async (locator) => {
        await locator.evaluate((el) => {
          if (el.closest(".bom")) el.scrollIntoView({ block: "center", behavior: "instant" });
        });
        await locator[touch ? "tap" : "click"]();
      };
      const click = (selector) => activate(page.locator(selector).first());
      const part = (name) => activate(page.locator(".node").getByRole("button", { name, exact: true }));
      const complete = () => page.waitForSelector(".scale[aria-busy=false]", { state: "attached" });
      const total = async (value) => {
        assert.equal(await page.locator(".total strong").innerText(), `$${value.toFixed(2)}`);
        assert.match(await page.locator(".checkout").innerText(), new RegExp(String(value)));
      };
      const canvas = page.locator(".viewport > canvas");
      await canvas.waitFor();
      await page.waitForSelector(".signal:not([hidden])");
      await total(229);
      const angle = () => page.locator(".cube").evaluate((el) => el.style.transform);
      const receipt = await page.evaluate(async () => {
        await document.fonts.ready;
        const bom = document.querySelector(".bom"),
          stock = document.querySelector(".stock"),
          drawer = document.querySelector(".additions");
        const rail = document.querySelector(".tree").getBoundingClientRect();
        const box = drawer.getBoundingClientRect();
        const overlap =
          bom.getBoundingClientRect().bottom > box.top &&
          box.left === rail.left &&
          box.width === rail.width &&
          rail.bottom === innerHeight;
        stock.scrollTop = stock.scrollHeight;
        const top = stock.scrollTop,
          independent = top === 0 && stock.scrollHeight === stock.clientHeight && bom.scrollTop === 0;
        bom.scrollTop = bom.scrollHeight;
        const last = bom.lastElementChild.getBoundingClientRect().bottom;
        const accessible = last <= drawer.getBoundingClientRect().top && top === stock.scrollTop;
        stock.scrollTop = bom.scrollTop = 0;
        return [
          overlap,
          independent,
          accessible,
          getComputedStyle(stock).gridTemplateColumns.split(" ").length,
          document.fonts.check('500 14px "IBM Plex Mono"'),
        ];
      });
      assert.deepEqual(receipt, [true, true, true, 2, true]);
      const drawer = page.locator(".additions[data-vaul-drawer]");
      assert.equal(await drawer.locator(".total, select").count(), 0);
      assert.equal(await page.locator(".bom .included dd").count(), 6);
      const snap = async (level) => {
        await page.waitForSelector(`.additions[data-level="${level}"]`);
        await drawer.evaluate((el) => Promise.all(el.getAnimations().map((a) => a.finished)));
      };
      const initialDrawer = await drawer.boundingBox();
      if (touch) {
        const session = await page.context().newCDPSession(page);
        const handle = await page.locator("[data-vaul-handle]").boundingBox();
        const swipe = (type, dy) =>
          session.send("Input.dispatchTouchEvent", {
            type,
            touchPoints: dy === null ? [] : [{ x: handle.x + 60, y: handle.y + 20 + dy }],
          });
        await swipe("touchStart", 0);
        for (let dy = 10; dy <= 90; dy += 10) await swipe("touchMove", -dy);
        await swipe("touchEnd", null);
      } else {
        await page.mouse.move(100, initialDrawer.y + 75);
        await page.mouse.wheel(0, -180);
      }
      await snap(2);
      assert.ok((await drawer.boundingBox()).y < initialDrawer.y);
      const tiles = drawer.locator('.stock .module');
      assert.equal(await tiles.count(), 6);
      assert.ok(await tiles.evaluateAll(nodes => nodes.every(node =>
        getComputedStyle(node).backgroundColor === 'rgba(0, 0, 0, 0)' &&
        node.getBoundingClientRect().bottom <= innerHeight + 1 &&
        node.querySelector('use').getBBox().width > 0)));
      assert.equal(await page.locator(".bom").evaluate((el) => el.scrollTop), 0);
      await click('[aria-label="Lower component drawer"]');
      await snap(1);
      const travel = await page.evaluate(async () => {
        const { scrub, advanceTravel, carriage } = await import("/studies/build-lab/motion.mjs");
        const p = {};
        scrub(p, "sled", false, 0.75);
        const held = advanceTravel(p, [], 100, "sled").travel.sled;
        const released = advanceTravel(p, ["sled"], 16).travel.sled;
        const samples = Array.from({ length: 101 }, (_, i) => carriage(i / 100, false));
        return [
          carriage(held, false),
          carriage(released, false),
          samples.every(([x, y]) => Math.abs(x) < 0.001 || Math.abs(x + 105) < 0.001 || y <= -93.99),
          carriage(0.45, true),
        ];
      });
      assert.ok(Math.abs(travel[0][1] + 70.5) < 0.01 && travel[0][0] === 0);
      assert.ok(travel[1][1] < travel[0][1] && travel[1][1] > -94);
      assert.ok(travel[2]);
      assert.equal(travel[3][1], -174);
      const rect = await canvas.boundingBox();
      const x = rect.x + rect.width / 2,
        y = rect.y + rect.height / 2;
      const signalY = async () => (await page.locator(".signal").boundingBox()).y;
      if (touch) {
        const pin = await page.locator(".signal").boundingBox();
        const x = pin.x + pin.width / 2,
          y = pin.y + pin.height + 24;
        await page.mouse.move(x, y);
        await page.mouse.down();
        await page.mouse.move(x + 65, y, { steps: 4 });
        assert.equal(await page.locator(".viewport").getAttribute("data-service"), "Release to return");
        await page.mouse.move(x + 65, y - 60, { steps: 5 });
        await page.mouse.up();
        await page.locator(".node.chosen small").waitFor();
        assert.match(await page.locator(".node.chosen").innerText(), /Antenna/);
        await total(229);
        await click('[aria-label="Reassemble"]');
        await complete();
      }
      const initial = await angle();
      if (touch) {
        const session = await page.context().newCDPSession(page);
        const gesture = (type, d, delta = 0) =>
          session.send("Input.dispatchTouchEvent", {
            type,
            touchPoints: d
              ? [
                  { id: 1, x: x - d + delta, y },
                  { id: 2, x: x + d + delta, y },
                ]
              : [],
          });
        const before = await signalY();
        await gesture("touchStart", 55);
        await gesture("touchMove", 62, 16);
        await gesture("touchEnd", 0);
        await page.waitForFunction((a) => document.querySelector(".cube").style.transform !== a, initial);
        assert.notEqual(await signalY(), before);
        assert.equal(await page.locator(".part-card").count(), 0);
      } else {
        await page.mouse.move(x, y);
        await page.mouse.wheel(25, 6);
        await page.waitForFunction((a) => document.querySelector(".cube").style.transform !== a, initial);
        const before = await signalY();
        await page.mouse.wheel(0, 120);
        await page.waitForFunction(
          (top) => Math.abs(document.querySelector(".signal").getBoundingClientRect().y - top) > 8,
          before,
        );
      }
      await click(".home");
      await click('[aria-label="Front view"]');
      await page.waitForFunction(
        () => document.querySelector(".cube").style.transform === "rotateX(0rad) rotateY(0rad)",
      );
      await canvas[touch ? "tap" : "click"]({ position: { x: rect.width / 2, y: rect.height * 0.515 } });
      await page.waitForSelector(".screen-tools");
      await click(".film button:nth-child(2)");
      await page.fill(".editing input", "NEW TITLE");
      await click(".back-model");
      await click(".quiet");
      await click("[data-sku=sd128] .card-size button");
      assert.match(await page.locator(".part-card h2").innerText(), /microSD/);
      assert.equal(
        await page
          .locator(".card-size")
          .getByText(/Inspect|each/)
          .count(),
        0,
      );
      await part("Left cell");
      assert.match(await page.locator(".operate").innerText(), /4 steps/i);
      await click(".operate");
      await complete();
      await total(229);
      assert.equal(await page.locator(".node small").count(), 4);
      await part("Base cap");
      await click(".operate");
      await complete();
      assert.equal(await page.locator(".node small").count(), 0);
      await click('[aria-label="Undo"]');
      await complete();
      assert.equal(await page.locator(".node small").count(), 4);
      await click('[aria-label="Redo"]');
      await complete();
      assert.equal(await page.locator(".node small").count(), 0);
      if (touch) await click("[data-offer=battery]");
      else await page.locator("[data-offer=battery]").dragTo(canvas, { steps: 10 });
      await total(269);
      await click("[data-sku=battery] .quantity button:last-child");
      await total(309);
      await click("[data-offer=usb]");
      await total(334);
      await click("[data-offer=large]");
      await total(405);
      await click("[data-sku=shell] .delete");
      await total(346);
      await page.selectOption('[aria-label="New card size"]', "sd512");
      await click('[aria-label="Raise component drawer"]');
      await snap(2);
      await page.waitForFunction(() => document.querySelector('[data-offer=sd512]').getBoundingClientRect().bottom <= innerHeight + 1);
      await click("[data-offer=sd512]");
      await click('[aria-label="Lower component drawer"]');
      await snap(1);
      await total(394);
      await page.selectOption("[data-sku=sd128] select", "sd256");
      await total(404);
      await click("[data-sku=labour] .delete");
      await total(371);
      assert.equal(await page.locator("[data-sku=board] .delete").count(), 0);
      await click(".checkout");
      assert.match(await page.locator("dialog").innerText(), /\$371 USD/);
      const email = new URL(await page.locator("dialog a").getAttribute("href"));
      assert.equal(email.pathname, "alex@arlyon.dev");
      assert.match(email.searchParams.get("body"), /Large shell × 1/);
      assert.match(email.searchParams.get("body"), /\$371 USD/);
      assert.ok(email.searchParams.get("body").includes(page.url()));
      await click("dialog button");
      await click("[data-sku=sd512] .delete");
      await click("[data-sku=sd256] .delete");
      await total(295);
      await page.reload();
      await canvas.waitFor();
      await total(295);
      assert.equal(await page.locator(".card-size").count(), 0);
      await page.goto(`${base}/build/?variant=B&font=work`);
      await canvas.waitFor();
      await page.route("**/build/device/", async (route) => {
        await new Promise((resolve) => setTimeout(resolve, 600));
        await route.continue();
      });
      await click(".signal");
      await page.waitForSelector(".boot");
      assert.equal(await page.locator(".veil").count(), 0);
      await click('[aria-label="Marine"]');
      await page.waitForSelector("iframe.ready", { timeout: 45000 });
      const app = page.frameLocator("iframe").locator("#device-scroll");
      assert.deepEqual(
        await app.evaluate((el) => [
          getComputedStyle(el).getPropertyValue("--accent").trim(),
          getComputedStyle(el).fontFamily,
        ]),
        await page.evaluate(() => [
          getComputedStyle(document.documentElement).getPropertyValue("--accent").trim(),
          getComputedStyle(document.body).fontFamily,
        ]),
      );
      await click(".intro button");
      await page.locator("iframe").waitFor({ state: "detached" });
      await page.keyboard.press("ArrowRight");
      assert.equal(await page.locator('.page').getAttribute('data-study'), 'A');
      await page.goto(`${base}/studies/build-lab/?variant=A`);
      await canvas.waitFor();
      for (const variant of ["B", "C"]) {
        await page.keyboard.press("ArrowRight");
        await page.waitForSelector(`[data-study=${variant}] .viewport canvas`);
        await click(".film button:first-child");
        await click(".return");
        await click("main .buy");
        await click("dialog button");
      }
      assert.deepEqual(errors, []);
      await page.close();
      console.log(
        `PASS ${touch ? "touch" : "desktop"}: orbit, zoom, screen, service history, estimate, firmware theme, B/C`,
      );
    }
  } finally {
    await browser.close();
  }
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
