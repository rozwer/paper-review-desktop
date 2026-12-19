use crate::{box4, id, rect};
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, ImageFormat};
use lopdf::{Document, Object, dictionary, text_string};
use pdfium_render::prelude::*;
use serde_json::{Value, json};
use std::{cell::OnceCell, io::Cursor, path::Path};

thread_local! { static ENGINE: OnceCell<Pdfium> = const { OnceCell::new() }; }
pub fn init() -> Result<()> {
    let lib = Pdfium::pdfium_platform_library_name();
    let exe = std::env::current_exe()?;
    let dir = exe.parent().unwrap();
    let file = [
        dir.join(&lib),
        dir.join("../Frameworks").join(&lib),
        dir.join("../../pdfium/lib").join(&lib),
        dir.join("../../pdfium/bin").join(&lib),
    ]
    .into_iter()
    .find(|f| f.is_file())
    .context("PDFium library is missing")?;
    let engine = Pdfium::new(Pdfium::bind_to_library(file)?);
    ENGINE.with(|e| e.set(engine).unwrap());
    Ok(())
}
fn open<T>(path: &Path, f: impl FnOnce(&PdfDocument) -> Result<T>) -> Result<T> {
    ENGINE.with(|slot| {
        let engine = slot.get().context("PDF engine is not initialized")?;
        let doc = engine.load_pdf_from_byte_vec(std::fs::read(path)?, None)?;
        ensure!(!doc.pages().is_empty(), "PDFにページがありません");
        f(&doc)
    })
}
#[derive(Default)]
pub struct Index {
    pub pages: Vec<Value>,
    pub lines: Vec<Value>,
    pub texts: Vec<String>,
}
impl Index {
    pub fn read(path: &Path) -> Result<Self> {
        open(path, |doc| {
            let mut index = Self::default();
            for (i, page) in doc.pages().iter().enumerate() {
                let w = page.width().value as f64;
                let h = page.height().value as f64;
                ensure!(w > 0. && h > 0., "invalid page size");
                index.pages.push(json!({"index":i+1,"width":w,"height":h}));
                let mut text = String::new();
                let mut line = Line::default();
                if let Ok(content) = page.text() {
                    for glyph in content.chars().iter() {
                        let Some(ch) = glyph.unicode_char() else {
                            continue;
                        };
                        if ch == '\n' || ch == '\r' {
                            line.flush(i + 1, &mut index.lines, &mut text);
                            continue;
                        }
                        if ch.is_whitespace() {
                            line.space = true;
                            continue;
                        }
                        if ch.is_control() {
                            continue;
                        }
                        let Ok(bounds) = glyph.loose_bounds().or_else(|_| glyph.tight_bounds())
                        else {
                            continue;
                        };
                        let b = [
                            bounds.left().value as f64 / w,
                            1. - bounds.top().value as f64 / h,
                            bounds.right().value as f64 / w,
                            1. - bounds.bottom().value as f64 / h,
                        ]
                        .map(|v| v.clamp(0., 1.));
                        if let Some(last) = line.boxes.last() {
                            let height = (b[3] - b[1]).max(last[3] - last[1]);
                            if ((last[3] + last[1] - b[1] - b[3]) * 0.5).abs() > height * 0.65
                                || b[0] - last[2] > 0.08
                            {
                                line.flush(i + 1, &mut index.lines, &mut text);
                            }
                        }
                        if line.space && !line.boxes.is_empty() {
                            line.spaces.push(line.boxes.len())
                        }
                        line.space = false;
                        line.chars.push(ch);
                        line.boxes.push(b);
                    }
                }
                line.flush(i + 1, &mut index.lines, &mut text);
                index.texts.push(text);
            }
            Ok(index)
        })
    }
    pub fn locate(&self, page: usize, quote: &str) -> Option<Vec<[f64; 4]>> {
        let needle: String = quote.split_whitespace().collect();
        if needle.is_empty() {
            return None;
        }
        let mut content = String::new();
        let mut spans = Vec::new();
        for line in &self.lines {
            if line["p"] != page {
                continue;
            }
            let start = content.len();
            content.push_str(line["t"].as_str()?);
            spans.push((start, content.len(), line));
        }
        let a = content.find(&needle)?;
        if content.rfind(&needle)? != a {
            return None;
        }
        let b = a + needle.len();
        let mut rects = vec![];
        for (lo, hi, line) in spans {
            if a >= hi || b <= lo {
                continue;
            }
            let start = content[lo..lo.max(a)].chars().count();
            let end = content[lo..hi.min(b)].chars().count();
            let boxes = &line["c"].as_array()?[start..end];
            let mut r = [1_f64, 1., 0., 0.];
            for bx in boxes {
                let [x, y, right, bottom] = box4(bx).ok()?;
                r = [r[0].min(x), r[1].min(y), r[2].max(right), r[3].max(bottom)];
            }
            rects.push([
                r[0],
                r[1],
                (r[2] - r[0]).max(0.002),
                (r[3] - r[1]).max(0.002),
            ]);
        }
        (!rects.is_empty()).then_some(rects)
    }
    pub fn quote(&self, page: usize, [x, y, w, h]: [f64; 4]) -> String {
        let (x, y, w, h) = if w + h < 0.01 {
            (x - 0.16, y - 0.02, 0.32, 0.04)
        } else {
            (x, y, w, h)
        };
        let mut result = String::new();
        for line in &self.lines {
            if line["p"] != page {
                continue;
            }
            let mut piece = String::new();
            for (i, ch) in line["t"].as_str().unwrap().chars().enumerate() {
                if let Ok([a, b, c, d]) = box4(&line["c"][i])
                    && (x..=x + w).contains(&((a + c) * 0.5))
                    && (y..=y + h).contains(&((b + d) * 0.5))
                {
                    if line["spaces"].as_array().unwrap().iter().any(|n| *n == i) {
                        piece.push(' ')
                    }
                    piece.push(ch);
                }
            }
            if !piece.is_empty() {
                result.push_str(piece.trim());
                result.push('\n')
            }
        }
        result.trim().chars().take(512).collect()
    }
}
#[derive(Default)]
struct Line {
    chars: String,
    boxes: Vec<[f64; 4]>,
    space: bool,
    spaces: Vec<usize>,
}
impl Line {
    fn flush(&mut self, p: usize, out: &mut Vec<Value>, text: &mut String) {
        if self.boxes.is_empty() {
            return;
        }
        let mut b = [1_f64, 1., 0., 0.];
        for r in &self.boxes {
            b = [
                b[0].min(r[0]),
                b[1].min(r[1]),
                b[2].max(r[2]),
                b[3].max(r[3]),
            ]
        }
        out.push(json!({"p":p,"t":self.chars,"c":self.boxes,"b":b,"spaces":self.spaces}));
        if !text.is_empty() {
            text.push('\n')
        }
        for (i, ch) in self.chars.chars().enumerate() {
            if self.spaces.contains(&i) {
                text.push(' ')
            }
            text.push(ch)
        }
        *self = Self::default();
    }
}
pub fn render(path: &Path, page: usize) -> Result<DynamicImage> {
    open(path, |doc| {
        ensure!(
            page > 0 && page <= doc.pages().len() as usize,
            "Invalid page"
        );
        let pg = doc.pages().get((page - 1) as _)?;
        let cfg = PdfRenderConfig::new()
            .set_target_width(1500)
            .set_maximum_height(3600)
            .render_annotations(false);
        let bm = pg.render_with_config(&cfg)?;
        Ok(bm.as_image()?)
    })
}
pub fn png(img: &DynamicImage) -> Result<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png)?;
    Ok(buf.into_inner())
}

pub fn import(path: &Path, mtime: f64) -> Result<Vec<Value>> {
    let doc = Document::load(path)?;
    let mut out = vec![];
    for (p, page) in doc.get_pages() {
        for annot in doc.get_page_annotations(page)? {
            let Ok(raw) = annot.get(b"PaperReviewV1") else {
                continue;
            };
            let t: Value = serde_json::from_str(&lopdf::decode_text_string(raw)?)?;
            let [x, y, w, h] = rect(&t["box"])?;
            let mut replies = vec![];
            for reply in t["replies"].as_array().context("invalid replies")? {
                replies.push(json!({"id":id(8),"text":reply["text"].as_str().unwrap_or(""),"created_at":reply["created_at"].as_str().unwrap_or(""),"edited_at":reply["edited_at"],"guest":reply["guest"]}));
            }
            for r in t["rects"].as_array().context("invalid selection")? {
                rect(r)?;
            }
            out.push(json!({"id":id(10),"number":t["number"].as_u64().context("invalid number")?,"page":p,
                "doc":path.file_name().unwrap().to_string_lossy(),"pdf_mtime":mtime,"x":x,"y":y,"w":w,"h":h,
                "quote":t["quote"].as_str().unwrap_or(""),"selection_rects":t["rects"],"text":t["text"].as_str().context("invalid text")?,
                "created_at":t["created_at"].as_str().unwrap_or(""),"edited_at":t["edited_at"],"ai":t["ai"].as_bool().unwrap_or(false),
                "positive":t["positive"]==true,"guest":t["guest"].as_bool().unwrap_or(false),"unplaced":t["unplaced"],"resolved":t["resolved"].as_bool().unwrap_or(false),"replies":replies}));
        }
    }
    out.sort_by_key(|v| v["number"].as_u64());
    Ok(out)
}
fn nums(values: &[f64]) -> Object {
    Object::Array(values.iter().map(|x| Object::Real(*x)).collect())
}
pub fn export(
    path: &Path,
    idx: &Index,
    comments: &[Value],
    lang: crate::Locale,
) -> Result<Vec<u8>> {
    ensure!(!comments.is_empty(), "共有するコメントがありません");
    let mut doc = Document::load(path)?;
    for (p, oid) in doc.get_pages() {
        let mut annots = doc
            .get_dictionary(oid)?
            .get(b"Annots")
            .ok()
            .and_then(|a| doc.dereference(a).ok())
            .and_then(|(_, v)| v.as_array().ok())
            .cloned()
            .unwrap_or_default();
        annots.retain(|o| {
            doc.dereference(o)
                .ok()
                .and_then(|(_, v)| v.as_dict().ok())
                .is_none_or(|a| !a.has(b"PaperReviewV1"))
        });
        let page = idx
            .pages
            .get(p as usize - 1)
            .context("ページ情報を確認できません")?;
        let (w, h) = (
            page["width"].as_f64().unwrap(),
            page["height"].as_f64().unwrap(),
        );
        for c in comments.iter().filter(|c| c["disp_page"] == p) {
            let missing = matches!(c["anchor_status"].as_str(), Some("deleted" | "stale"));
            let [x, y, dx, dy] = if missing {
                [0.03, 0.03, 0., 0.]
            } else {
                box4(&json!([c["disp_x"], c["disp_y"], c["disp_w"], c["disp_h"]]))?
            };
            let rects = if missing {
                json!([])
            } else {
                c["disp_rects"].clone()
            };
            let thread = json!({"number":c["number"],"quote":c["quote"],"text":c["text"],"resolved":c["resolved"],
                "box":[x,y,dx,dy],"rects":rects,"replies":c["replies"],"positive":c["positive"]==true,"ai":c["ai"],"guest":c["guest"],
                "unplaced":missing,"created_at":c["created_at"],"edited_at":c["edited_at"]});
            let mut body = String::new();
            if missing {
                body.push_str(&lang["oldNote"]);
                body.push('\n');
            }
            let positive = c["positive"] == true;
            if positive {
                body.push_str(&lang["praise"]);
                body.push('　');
            }
            if c["ai"] == true {
                body.push_str(&lang["aiBadge"]);
                body.push('　');
            }
            body.push_str(c["text"].as_str().unwrap_or(""));
            if let Some(q) = c["quote"].as_str().filter(|q| !q.is_empty()) {
                body.push_str(&format!("\n\n{}　{q}", &lang["quote"]))
            }
            for reply in c["replies"].as_array().context("invalid replies")? {
                body.push_str(&format!(
                    "\n\n{}　{}",
                    &lang["reply"],
                    reply["text"].as_str().unwrap_or("")
                ))
            }
            let done = c["resolved"] == true;
            let mut ann = dictionary! {
                "Type"=>"Annot", "P"=>oid,"F"=>4, "T"=>text_string(&format!("Paper Review #{}",c["number"])),
                "Subj"=>text_string(if positive{&lang["praise"]}else if done{&lang["resolved"]}else{&lang["pending"]}),"Contents"=>text_string(&body),
                "C"=>nums(if positive{&[0.04,0.73,0.59]}else if done{&[0.19,0.78,0.53]}else{&[1.,0.75,0.12]}),
                "PaperReviewV1"=>text_string(&thread.to_string()),
                "Rect"=>nums(&[x*w,(1.-y-dy)*h,(x+dx)*w,(1.-y)*h]),
            };
            if rects.as_array().is_some_and(|a| !a.is_empty()) {
                ann.set("Subtype", "Highlight");
                let mut quads = vec![];
                for r in rects.as_array().unwrap() {
                    let [l, t, d, e] = rect(r)?;
                    let (l, r, t, b) = (l * w, (l + d) * w, (1. - t) * h, (1. - t - e) * h);
                    quads.extend([l, t, r, t, l, b, r, b]);
                }
                ann.set("QuadPoints", nums(&quads));
            } else if dx + dy > 0.008 {
                ann.set("Subtype", "Square");
            } else {
                ann.set("Subtype", "Text");
                ann.set("Name", "Comment");
                ann.set(
                    "Rect",
                    nums(&[x * w - 9., (1. - y) * h - 9., x * w + 9., (1. - y) * h + 9.]),
                );
            }
            annots.push(Object::Reference(doc.add_object(ann)));
        }
        doc.get_object_mut(oid)?
            .as_dict_mut()?
            .set("Annots", Object::Array(annots));
    }
    doc.prune_objects();
    let mut data = vec![];
    doc.save_to(&mut data)?;
    Ok(data)
}
