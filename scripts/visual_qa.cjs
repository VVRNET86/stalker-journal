const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright");
const { mkdirSync } = require("node:fs");
const assert = require("node:assert/strict");

const tabs = ["Артефакты", "Достижения", "Журнал", "Статистика", "Настройки"];
const names = ["artifacts", "achievements", "journal", "statistics", "settings"];
const base = process.env.QA_URL || "http://127.0.0.1:4313";
const screenshotDir = "docs/screenshots";
const profile = async (page, session) => {
  const metric = async (name) => (await session.send("Performance.getMetrics")).metrics.find((m) => m.name === name).value;
  const idleTime=Date.now();
  const idleBefore=await metric("TaskDuration");
  await page.waitForTimeout(3500);
  const idleTaskPercent=(await metric("TaskDuration")-idleBefore)*100000/(Date.now()-idleTime);
  const jsHeapMiB=(await metric("JSHeapUsedSize"))/1024**2;
  const before = await metric("TaskDuration");
  const start = Date.now();
  const fps = await page.evaluate(() => new Promise((resolve) => {
    const intervals = [];
    const start = performance.now();
    let prior = start;
    const draw = (time) => {
      intervals.push(time - prior);
      prior = time;
      if (time - start < 2500) requestAnimationFrame(draw);
      else resolve({ fps: intervals.length / ((time - start) / 1000), p95: intervals.sort((a,b)=>a-b)[Math.floor(intervals.length*.95)] });
    };
    requestAnimationFrame(draw);
  }));
  return { ...fps, idleTaskPercent, jsHeapMiB, rendererTaskPercent: (await metric("TaskDuration") - before) * 100000 / (Date.now() - start) };
};

const settings = (level) => ({
  level, layers: { fog: true, particles: true, grain: true, scanlines: true, flicker: level === "high", parallax: false, sound: false }
});

async function run() {
  mkdirSync(screenshotDir,{recursive:true});
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM_BIN,
    args: ["--disable-dev-shm-usage", ...(process.env.CHROMIUM_BIN ? ["--no-sandbox"] : [])]
  });
  try {
    const demo = await browser.newPage();
    const errors=[];
    demo.on("pageerror", error => errors.push(String(error)));
    if(process.env.AXE_PATH)await demo.addInitScript({path:process.env.AXE_PATH});
    await demo.addInitScript(() => localStorage.setItem("lang", "ru"));
    await demo.goto(base);
    await demo.locator(".card").first().waitFor();
    const session=await demo.context().newCDPSession(demo);
    await session.send("Performance.enable");
    const profiles={};
    for (const quality of ["off", "medium", "high"]) {
      await demo.evaluate(s=>localStorage.setItem("effects", JSON.stringify(s)),settings(quality));
      await demo.setViewportSize({width:1280,height:720});
      await demo.reload();
      await demo.locator(".quality-"+quality).waitFor();
      await demo.locator(".card").first().waitFor();
      profiles[quality]=await profile(demo,session);
      if(quality==="medium")continue;
      for (const [width,height] of [[520,680],[1280,720],[1920,1080]]) {
        await demo.setViewportSize({width,height});
        for (let i=0;i<tabs.length;i++) {
          await demo.getByRole("button",{name:tabs[i],exact:true}).click();
          await demo.getByRole("heading",{name:tabs[i],exact:true}).waitFor();
          await demo.waitForTimeout(370);
          assert.ok(await demo.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),`overflow at ${width} on ${tabs[i]}`);
          await demo.screenshot({path:`${screenshotDir}/${quality}-${width}-${names[i]}.png`,fullPage:true});
          if (process.env.AXE_PATH && width===1280) {
            const violations=await demo.evaluate(async()=> (await axe.run(document,{runOnly:["wcag2a","wcag2aa","wcag21a","wcag21aa"]})).violations.map(v=>[v.id,v.nodes.map(n=>n.target)]));
            assert.deepEqual(violations,[],`accessibility at ${quality} on ${tabs[i]}`);
          }
        }
      }
    }
    console.log(JSON.stringify(profiles,null,2));
    await demo.emulateMedia({reducedMotion:"reduce"});
    await demo.locator(".quality-low.reduced").waitFor();
    await demo.getByRole("button",{name:"Артефакты",exact:true}).click();
    await demo.keyboard.press("Tab");
    await demo.locator(".card-open").first().focus();
    await demo.keyboard.press("Enter");
    await demo.getByRole("dialog").waitFor();
    await demo.keyboard.press("Escape");
    await demo.getByRole("dialog").waitFor({state:"hidden"});
    await demo.getByRole("button",{name:"Журнал",exact:true}).click();
    await demo.getByRole("button",{name:"Добавить демоснимок"}).click();
    await demo.locator(".find-toast").filter({hasText:"Искра"}).waitFor();
    assert.deepEqual(errors,[]);

    const game=await browser.newPage();
    const input = {
      reports: { "synthetic.sav": { kind:"kraken", details:{ identifiers:["EArtifactJellyFish"], decoded_size:140, marker:190, sections:[] }}},
      icons: {EArtifactJellyFish:"a".repeat(64)+".png"}
    };
    await game.addInitScript((fixture)=>{
      const callbacks = new Map(); let id=0;
      const status={active:{root:"C:/Fixture",store:"Steam"},options:[],cache:"cache",report:{icons:fixture.icons,missing:[],containers:[],first_error:null}};
      window.isTauri=true;
      window.scanRequests=[];
      window.imageRequests=0;
      window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener(){}};
      window.__TAURI_INTERNALS__={
        metadata:{currentWindow:{label:"main"}},
        transformCallback(fn){callbacks.set(++id,fn);return id},
        convertFileSrc(){window.imageRequests++;return "/qa-generated.png"},
        async invoke(name,args){
          if (name==="screen") return {source:{demo:false,folder:"C:/Fixture",status:"ready",reports:fixture.reports},journal:{run:"",runs:[],saves:0,finds:[]}};
          if(name==="scan_icons"){window.scanRequests.push(args.ids);return status}
          if(name==="asset_status") return status;
          if(name==="plugin:event|listen")return 1;
          return undefined;
        }
      };
    },input);
    await game.route("**/qa-generated.png",r=>r.fulfill({contentType:"image/png",body:Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jM8sAAAAASUVORK5CYII=","base64")}));
    await game.goto(base);
    await game.getByRole("heading",{name:"???"}).waitFor();
    assert.equal(await game.locator(".card img").count(),0);
    assert.equal(await game.evaluate(()=>window.imageRequests),0);
    await game.getByLabel("Без спойлеров").uncheck();
    await game.locator(".card img").waitFor();
    await game.getByLabel("Без спойлеров").check();
    await game.getByRole("heading",{name:"???"}).waitFor();
    assert.equal(await game.locator(".card img").count(),0);
    console.log("Browser QA passed (screenshots, accessibility if enabled, keyboard, event toast and mocked native spoiler gate)");
  } finally { await browser.close(); }
}
run().catch(error=>{console.error(error);process.exitCode=1});
