const sample = /* sample */ null;
const storageKey = "paper-review.sample.v1";
let rows = JSON.parse(sessionStorage.getItem(storageKey)) ?? sample.comments;
const timestamp = () => new Date().toISOString().slice(0,19);
const id = () => crypto.randomUUID().slice(0,8);

byId("getApp").onclick = () => byId("downloads").showModal();
byId("resetDemo").onclick = () => {
  if (!confirm(ui.confirmReset)) return;
  sessionStorage.removeItem(storageKey);
  location.reload();
};
languageMenu.onchange = () => {
  if ([...document.querySelectorAll("#draftText,.reply-form input")].some(el=>el.value.trim())
      && !confirm(ui.unsaved)) { languageMenu.value = language; return; }
  location.replace(languageMenu.value === "ja" ? "index.html" : languageMenu.value+".html");
};

function reviewData() {
  return {version:1, pages:sample.article, comments:rows.map(c=>({
    id:c.id, number:c.number, page:c.page, quote:c.quote, text:c.text,
    author:c.ai ? "ai" : "local", positive:c.positive, resolved:c.resolved, replies:c.replies,
    boxes:c.selection_rects?.length ? c.selection_rects : [[c.x,c.y,c.w,c.h]]
  }))};
}
byId("aiBtn").onclick = () => {
  byId("aiName").textContent = sample.doc+" · "+fmt(ui.openCount,rows.filter(c=>!c.positive && !c.resolved).length);
  byId("aiBrief").value = [ui.review1,ui.review3,
    JSON.stringify({version:1,suggestions:[{page:1,quote:ui.quoteExample,text:ui.commentExample}]}),
    JSON.stringify(reviewData(),null,2)].join("\n\n");
  byId("aiInput").value = "";
  problem(aiDialog);
  aiDialog.showModal();
  byId("aiBrief").scrollTop = 0;
};

function proposal(s) {
  const clean = str => str.replace(/\s/g,"");
  const text = pageLines.get(1).map(line=>line.t).join("");
  const quote = typeof s?.quote === "string" && clean(s.quote);
  const start = quote ? text.indexOf(quote) : -1;
  if (s?.page !== 1 || typeof s.text !== "string" || !s.text.trim() ||
      start < 0 || text.lastIndexOf(quote) !== start) throw Error(ui.invalidJson);
  const range = textSelection(1,start,start+quote.length-1);
  return {...range,text:s.text.trim(),positive:s.positive===true,ai:true};
}

async function api(url, opts={}) {
  const {pathname,searchParams} = new URL(url,location.href);
  const data = JSON.parse(opts.body || "{}");
  if (pathname === "/api/doc") return {pages:sample.pages,mtime:0.001,source:null};
  if (pathname === "/api/text") return structuredClone(sample.lines);
  if (pathname === "/api/ai") return reviewData();
  if (pathname === "/api/quote") {
    const [x,y,w,h] = ["x","y","w","h"].map(k=>Number(searchParams.get(k)));
    const quote = sample.lines.map(line=>Array.from(line.t).filter((_,i)=>{
      const [l,t,r,b] = line.c[i];
      return (l+r)/2 >= x && (l+r)/2 <= x+w && (t+b)/2 >= y && (t+b)/2 <= y+h;
    }).join("")).filter(Boolean).join("\n");
    return {quote};
  }
  if (pathname === "/api/comments" && !opts.method) return structuredClone(rows);

  const next = structuredClone(rows);
  function add(draft) {
    const rects = draft.selection ? textSelection(1,draft.selection[0],draft.selection[1]-1).rects : [];
    const row = {...draft,doc:sample.doc,id:id(),number:Math.max(0,...next.map(c=>c.number))+1,
      selection_rects:rects,disp_rects:rects,replies:[],resolved:false,created_at:timestamp()};
    next.push(row);
    return row;
  }
  let result;
  if (pathname === "/api/comments") {
    result = add(data);
  } else if (pathname === "/api/comments/resolve") {
    for (const c of next) if (data.ids.includes(c.id) && !c.positive) c.resolved = true;
    result = {resolved:data.ids.length};
  } else if (pathname === "/api/ai/propose") {
    if (data?.version !== 1 || !Array.isArray(data.suggestions) || !data.suggestions.length)
      throw Error(ui.invalidJson);
    data.suggestions.map(proposal).forEach(add);
    result = {added:data.suggestions.length};
  } else {
    const [,resource,collection,key,action] = pathname.split("/");
    const row = next.find(c=>c.id===key);
    if (resource!=="api" || collection!=="comments" || !row) throw Error(ui.failed);
    if (opts.method==="DELETE") next.splice(next.indexOf(row),1);
    else if (action==="reply") row.replies.push({id:id(),text:data.text,created_at:timestamp()});
    else if ("resolved" in data) row.resolved = data.resolved;
    else {
      const item = data.reply_id ? row.replies.find(r=>r.id===data.reply_id) : row;
      item.text = data.text;
      item.edited_at = timestamp();
      if (data.positive !== undefined) {
        row.positive = data.positive;
        if (row.positive) row.resolved = false;
      }
    }
    result = row;
  }
  sessionStorage.setItem(storageKey,JSON.stringify(next));
  rows = next;
  return structuredClone(result);
}
