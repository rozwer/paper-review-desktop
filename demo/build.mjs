// Run node demo/build.mjs from the repo root. Publish dist/site as the Pages root.
import {readFileSync, writeFileSync, mkdirSync, copyFileSync} from "node:fs";
const read = path => readFileSync(path, "utf8");
const sample = JSON.parse(read("demo/sample.json"));
const messages = JSON.parse(read("src/messages.json"));
const labels = {
  ja: ["デモ", "最初に戻す", "変更を破棄して最初の3件に戻しますか？", "このタブに保存", "アプリを入手", "「指摘」を押して本文をなぞると、コメントを書けます。", "本文とコメントを含む依頼文をコピーして、AIに貼り付けます。"],
  en: ["Demo", "Reset", "Discard changes and restore the three original comments?", "Saved in this tab", "Get the app", "Tap Mark, then drag across text to comment.", "Copy the prompt with the sample text and comments into your AI chat."],
  "zh-Hans": ["演示", "重置", "放弃改动并恢复最初的三条评论？", "保存在此标签页", "下载应用", "点按「批注」，再拖动选择文字并评论。", "复制含示例正文和评论的提示词，粘贴到 AI 对话中。"],
  "zh-Hant": ["示範", "重設", "捨棄變更並還原最初的三則留言？", "儲存在此分頁", "下載應用程式", "點一下「註解」，再拖曳選取文字並留言。", "複製含範例正文與留言的提示詞，貼到 AI 對話中。"],
};
const repo = "https://github.com/rozwer/paper-review-desktop";
mkdirSync("dist/site", {recursive:true});
copyFileSync("demo/page.png", "dist/site/page.png");
copyFileSync("docs/reviewed.pdf", "dist/site/reviewed.pdf");
writeFileSync("dist/site/.nojekyll", "");
for (const [lang,strings] of Object.entries(messages)) {
  const [demo,reset,confirmReset,autosave,download,mobileHint,aiIntro] = labels[lang];
  const ui = {...strings, lang, demo, reset, confirmReset, autosave, download, mobileHint, aiIntro};
  let html = read("src/index.html");
  function replace(marker, value) {
    if (!html.includes(marker)) throw new Error("Missing template marker "+marker);
    html = html.replace(marker, () => value);
  }
  replace("<title>Paper Review</title>", "<title>Paper Review · {{demo}}</title>");
  replace("</style>", read("demo/demo.css")+"\n</style>");
  replace("<!-- documents -->", '<option>'+sample.doc+'</option>');
  replace('<header class="topbar">', `
    <div class="demo-bar">
      <strong>Paper Review · {{demo}}</strong>
      <span class="desktop-guide">{{hint}}</span>
      <span class="mobile-guide">{{mobileHint}}</span>
      <button id="resetDemo" class="btn">{{reset}}</button>
      <button class="btn btn-primary" id="getApp">{{download}}</button>
    </div>
    <dialog id="downloads" aria-labelledby="downloadTitle">
      <h2 id="downloadTitle">{{download}}</h2>
      <a class="btn btn-primary" href="${repo}/releases/latest/download/Paper-Review-Windows-x64.zip">Windows · x64 ↓</a>
      <a class="btn btn-primary" href="${repo}/releases/latest/download/Paper-Review-macOS-arm64.zip">Mac · Apple Silicon ↓</a>
      <a class="btn" href="reviewed.pdf" download="Paper-Review-Sample.pdf">{{demo}} PDF ↓</a>
      <a class="btn" href="${repo}" target="_blank" rel="noopener">GitHub ↗</a>
      <div class="dialog-actions"><button class="btn" data-close>{{close}}</button></div>
    </dialog>
    <header class="topbar">`);
  replace('href="/api/software" download="paper-review-source.zip"', 'href="'+repo+'/tree/main/demo" target="_blank" rel="noopener"');
  // Use the actual editor, selection, comments and dialogs with a per-tab store.
  replace('img.src = `/api/page?doc=${encodeURIComponent(state.doc)}&page=${pg.index}&v=${state.mtime}`;', 'img.src = "page.png";');
  const apiStart = html.indexOf("async function api(");
  const apiEnd = html.indexOf("async function loadDocument(",apiStart);
  if (apiStart < 0 || apiEnd < 0) throw new Error("Missing API boundary");
  html = html.slice(0,apiStart)+html.slice(apiEnd);
  replace('if (remote) docSelect.disabled = true;', read("demo/demo.js"));
  replace('const previous = sessionStorage.getItem("selectedPDF");', 'const previous = null;');
  html = html.replace(/{{(\w+)}}/g, (_,k) => {
    if (!(k in ui)) throw new Error(k);
    return ui[k];
  });
  const json = obj => JSON.stringify(obj).replaceAll("<","\\u003c");
  replace("/* messages */ null", json(ui));
  replace("/* sample */ null", json(sample));
  writeFileSync("dist/site/"+(lang === "ja" ? "index" : lang)+".html", html);
}
