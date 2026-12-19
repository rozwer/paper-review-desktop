use super::*;
use std::time::UNIX_EPOCH;
pub fn stamp(p: &Path) -> Result<f64> {
    Ok(p.metadata()?
        .modified()?
        .duration_since(UNIX_EPOCH)?
        .as_secs_f64())
}
pub fn folder(p: &Path) -> PathBuf {
    p.with_file_name(format!(
        "{}.review",
        p.file_name().unwrap().to_string_lossy()
    ))
}
pub fn source(p: &Path) -> Option<PathBuf> {
    let dir = folder(p).join("source");
    let key = fs::read_to_string(dir.join("current")).ok()?;
    if key.len() != 32 || !key.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    fs::read_dir(dir.join(key))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| matches!(ext(p).as_str(), "tex" | "pptx") && p.is_file())
}
pub fn bounds(boxes: &[[f64; 4]]) -> [f64; 4] {
    let (mut l, mut t, mut r, mut b) = (1_f64, 1_f64, 0_f64, 0_f64);
    for &[x, y, w, h] in boxes {
        l = l.min(x);
        t = t.min(y);
        r = r.max(x + w);
        b = b.max(y + h)
    }
    [l, t, (r - l).min(1.), (b - t).min(1.)]
}
pub struct Review {
    pub lang: Locale,
    pub path: PathBuf,
    pub key: String,
    pub dir: PathBuf,
    pub mtime: f64,
    pub idx: pdf::Index,
    pub rows: Vec<Value>,
    pub cache: std::collections::HashMap<usize, Vec<u8>>,
}
impl Review {
    pub fn open(path: &Path, lang: Locale) -> Result<Self> {
        let key = filename(path)?;
        let mtime = stamp(path)?;
        let idx = pdf::Index::read(path)?;
        ensure!(!idx.pages.is_empty(), "PDFが空です");
        let dir = folder(path);
        let mut r = Self {
            lang,
            path: path.into(),
            key,
            dir,
            mtime,
            idx,
            rows: vec![],
            cache: Default::default(),
        };
        if !r.file().is_file() {
            r.rows = pdf::import(path, mtime)?;
            if !r.rows.is_empty() {
                r.save()?
            }
        } else {
            r.reload()?
        }
        Ok(r)
    }
    pub fn file(&self) -> PathBuf {
        self.dir.join("review_comments.json")
    }
    pub fn rev(&self) -> String {
        self.file()
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos().to_string())
            .unwrap_or_default()
    }
    pub fn reload(&mut self) -> Result<()> {
        if stamp(&self.path)? != self.mtime {
            *self = Self::open(&self.path, self.lang)?;
            return Ok(());
        }
        if self.file().exists() {
            let rows: Vec<Value> = serde_json::from_slice(&fs::read(self.file())?)?;
            for r in &rows {
                ensure!(
                    r["doc"] == self.key
                        && valid_id(string(r, "id")?)
                        && r["number"].is_u64()
                        && r["page"].is_u64()
                        && r["replies"].is_array()
                        && r["text"].is_string(),
                    "レビューの形式が違います"
                );
            }
            self.rows = rows;
        }
        Ok(())
    }
    pub fn snap(&self, id: &str) -> PathBuf {
        self.dir.join("snaps").join(format!("{id}.png"))
    }
    fn snapshot(&self, row: &Value) -> Result<()> {
        let p = row["page"].as_u64().unwrap() as usize;
        let img = pdf::render(&self.path, p)?;
        let (w, h) = (img.width() as f64, img.height() as f64);
        let [x, y, dx, dy] = box4(&json!([row["x"], row["y"], row["w"], row["h"]]))?;
        let l = (x - (0.40 - dx).max(0.) / 2. - 0.04).max(0.) * w;
        let t = (y - 0.034).max(0.) * h;
        let width = ((dx + 0.08).max(0.48) * w).min(w - l);
        let height = ((dy + 0.068) * h).min(h - t);
        let crop = img.crop_imm(l as _, t as _, width as _, height as _);
        fs::create_dir_all(self.dir.join("snaps"))?;
        fs::write(self.snap(string(row, "id")?), pdf::png(&crop)?)?;
        Ok(())
    }
    pub fn save(&self) -> Result<()> {
        ensure!(stamp(&self.path)? == self.mtime, "原稿が更新されました");
        fs::create_dir_all(&self.dir)?;
        let file = self.file();
        let tmp = self.dir.join(format!("{}.tmp", id(16)));
        fs::write(&tmp, serde_json::to_vec_pretty(&self.rows)?)?;
        fs::rename(tmp, file)?;
        let lang = self.lang;
        let mut md = format!("# {}\n", lang["reviewTitle"].replace("{0}", &self.key));
        for c in &self.rows {
            let state = if c["positive"] == true {
                &lang["praise"]
            } else if c["resolved"] == true {
                &lang["resolved"]
            } else {
                &lang["pending"]
            };
            md += &format!(
                "\n## #{} p.{} {} {}\n\n> {}\n\n{}\n",
                c["number"],
                c["page"],
                state,
                if c["ai"] == true {
                    &lang["aiBadge"]
                } else {
                    ""
                },
                c["quote"].as_str().unwrap_or(""),
                c["text"].as_str().unwrap_or("")
            );
            for r in c["replies"].as_array().unwrap() {
                md += &format!(
                    "\n- {}　{}\n",
                    &lang["reply"],
                    r["text"].as_str().unwrap_or("")
                )
            }
        }
        fs::write(self.dir.join("review_comments.md"), md)?;
        Ok(())
    }
    pub fn resolve(&self, row: &Value) -> Value {
        let mut c = row.clone();
        let original = row["page"].as_u64().unwrap_or(1) as usize;
        let mut p = original.clamp(1, self.idx.pages.len());
        let mut rects = row["selection_rects"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut status = "current";
        let mut bbox = [
            row["x"].as_f64().unwrap_or(0.),
            row["y"].as_f64().unwrap_or(0.),
            row["w"].as_f64().unwrap_or(0.),
            row["h"].as_f64().unwrap_or(0.),
        ];
        if row["unplaced"] == true {
            status = "stale"
        } else if (row["pdf_mtime"].as_f64().unwrap_or(0.) - self.mtime).abs() >= 0.001 {
            status = "stale";
            let quote = row["quote"].as_str().unwrap_or("");
            let needle: String = quote.split_whitespace().collect();
            let mut hits = self.idx.texts.iter().enumerate().filter_map(|(i, text)| {
                let text: String = text.split_whitespace().collect();
                (!needle.is_empty() && text.contains(&needle)).then_some(i + 1)
            });
            if let Some(page) = hits.next()
                && hits.next().is_none()
                && let Some(boxes) = self.idx.locate(page, quote)
            {
                p = page;
                let pos = bounds(&boxes);
                if bbox[2] + bbox[3] < 0.008 {
                    bbox[0] = pos[0] + pos[2] / 2.;
                    bbox[1] = pos[1] + pos[3] / 2.
                } else {
                    bbox = pos;
                    rects = json!(boxes).as_array().unwrap().clone()
                }
                status = "moved"
            }
        }
        c["disp_page"] = json!(p);
        c["disp_rects"] = json!(rects);
        c["anchor_status"] = json!(status);
        for (k, v) in ["disp_x", "disp_y", "disp_w", "disp_h"].iter().zip(bbox) {
            c[*k] = json!(v)
        }
        c["has_snap"] = json!(self.snap(row["id"].as_str().unwrap_or("")).is_file());
        c
    }
    pub fn context(&self) -> Value {
        let threads=self.rows.iter().map(|c|{
            let v=self.resolve(c);
            let boxes=if v["disp_rects"].as_array().unwrap().is_empty(){json!([[v["disp_x"],v["disp_y"],v["disp_w"],v["disp_h"]]])}else{v["disp_rects"].clone()};
            json!({"id":c["id"],"number":c["number"],"text":c["text"],"quote":c["quote"],"new_quote":v["new_quote"],"resolved":c["resolved"],"replies":c["replies"],
            "positive":c["positive"]==true,"author":if c["ai"]==true{"ai"}else if c["guest"]==true{"guest"}else{"local"},"anchor_status":v["anchor_status"],"page":v["disp_page"],"boxes":boxes,"created_at":c["created_at"],"edited_at":c["edited_at"],
            "snapshot":if v["has_snap"]==true{Some(self.snap(c["id"].as_str().unwrap()))}else{None}})
        }).collect::<Vec<_>>();
        let pages = self
            .idx
            .texts
            .iter()
            .enumerate()
            .map(|(i, t)| json!({"page":i+1,"text":t}))
            .collect::<Vec<_>>();
        json!({"schema":"paper-review/1","version":self.version(),"pdf":self.path,"source_copy":source(&self.path),"comments":threads,"pages":pages})
    }
    pub fn version(&self) -> u64 {
        (self.mtime * 1000.).round() as u64
    }
    pub fn propose(&mut self, value: &Value) -> Result<Value> {
        ensure!(
            value["version"] == self.version(),
            "原稿の版が違います。最新のJSONを取得してください。"
        );
        let suggestions = value["suggestions"]
            .as_array()
            .context("suggestions が必要です")?;
        ensure!(
            (1..=100).contains(&suggestions.len()),
            "提案は1〜100件で指定してください"
        );
        let mut pending = vec![];
        for s in suggestions {
            let p = s["page"].as_u64().context("page が必要です")? as usize;
            let quote = string(s, "quote")?.trim();
            let text = string(s, "text")?.trim();
            ensure!(!text.is_empty(), "本文を入力してください");
            let rects = self
                .idx
                .locate(p, quote)
                .with_context(|| format!("{p}ページの引用を一意に特定できません"))?;
            if self.rows.iter().chain(pending.iter()).any(|c| {
                c["ai"] == true
                    && (c["positive"] == true) == (s["positive"] == true)
                    && c["page"] == p
                    && c["text"] == text
                    && c["quote"] == quote
            }) {
                continue;
            }
            let [x, y, w, h] = bounds(&rects);
            pending.push(json!({"page":p,"text":text,"quote":quote,"ai":true,"positive":s["positive"]==true,"x":x,"y":y,"w":w,"h":h,"selection_rects":rects}));
        }
        let mut numbers = vec![];
        for row in pending {
            numbers.push(self.append(row)?["number"].clone())
        }
        if !numbers.is_empty() {
            self.save()?
        }
        Ok(json!({"numbers":numbers,"added":numbers.len()}))
    }
    pub fn append(&mut self, mut row: Value) -> Result<Value> {
        let num = self
            .rows
            .iter()
            .filter_map(|c| c["number"].as_u64())
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .context("invalid number")?;
        for(k,v)in json!({"number":num,"id":id(10),"doc":self.key,"pdf_mtime":self.mtime,"created_at":now(),"replies":[],"resolved":false}).as_object().unwrap(){row[k]=v.clone()}
        self.snapshot(&row)?;
        self.rows.push(row.clone());
        Ok(self.resolve(&row))
    }
    pub fn resolve_selected(&mut self, v: &Value) -> Result<Value> {
        ensure!(
            v["version"] == self.version(),
            "原稿の版が違います。最新のJSONを取得してください。"
        );
        let ids: Vec<String> = serde_json::from_value(v["ids"].clone())?;
        let unique = ids.iter().collect::<std::collections::HashSet<_>>();
        ensure!(
            !ids.is_empty() && unique.len() == ids.len(),
            "対象のコメントIDを重複なく指定してください。"
        );
        let originals = if v["originals"].is_null() {
            None
        } else {
            Some(serde_json::from_value::<Vec<(String, String)>>(
                v["originals"].clone(),
            )?)
        };
        let mut changed = vec![];
        for id in ids {
            let row = self
                .rows
                .iter()
                .find(|c| c["id"] == id && c["positive"] != true)
                .context("解決する指摘を選び直してください。")?;
            if let Some(ref items) = originals {
                ensure!(
                    items.iter().any(|(i, t)| i == &id && row["text"] == *t),
                    "指摘が変更されました。選び直してください。"
                );
            }
            if row["resolved"] != true {
                changed.push(id)
            }
        }
        if !changed.is_empty() {
            for row in &mut self.rows {
                if changed.iter().any(|i| row["id"] == *i) {
                    row["resolved"] = json!(true)
                }
            }
            self.save()?;
        }
        Ok(json!({"resolved":changed.len(),"ids":changed}))
    }
    pub fn write(&mut self, method: &str, route: &str, v: &Value, guest: bool) -> Result<Value> {
        let path = route
            .strip_prefix("/api/comments")
            .context("invalid request")?;
        let reply = path.ends_with("/reply");
        let key = path.trim_start_matches('/').trim_end_matches("/reply");
        let txt = || -> Result<&str> {
            let t = string(v, "text")?.trim();
            ensure!(!t.is_empty(), "本文を入力してください");
            Ok(t)
        };
        let result = match (method, path) {
            ("POST", "") => {
                ensure!(
                    (v["pdf_mtime"].as_f64().unwrap_or(0.) - self.mtime).abs() < 0.000001,
                    "PDF changed"
                );
                let page = v["page"].as_u64().context("invalid page")? as usize;
                ensure!((1..=self.idx.pages.len()).contains(&page), "invalid page");
                let [x, y, w, h] = rect(&json!([v["x"], v["y"], v["w"], v["h"]]))?;
                let quote = v["quote"].as_str().unwrap_or("");
                let rects = if v["selection"].is_array() {
                    self.idx
                        .locate(page, quote)
                        .unwrap_or_else(|| vec![[x, y, w, h]])
                } else {
                    vec![]
                };
                self.append(json!({"page":page,"x":x,"y":y,"w":w,"h":h,"quote":quote,"text":txt()?,"guest":guest,"positive":v["positive"]==true,"selection_rects":rects}))?
            }
            ("POST", "/resolve") if !guest => return self.resolve_selected(v),
            ("POST", "/resolve-all" | "/resolve-stale") if !guest => {
                let mut n = 0;
                for i in 0..self.rows.len() {
                    if self.rows[i]["positive"] != true
                        && self.rows[i]["resolved"] != true
                        && (path == "/resolve-all"
                            || self.resolve(&self.rows[i])["anchor_status"] == "stale")
                    {
                        self.rows[i]["resolved"] = json!(true);
                        n += 1;
                    }
                }
                json!({"resolved":n})
            }
            _ => {
                let i = self
                    .rows
                    .iter()
                    .position(|c| c["id"] == key)
                    .context("not found")?;
                let row = &mut self.rows[i];
                match method {
                    "DELETE" if !guest => {
                        self.rows.remove(i);
                        json!({"deleted":key})
                    }
                    "POST" if reply => {
                        row["replies"].as_array_mut().unwrap().push(
                            json!({"id":id(8),"text":txt()?,"created_at":now(),"guest":guest}),
                        );
                        self.resolve(&self.rows[i])
                    }
                    "PATCH" if !guest => {
                        if row["positive"] != true && v["resolved"].is_boolean() {
                            row["resolved"] = v["resolved"].clone()
                        }
                        if v["text"].is_string() {
                            let msg = if let Some(rid) = v["reply_id"].as_str() {
                                row["replies"]
                                    .as_array_mut()
                                    .unwrap()
                                    .iter_mut()
                                    .find(|r| r["id"] == rid)
                                    .context("reply missing")?
                            } else {
                                row
                            };
                            ensure!(
                                v["original"].is_null() || v["original"] == msg["text"],
                                "別の画面で変更されました"
                            );
                            if v["reply_id"].is_null() && v["positive"].is_boolean() {
                                msg["positive"] = v["positive"].clone();
                                if msg["positive"] == true {
                                    msg["resolved"] = json!(false)
                                }
                            }
                            msg["text"] = json!(txt()?);
                            msg["edited_at"] = json!(now());
                        }
                        self.resolve(&self.rows[i])
                    }
                    _ => anyhow::bail!("操作できません"),
                }
            }
        };
        self.save()?;
        Ok(result)
    }
    pub fn export(&self, v: &Value) -> Result<Vec<u8>> {
        ensure!(
            (v["mtime"].as_f64().unwrap_or(0.) - self.mtime).abs() < 0.000001,
            "PDF changed"
        );
        ensure!(v["scope"] == "all" || v["scope"] == "open", "invalid scope");
        let rows = self
            .rows
            .iter()
            .filter(|r| v["scope"] == "all" || (r["resolved"] != true && r["positive"] != true))
            .map(|c| self.resolve(c))
            .collect::<Vec<_>>();
        pdf::export(&self.path, &self.idx, &rows, self.lang)
    }
}
