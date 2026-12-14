import { unhandled,savedProfiles } from "./layout.ipc"
import "../src/main.tsx"

const scenario = window.name
const pause = () => new Promise(resolve => setTimeout(resolve, 300))
const failures = []
const all = selector => [...document.querySelectorAll(selector)]
const get = (selector, i = 0) => all(selector)[i]
async function click(selector, i = 0) {
  for (let n = 0; n < 6; n++) {
    const ready = get(selector, i)
    if (ready && !ready.disabled) break
    await pause()
  }
  const el = get(selector, i)
  if (!el) failures.push("missing " + selector)
  else el.click()
  await pause()
}

async function measure() {
  await pause()
  if(scenario.startsWith("shot-")){
    const page=scenario.slice(5)
    if(["wardrobe","manager","mods"].includes(page)){
      await click(".rail button",1)
      await click({wardrobe:'[data-topic="skins"]',manager:".resource-manager",mods:'[data-topic="mod"]'}[page])
    }else if(page==="identity")await click(".identity button",1)
    else if(["settings","about","tasks"].includes(page)){
      await click(".rail button",2)
      if(page==="about")await click(".sidebar .side-link",4)
      if(page==="tasks"){await click(".sidebar .side-link",2);await click(".setting-row button")}
    }
    await document.fonts.ready
    await pause()
    const main=get(".main-scroll")
    if(!main||main.scrollWidth>main.clientWidth+1)failures.push("workspace overflow")
    if(page==="wardrobe"&&!get(".skin-grid img"))failures.push("gallery failed")
    parent.report({scenario,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,failures,unhandled:[...unhandled]})
    return
  }
  function input(field,value){
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(field,value)
    field.dispatchEvent(new Event("input",{bubbles:true}))
  }
  async function select(selector,index){
    const el=get(selector)
    if(!el)return failures.push("missing dropdown "+selector)
    el.selectedIndex=index
    el.dispatchEvent(new Event("change",{bubbles:true}))
    await pause()
  }
  if(["bookmarks","datapacks","worlds","savedempty"].includes(scenario)){
    await click(".rail button",1)
    await click('[data-topic="'+{bookmarks:"mod",datapacks:"datapack",worlds:"world",savedempty:"favorites"}[scenario]+'"]')
    if(scenario==="worlds"&&(!get(".page-title h1")?.textContent.includes("世界地图")||!get(".rb-note")?.textContent.includes("CurseForge")||get(".worlds,.target-select,.map-zip,.rb-result")))failures.push("maps must remain empty until authorized")
    if(scenario==="bookmarks"){
      input(get(".rb-search input"),"钠")
      await pause()
      await click(".rb-tools button[type=submit]")
      if(!get(".rb-caption")?.textContent.includes("Sodium"))failures.push("Chinese alias missing")
      await click(".rb-result button.square")
      await click('[data-topic="favorites"]')
      await click(".saved-title")
      if(get(".rb-summary select")?.value!=="match001"||!get(".rb-recommended"))failures.push("recommendation skipped compatible release")
      await click(".rb-summary .primary")
      if(!get("section.rb-detail")?.textContent.includes("fixture.jar"))failures.push("missing file preview")
      await click("section.rb-detail button")
      await click(".rb-detail button")
      await click('[data-topic="mod"]')
      input(get(".rb-search input"),"https://modrinth.com/mod/fixture/version/other002")
      await pause()
      await click(".rb-tools button[type=submit]")
      if(!get(".rb-summary .primary")?.disabled||get(".rb-summary select")?.value!=="other002")failures.push("incompatible link enabled")
      await click(".rb-detail button")
      input(get(".rb-search input"),"https://modrinth.com/mod/fixture/version/missing3")
      await pause()
      await click(".rb-tools button[type=submit]")
      if(!get(".rb-summary .primary")?.disabled||get(".rb-summary select")?.value!==""||
        !get(".rb-detail [role=alert]")?.textContent.includes("手动选择"))failures.push("missing link silently substituted")
      const versions=get(".rb-summary select")
      if(versions){
        await select(".rb-summary select",Array.from(versions.options).findIndex(v=>v.value==="match001"))
        if(get(".rb-summary .primary")?.disabled||get(".rb-summary select")?.value!=="match001")failures.push("manual selection blocked")
      }
    }
    if(scenario==="datapacks"){
      await click(".resource-manager")
      if(get(".management-tabs button[aria-pressed=true]")?.textContent!=="数据包")failures.push("datapack route")
    }
  }
  if(scenario==="rename"||scenario==="editor"){
    // Each menu takes focus. Stagger the two independent iframe scenarios
    // so that one opening cannot close the other before it chooses an item.
    if(scenario==="editor"){await pause();await pause();await pause()}
    await click(".profile-line .more")
    await click(".flyout button",2)
    if(!get(".profile-editor .rt-profile-version")||get('.profile-editor .iconpick,.profile-editor [aria-label="游戏版本"]:not(output)'))
      failures.push("instance version should be read only")
    const name=get('.profile-editor input[placeholder]')
    if(scenario==="rename"&&name){
      input(name,"重名实例")
      await pause();await pause()
      if(savedProfiles.length||!get(".profile-editor [role=alert]"))failures.push("duplicate name error")
      input(name,"我的");input(name,"我的世界");input(name,"生存探索")
      await pause();await pause();await pause()
      if(savedProfiles.length!==1||savedProfiles[0].name!=="生存探索")failures.push("debounced rename")
      await click(".profile-editor .row .soft")
      await select(".profile-editor .game-window-control select",3)
      if(!savedProfiles.at(-1)?.fullscreen||savedProfiles.at(-1)?.inherit)failures.push("automatic settings")
      input(name,"建筑测试")
      await click(".profile-editor button[aria-label='关闭']")
      if(get("dialog")||savedProfiles.at(-1)?.name!=="建筑测试"||get(".pick-profile b")?.textContent!=="建筑测试")failures.push("flush before closing")
      await click(".pick-profile")
    }
  }
  if(scenario==="library"||scenario==="newgame"){
    await click(".rail button",1)
    if(scenario==="library"){
      await click('[data-topic="shader"]')
      if(get(".rb-tabs")||!get(".resource-manager"))failures.push("old installed tab or no manager link")
      await select(".target-select select",2)
      const original=get(".target-select select")?.value
      await click(".resource-manager")
      if(get(".page-title h1")?.textContent!=="资源管理"||get(".management-tabs button[aria-pressed=true]")?.textContent!=="光影包"||
        !get(".rb-installed-tools"))failures.push("resource manager route")
      await select(".target-select select",1)
      const chosen=get(".target-select select")?.value
      await click('[data-topic="shader"]')
      if(get(".target-select select")?.value!==original||get(".sidebar [aria-current=page]")?.textContent!=="光影包")failures.push("manager changed install target")
      await click(".resource-manager")
      if(get(".target-select select")?.value!==chosen)failures.push("manager lost independent choice")
      await click('[data-topic="shader"]')
    }else{
      if(get(".rt-versions-filter")?.textContent.includes("已安装"))failures.push("old installed filter")
      await click(".rt-version-option")
      await click(".rt-install-loaders button",1)
      const name=get(".rt-install-form input[maxlength]")
      if(!name||name.value.includes("26.2")||!get(".rt-profile-version")?.textContent.includes("26.2 Fabric"))failures.push("name and version mixed")
    }
  }
  if (scenario === "quick") await click(".select-item")
  if (scenario === "server") await click(".select-item", 1)
  if (scenario === "instance") await click(".pick-profile")
  if (scenario === "game" || scenario === "mods") await click(".rail button", 1)
  if (scenario === "mods") await click('[data-topic="mod"]')
  const groups={settings:0,performance:1,transfer:2,network:2,check:2,data:3,files:3,about:4}
  if(scenario in groups){
    await click(".rail button",2)
    if(groups[scenario])await click(".sidebar .side-link",groups[scenario])
    if(get("button.rt-hint,.prefs .lucide-info,.prefs .lucide-circle-help"))failures.push("obsolete help icon")
  }
  if(scenario==="community"){
      await click(".rail button",1)
      await click('[data-topic="schematics"]')
      if(!get('.resource-manager[aria-current=page]')||!get(".schematics")||get('.management-tabs button[aria-pressed=true]')?.textContent!=="投影"||all(".target-select").length!==1)failures.push("schematic shortcut")
      for(const i of [1,2,0]){
        await click(".management-tabs button",i)
        if(!get(".rb-installed-tools")||get(".rb-tabs")||get(".management-tabs button",i)?.getAttribute("aria-pressed")!=="true")
          failures.push("bad community manager "+i)
      }
      if(!get(".managed-mods .rb-empty")||get(".managed-mods .rb-search,.managed-mods select")||
         get(".managed-mods")?.textContent.includes("检查更新"))failures.push("empty mod actions")
    }
  if(scenario in groups){
    if(scenario==="files")await click(".data-tabs button",1)
    if(scenario==="about"&&get(".target-select"))failures.push("unnecessary instance selector")
    if(scenario==="network"||scenario==="transfer"){
      await click(".setting-row button",0)
      if(!get("dialog.drawer")||get(".rt-downloads")||get("dialog").textContent.includes("修复"))failures.push("mixed task and repair pages")
      await click("dialog .dialog-head button")
    }
    if(scenario==="network"){
      const cacheIndex=all(".setting-row").findIndex(el=>el.textContent.includes("社区下载缓存"))
      const button=".setting-row button"
      await click(button,cacheIndex)
      await click(button,cacheIndex+1)
      if(!get("dialog")?.textContent.includes("2 KiB")&&!get("dialog")?.textContent.includes("2.0 KiB"))failures.push("missing cache scope")
      await click("dialog .end button")
      if(!get(button,cacheIndex+1)?.textContent.includes("清理缓存"))failures.push("cache cancellation")
      await click(button,cacheIndex+1)
      await click("dialog .end button",1)
      if(!get(".setting-row",cacheIndex).textContent.includes("0 B"))failures.push("cache clean")
        const mirror='[role="switch"][aria-label="BMCLAPI 备用源"]'
        if(get(mirror)?.getAttribute("aria-checked")!=="false")failures.push("mirror must be opt-in")
        await click(mirror)
        if(get(mirror)?.getAttribute("aria-checked")!=="true")failures.push("mirror enable")
        await click(mirror)
        if(get(mirror)?.getAttribute("aria-checked")!=="false")failures.push("mirror disable")
    }
    if(scenario==="check")await click(".setting-row button",1)
    if(scenario==="performance"){
      const sel=get(".game-window-control select")
      if(!sel||sel.options.length!==4)failures.push("game window choices")
      else{
        sel.value="fullscreen"
        sel.dispatchEvent(new Event("change",{bubbles:true}))
        await pause()
        if(sel.value!=="fullscreen"||!all(".setting-row .grow p").some(p=>p.textContent.includes("全屏")))failures.push("fullscreen preference")
      }
    }
  }
  if(scenario==="quick"||scenario==="skin"||scenario==="empty"){
    await pause()
    const model=()=>get(".player-model")
    const snapshot=()=>model()?.toDataURL()
    // Edge's virtual clock can finish several setTimeouts before it presents
    // even one frame. Sample after the renderer's scheduled draw.
    const painted=()=>new Promise(resolve=>requestAnimationFrame(resolve))
    await document.fonts.ready
    for(let tries=0;tries<30;tries++){
      await painted()
      const c=model()
      if(c&&c.width===Math.round(c.clientWidth*devicePixelRatio)&&c.height===Math.round(c.clientHeight*devicePixelRatio)
         &&c.getContext("2d").getImageData(c.width>>1,c.height>>1,1,1).data[3])break
      if(tries===29)failures.push("default texture did not finish drawing")
    }
    await painted()
    const original=snapshot()
    const defaultName="史蒂夫"
    if(!original||!model()?.getAttribute("aria-label")?.includes(defaultName))failures.push("missing default skin")
    if(scenario==="skin"&&original){
      const dimension=()=>[model().width,model().height].join("x")
      const baseline=dimension()
      const context=model().getContext("2d")
      const paint=context.putImageData
      let idlePaints=0
      context.putImageData=function(...args){idlePaints++;return paint.apply(this,args)}
      try{
        window.dispatchEvent(new Event("resize"))
        await painted()
        await painted()
        if(dimension()===baseline&&idlePaints)failures.push("identical skin redrawn while idle")
      }finally{delete context.putImageData}
      // Synthetic events have no native active pointer. Stub only that browser
      // primitive, and exercise the real React drag and double-click handlers.
      const el=model()
      let captured=0
      el.setPointerCapture=id=>{captured=id}
      const drag=(type,x,y)=>el.dispatchEvent(new PointerEvent(type,{bubbles:true,pointerId:7,isPrimary:true,button:0,clientX:x,clientY:y}))
      drag("pointerdown",10,25);drag("pointermove",10,65);drag("pointerup",10,65)
      await painted()
      if(snapshot()!==original)failures.push("vertical movement changed skin")
      drag("pointerdown",10,25);drag("pointermove",97,65);drag("pointerup",97,65)
      delete el.setPointerCapture
      await painted()
      if(captured!==7||snapshot()===original)failures.push("drag did not rotate "+captured+" "+baseline+" "+dimension())
      const rotated=snapshot()
      el.dispatchEvent(new MouseEvent("dblclick",{bubbles:true}))
      for(const key of ["Home","ArrowUp"])el.dispatchEvent(new KeyboardEvent("keydown",{key,bubbles:true}))
      await painted()
      if(snapshot()!==rotated||get(".skin-turn"))failures.push("unexpected tilt or reset")
      model().dispatchEvent(new KeyboardEvent("keydown",{key:"ArrowLeft",bubbles:true}))
      await painted()
      if(snapshot()===rotated)failures.push("skin did not rotate")
      model().dispatchEvent(new KeyboardEvent("keydown",{key:"ArrowRight",bubbles:true}))
      await painted()
      if(snapshot()!==rotated)failures.push("skin did not rotate back")
      await click(".skin-button")
      if(!get(".skin-choices [aria-pressed=true]"))failures.push("missing active skin")
      await click(".skin-picker>.full")
      if(!get(".skin-gallery")||get(".sidebar [aria-current=page]")?.textContent!=="皮肤")failures.push("skin gallery navigation")
      await click(".rail button")
    }
  }
  if (scenario === "transfer") {
    await click(".setting-row button",1)
    await click(".rt-downloads>.row>button")
    await click("dialog .dialog-head button")
    await click(".rail button")
    await click(".rt-download-indicator")
    if(!get("dialog .rt-download-summary")) failures.push("cannot reopen active transfer")
    await click("dialog .dialog-head button")
  }
  await pause()
  await pause()
  const entries = {}
  const modal=["check","editor"].includes(scenario)
  const selectors = [...(modal?[]:[".sidebar"]), ...{
    bookmarks:[".rb-detail .rb-heading",".rb-summary select"],
    datapacks:[".management-tabs",".rb-search"],
    worlds:[".page-title h1",".rb-note"],
    savedempty:[".rb-empty",".target-select"],
    library:[".resource-manager",".target-select select",".rb-search"],
    newgame:[".rt-profile-version",".rt-install-loaders"],
    rename:[".play-heading",".pick-profile"],
    editor:[".profile-editor",".profile-editor .rt-profile-version",".profile-editor .memory-control",".profile-editor button[type=submit]"],
    quick:[".quick-link", ".group-title button", ".pick-profile", ".select-item", ".skin-button", ".launch", ".chosen-target"],
    instance:[".quick-link", ".pick-profile", ".filters button", ".select-item", ".launch"],
    server:[".chosen-target", ".launch", ".ping"],
    game:[".rt-version-option", ".rt-install-search input"],
    mods:[".rb-item", ".rb-search input", ".rb-tools button[type=submit]"],
    settings:[".setting-row", ".setting-row p"],
    skin:[".skin-button",".player-model","#local-player"],
    performance:[".memory-control",".memory-control input[type=range]",".game-window-control select"],
    data:[".data-tabs",".target-select",".worlds"],
    community:[".management-tabs",".rb-installed-tools",".mod-filters"],
    files:[".data-tabs",".setting-row"],
    about:[".setting-row",".panel.list"],
    network:[".setting-row",".reset-line button"],
    check:[".rt-downloads","dialog .dialog-head"],
    transfer:[".rt-download-indicator", ".launch"],
    empty:[".empty-play", ".launch"]
  }[scenario]]
  function check(label, el) {
    if (!el) return failures.push("missing " + label)
    const {left, top, width, height, right, bottom} = el.getBoundingClientRect()
    entries[label] = [left, top, width, height].map(Math.round)
    if (!width || !height || left < -1 || top < -1 || right > innerWidth + 1 || bottom > innerHeight + 1 ||
        !el.contains(document.elementFromPoint(left + width / 2, top + height / 2))) {
      failures.push("not fully visible " + label)
    }
  }
  for (const selector of selectors) check(selector, get(selector))
  const rect=selector=>get(selector)?.getBoundingClientRect()
  if(get(".fold,.expand,.all-downloads"))failures.push("obsolete controls")
  if(get(".desktop").textContent.includes("·"))failures.push("separator in fixture UI")
  if(scenario!=="transfer"&&get(".rt-download-indicator"))failures.push("idle indicator")
  if(scenario==="transfer"){
    const btn=get(".rt-download-indicator")
    if(btn?.textContent||!btn?.getAttribute("aria-label")?.includes("37%")||
       get(".rt-download-ring circle:last-child")?.getAttribute("stroke-dashoffset")!=="63")
      failures.push("expected icon-only download at 37%")
  }
  // UI_SPEC 1.3 caps the sidebar at 238px on large windows.
  const expectedSide=Math.max(198,Math.min(innerWidth*.19,238))
  if(Math.abs(rect(".sidebar").width-expectedSide)>1)failures.push("secondary rail sizing")
  if(get(".drag-zone span")?.textContent!=="RedTick Launcher")failures.push("brand")
  if(get(".pick-profile svg,.iconpick,.empty-play svg,.empty svg"))failures.push("obsolete decorative illustration")
  if(scenario==="instance"&&!get(".play-heading small")?.textContent.includes("26.3-snapshot-3 Fabric 0.20.1"))failures.push("missing instance version")
  for(const select of all("select:not([hidden])")){
    if(!select.clientWidth)continue
    const css=getComputedStyle(select)
    if(css.appearance!=="base-select"||css.borderTopLeftRadius!=="9px")failures.push("unrounded select")
    const label=select.querySelector("selectedcontent")
    if(label&&(!label.textContent||label.getBoundingClientRect().right>select.getBoundingClientRect().right-18))
      failures.push("label obscures select arrow")
  }
  if(!modal&&rect(".launch")){
    check("launch-column",get(".launch-column"))
    check("launch-caption",get(".start-box .explain"))
    const btn=rect(".launch"), caption=rect(".start-box .explain")
    const ratio=rect(".launch-column").width/rect(".workspace").width
    if(btn.bottom+48>innerHeight||btn.bottom>=caption.top||ratio<.9||ratio>1||
       btn.width<300||rect(".workspace").width<380)failures.push("launch button priority or caption")
    if(rect(".skin-pane")?.bottom>rect("#local-player")?.top||get(".skin-turn")||
      getComputedStyle(get(".skin-pane")).borderTopWidth!=="0px")failures.push("skin frame or name")
  }
  if(scenario==="game"||scenario==="mods"){
    if(all(".source-label").map(el=>el.textContent).join()!=="官方资源,社区资源,本地资源"||
       get(".sidebar .side-link").textContent!=="资源管理"||get(".sidebar .side-link",1).textContent!=="游戏下载"||!get(".sidebar .lucide-blocks"))failures.push("resource groups or icon")
    const community=all('[aria-label="社区资源"] .side-link')
    if(community[0]?.textContent!=="收藏资源"||community[1]?.textContent!=="多源搜索")failures.push("community order")
    const search=scenario==="game"?".rt-install-search":".rb-search"
    const input=rect(search+" input"),icon=rect(search+" svg")
    const center=b=>(b.top+b.bottom)/2
    if(Math.abs(center(input)-center(icon))>1||icon.left-input.left<7)failures.push("search icon alignment")
    if(scenario==="mods"&&Math.abs(center(input)-center(rect(".rb-tools button[type=submit]")))>1)
      failures.push("search button alignment")
  }
  if(scenario==="settings"){
    if(all(".sidebar .side-link").length!==6||all(".setting-row").length!==5||!get(".language-choice")||all(".theme-choice button").length!==2)failures.push("settings scope")
    if(get(".prefs .rt-hint,.setting-row [title]")||all(".setting-row p").length!==2)failures.push("duplicate setting help")
  }
  if(!modal)for (const selector of [".rail button", ".sidebar .side-link"]) {
    all(selector).forEach((el, i) => check(selector + i, el))
  }
  const overflow = {}
  for (const selector of ["html", ".app", ".desktop", ".workspace", ".main-scroll", ".sidebar",
    ".launch-column", ".start-box", ".settings", ".rb", ".play-rows"]) {
    const el = get(selector)
    if (!el) continue
    if (el.scrollWidth > el.clientWidth + 1) {
      overflow[selector] = el.scrollWidth - el.clientWidth
      failures.push("horizontal overflow " + selector)
    }
  }
  const cropped = all(".ellipsis, .summary-title, .rb-cut").filter(el => el.clientWidth && el.scrollWidth > el.clientWidth + 1).length
  parent.report({scenario, viewport:[innerWidth, innerHeight], scale:devicePixelRatio,
    entries, overflow, cropped, failures, unhandled:[...unhandled]})
}
void measure()
