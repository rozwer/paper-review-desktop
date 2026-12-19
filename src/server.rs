use super::*;
use axum::{
    Json, Router,
    body::to_bytes,
    extract::{DefaultBodyLimit, FromRequest, Multipart, Request, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use std::{
    collections::{BTreeMap, HashMap},
    io::Write,
    sync::{Arc, Mutex},
};
use tokio::net::TcpListener;
type Params = HashMap<String, String>;
struct Library {
    dir: PathBuf,
    files: BTreeMap<String, PathBuf>,
    current: Option<Review>,
    first: Option<String>,
    live: Option<network::Live>,
    local: u16,
    proxy: u16,
    desktop: bool,
}
#[derive(Clone)]
struct App {
    library: Arc<Mutex<Library>>,
    remote: bool,
}
#[derive(Copy, Clone, PartialEq)]
enum Role {
    Local,
    Owner,
    Guest,
}
impl Library {
    fn expire(&mut self) {
        if self.live.as_mut().is_some_and(|l| !l.active()) {
            self.live = None
        }
    }
    fn auth(
        &mut self,
        remote: bool,
        headers: &HeaderMap,
        method: &str,
        path: &str,
        q: &Params,
    ) -> Option<(Role, String)> {
        self.expire();
        let get = |k: &str| headers.get(k).and_then(|h| h.to_str().ok()).unwrap_or("");
        if method != "GET" && get("x-paper-review") != "1" {
            return None;
        }
        let host = get("host");
        if !remote {
            let local = [
                format!("127.0.0.1:{}", self.local),
                format!("localhost:{}", self.local),
            ];
            let via_portless = std::env::var("PORTLESS_URL")
                .ok()
                .and_then(|s| url::Url::parse(&s).ok())
                .is_some_and(|u| u.authority() == host);
            if !local.iter().any(|s| s == host) && !via_portless {
                return None;
            }
            if headers.contains_key("tailscale-user-login") {
                return None;
            }
            return Some((Role::Local, path.into()));
        }
        let live = self.live.as_ref()?;
        let login = get("tailscale-user-login").to_lowercase();
        if host != live.host || login.is_empty() {
            return None;
        }
        let role = if login == live.owner {
            Role::Owner
        } else if login == live.guest {
            Role::Guest
        } else {
            return None;
        };
        let route = path.strip_prefix(&live.prefix)?;
        if method == "GET" && matches!(route, "/" | "/api/software") {
            return Some((role, route.into()));
        }
        if q.get("doc")? != &live.doc {
            return None;
        }
        let item = route.strip_prefix("/api/comments/").unwrap_or("");
        let allowed = match method {
            "GET" => matches!(
                route,
                "/api/doc" | "/api/text" | "/api/page" | "/api/comments" | "/api/quote"
            ),
            "POST" => {
                route == "/api/comments"
                    || item.strip_suffix("/reply").is_some_and(valid_id)
                    || (role == Role::Owner
                        && matches!(
                            route,
                            "/api/share"
                                | "/api/tailscale/status"
                                | "/api/tailscale/duration"
                                | "/api/tailscale/stop"
                                | "/api/comments/resolve-stale"
                                | "/api/comments/resolve"
                                | "/api/comments/resolve-all"
                        ))
            }
            "PATCH" | "DELETE" => role == Role::Owner && valid_id(item),
            _ => false,
        };
        allowed.then(|| (role, route.into()))
    }
    fn html(&self, role: Role, lang: Locale) -> String {
        let mut page = lang.html(include_str!("index.html"));
        let mut options = String::new();
        let mut option = |name: &str| {
            let s = name
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;");
            let selected = if self.first.as_deref() == Some(name) {
                " selected"
            } else {
                ""
            };
            options += &format!("<option{selected}>{s}</option>");
        };
        if role != Role::Local {
            let live = self.live.as_ref().unwrap();
            option(&live.doc);
            let who = if role == Role::Guest {
                "guest"
            } else {
                "owner"
            };
            page = page
                .replace("<body>", &format!("<body data-live=\"{who}\">"))
                .replace("/api/", &format!("{}/api/", live.prefix));
        } else {
            for name in self.files.keys() {
                option(name)
            }
            if self.desktop {
                page = page.replace("<body>", "<body data-desktop=\"true\">")
            }
        }
        page.replace("<!-- documents -->", &options)
    }
    fn dispatch(
        &mut self,
        (role, lang): (Role, Locale),
        method: &str,
        path: &str,
        q: &Params,
        mut files: HashMap<String, inputs::File>,
        data: &[u8],
    ) -> Result<Response> {
        let key = q.get("doc").map(String::as_str).unwrap_or("");
        let json = |v: Value| Ok(Json(v).into_response());
        match (method, path) {
            ("GET", "/") => return Ok(Html(self.html(role, lang)).into_response()),
            ("GET", "/api/software") => {
                return Ok(attachment("paper-review-source.zip", sources()?));
            }
            ("POST", "/api/save") if self.desktop => {
                let name = q.get("name").context("filename")?;
                inputs::safe_name(name)?;
                ensure!(
                    matches!(
                        ext(Path::new(name)).as_str(),
                        "pdf" | "json" | "tex" | "pptx" | "zip"
                    ),
                    "invalid file type"
                );
                let dest = dirs::download_dir().context("ダウンロードフォルダがありません")?;
                fs::create_dir_all(&dest)?;
                let mut out = dest.join(name);
                if out.exists() {
                    out = dest.join(format!("{}-{name}", id(6)))
                }
                fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(&out)?
                    .write_all(data)?;
                return json(json!({"name":filename(&out)?}));
            }
            ("POST", "/api/import") => {
                let doc = files.remove("document").context("原稿を選択してください")?;
                let mut name = doc.0.clone();
                if ext(Path::new(&name)) != "pdf" {
                    name += ".pdf"
                }
                if self.files.contains_key(&name) {
                    name = format!("{}-{name}", id(6))
                }
                let p = inputs::upload(&self.dir, &name, doc, files.remove("source"))?;
                let review = Review::open(&p, lang)?;
                fs::write(p.parent().unwrap().join("ready"), &name)?;
                self.files.insert(name.clone(), p);
                self.current = Some(review);
                return json(json!({"doc":name}));
            }
            ("POST", "/api/tailscale/stop") => {
                if role == Role::Owner {
                    // Revoke the link immediately, then close Serve after this response.
                    self.live.as_mut().context("session")?.expires = 0;
                } else {
                    self.live = None;
                }
                return json(json!({}));
            }
            ("POST", "/api/tailscale/duration") => {
                let input: Value = serde_json::from_slice(data)?;
                let minutes = input["minutes"].as_i64().context("duration")?;
                ensure!(matches!(minutes, 30 | 60 | 180), "invalid duration");
                let live = self.live.as_mut().context("session")?;
                live.expires = chrono::Utc::now().timestamp_millis() + minutes * 60_000;
                return json(live.details()?);
            }
            ("POST", "/api/tailscale/status") => {
                if self.live.is_none() {
                    network::identity()?;
                }
                return json(
                    json!({"session":self.live.as_ref().map(|l|l.details()).transpose()?}),
                );
            }
            ("POST", "/api/tailscale/targets") => return json(json!(network::targets()?)),
            _ => (),
        }
        let p = self.files.get(key).context("原稿が見つかりません")?;
        if self.current.as_ref().is_none_or(|r| r.key != key) {
            self.current = Some(Review::open(p, lang)?)
        }
        let r = self.current.as_mut().unwrap();
        r.lang = lang;
        r.reload()?;
        let local = role == Role::Local;
        let source = if local { review::source(p) } else { None };
        let arg = |k: &str| q.get(k).context("missing value");
        let page = || -> Result<usize> {
            let i = arg("page")?.parse()?;
            ensure!((1..=r.idx.pages.len()).contains(&i), "invalid page");
            Ok(i)
        };
        let v: Value = if data.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(data)?
        };
        match (method, path) {
            ("GET", "/api/doc") => json(
                json!({"doc":key,"mtime":r.mtime,"pages":r.idx.pages,"page_count":r.idx.pages.len(),"revision":r.rev(),"source":source.as_deref().map(filename).transpose()?,"live":self.live.is_some()}),
            ),
            ("GET", "/api/text") => json(json!(r.idx.lines)),
            ("GET", "/api/page") => {
                let i = page()?;
                if !r.cache.contains_key(&i) {
                    if r.cache.len() >= 8 {
                        r.cache.clear()
                    }
                    r.cache.insert(i, pdf::png(&pdf::render(p, i)?)?);
                }
                Ok(([(header::CONTENT_TYPE, "image/png")], r.cache[&i].clone()).into_response())
            }
            ("GET", "/api/quote") => json(
                json!({"quote":r.idx.quote(page()?,[arg("x")?.parse()?,arg("y")?.parse()?,arg("w")?.parse()?,arg("h")?.parse()?])}),
            ),
            ("GET", "/api/comments") => json(Value::Array(
                r.rows
                    .iter()
                    .map(|row| visible(r.resolve(row), local))
                    .collect(),
            )),
            ("GET", "/api/ai") => json(r.context()),
            ("POST", "/api/ai/propose") => json(r.propose(&v)?),
            ("GET", "/api/source") => {
                let s = source.context("元ファイルがありません")?;
                Ok(attachment(&filename(&s)?, fs::read(&s)?))
            }
            ("POST", "/api/source") => {
                let (name, bytes) = files
                    .remove("source")
                    .context("元ファイルを選択してください")?;
                inputs::attach(p, &name, &bytes)?;
                json(json!({"source":name}))
            }
            ("POST", "/api/share") => {
                Ok(([(header::CONTENT_TYPE, "application/pdf")], r.export(&v)?).into_response())
            }
            ("POST", "/api/tailscale/start") => {
                ensure!(self.live.is_none(), "共有を終了してください");
                self.live = Some(network::Live::start(key, &v, self.proxy)?);
                json(self.live.as_ref().unwrap().details()?)
            }
            ("POST", "/api/tailscale/send") => json(network::send(&v["device"], &r.export(&v)?)?),
            ("GET", s) if s.starts_with("/api/snap/") => {
                let cid = &s[10..];
                ensure!(
                    valid_id(cid) && r.rows.iter().any(|v| v["id"] == cid),
                    "invalid image"
                );
                Ok((
                    [(header::CONTENT_TYPE, "image/png")],
                    fs::read(r.snap(cid))?,
                )
                    .into_response())
            }
            ("POST" | "PATCH" | "DELETE", s) if s.starts_with("/api/comments") => {
                json(visible(r.write(method, s, &v, role == Role::Guest)?, local))
            }
            _ => anyhow::bail!("操作できません"),
        }
    }
}
fn visible(mut v: Value, local: bool) -> Value {
    if !local && let Some(obj) = v.as_object_mut() {
        obj.remove("context_before");
        obj.remove("context_after");
        obj.remove("has_snap");
    }
    v
}
fn attachment(name: &str, bytes: Vec<u8>) -> Response {
    let escaped: String = url::form_urlencoded::byte_serialize(name.as_bytes()).collect();
    (
        [(
            header::CONTENT_DISPOSITION,
            format!(
                "attachment; filename*=UTF-8''{}",
                escaped.replace('+', "%20")
            ),
        )],
        bytes,
    )
        .into_response()
}
fn sources() -> Result<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    macro_rules! add{($($name:literal),*)=>{$(
    zip.start_file($name,zip::write::SimpleFileOptions::default())?;
    zip.write_all(include_bytes!(concat!("../",$name)))?;
 )*}}
    add!(
        "Cargo.toml",
        "Cargo.lock",
        "LICENSE",
        "README.md",
        "src/main.rs",
        "src/index.html",
        "src/i18n.rs",
        "src/messages.json",
        "src/pdf.rs",
        "src/review.rs",
        "src/server.rs",
        "src/network.rs",
        "src/inputs.rs",
        "scripts/package.sh",
        "scripts/pdfium.sh",
        "docs/sample.pdf",
        "docs/reviewed.pdf",
        "docs/walkthrough.gif",
        "docs/review.png",
        "docs/batch.png",
        "docs/ai.png"
    );
    Ok(zip.finish()?.into_inner())
}
const LIMIT: usize = 150 * 1024 * 1024;
async fn respond(app: &App, request: Request, lang: Locale) -> Result<Response> {
    let path = request.uri().path().to_owned();
    let q = url::form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
        .into_owned()
        .collect::<Params>();
    let method = request.method().to_string();
    let headers = request.headers().clone();
    let auth = || {
        app.library
            .lock()
            .unwrap()
            .auth(app.remote, &headers, &method, &path, &q)
    };
    let forbidden = || StatusCode::FORBIDDEN.into_response();
    let Some((_, route)) = auth() else {
        return Ok(forbidden());
    };
    let mut files = HashMap::new();
    let mut body = Vec::new();
    if method == "POST" && matches!(route.as_str(), "/api/import" | "/api/source") {
        let mut parts = Multipart::from_request(request, &()).await?;
        while let Some(part) = parts.next_field().await? {
            if let Some(name) = part
                .file_name()
                .filter(|n| !n.is_empty())
                .map(str::to_owned)
            {
                files.insert(
                    part.name().unwrap_or("").to_owned(),
                    (name, part.bytes().await?.to_vec()),
                );
            }
        }
    } else if method != "GET" {
        body = to_bytes(
            request.into_body(),
            if route == "/api/save" {
                LIMIT
            } else {
                2 * 1024 * 1024
            },
        )
        .await?
        .to_vec();
    }
    let mut library = app.library.lock().unwrap();
    let Some((role, route)) = library.auth(app.remote, &headers, &method, &path, &q) else {
        return Ok(forbidden());
    };
    library.dispatch((role, lang), &method, &route, &q, files, &body)
}
async fn handler(State(app): State<App>, request: Request) -> Response {
    let lang = Locale::request(request.headers(), request.uri().query().unwrap_or(""));
    let mut res = respond(&app, request, lang).await.unwrap_or_else(|e| {
        let code = if e.to_string() == "PDF changed" {
            StatusCode::CONFLICT
        } else {
            StatusCode::BAD_REQUEST
        };
        (code, Json(json!({"error":lang.error(&e.to_string())}))).into_response()
    });
    for (k, v) in [
        ("cache-control", "no-store"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "no-referrer"),
        ("x-content-type-options", "nosniff"),
        ("cross-origin-resource-policy", "same-origin"),
    ] {
        res.headers_mut().insert(k, v.parse().unwrap());
    }
    res
}
pub async fn run(
    paths: Vec<PathBuf>,
    desktop: bool,
    port: u16,
    ready: std::sync::mpsc::Sender<u16>,
    stop: tokio::sync::oneshot::Receiver<()>,
) -> Result<()> {
    pdf::init()?;
    let dir = std::env::var_os("PAPER_REVIEW_HOME")
        .map(PathBuf::from)
        .unwrap_or(
            dirs::data_local_dir()
                .context("data directory")?
                .join("PaperReview"),
        )
        .join("documents");
    fs::create_dir_all(&dir)?;
    let mut files = BTreeMap::new();
    let mut first = None;
    for p in paths {
        let pdf = inputs::path_input(p)?;
        let name = filename(&pdf)?;
        first.get_or_insert(name.clone());
        ensure!(files.insert(name, pdf).is_none(), "同名の原稿があります");
    }
    for entry in fs::read_dir(&dir)?.flatten() {
        if let Ok(name) = fs::read_to_string(entry.path().join("ready"))
            && inputs::safe_name(&name).is_ok()
        {
            let p = entry.path().join(&name);
            if p.is_file() {
                files.entry(name).or_insert(p);
            }
        }
    }
    let local = TcpListener::bind(("127.0.0.1", port)).await?;
    let guest = TcpListener::bind(("127.0.0.1", 0)).await?;
    let port = local.local_addr()?.port();
    let library = Arc::new(Mutex::new(Library {
        dir,
        files,
        current: None,
        first,
        live: None,
        local: port,
        proxy: guest.local_addr()?.port(),
        desktop,
    }));
    let router = |remote| {
        Router::new()
            .fallback(handler)
            .layer(DefaultBodyLimit::max(LIMIT))
            .with_state(App {
                library: library.clone(),
                remote,
            })
    };
    let main = axum::serve(local, router(false));
    let share = axum::serve(guest, router(true));
    ready.send(port)?;
    tokio::select! {
       res=main=>res?,
       res=share=>res?,
       _=stop=>(),
       _=tokio::signal::ctrl_c()=>(),
       _=async{loop{tokio::time::sleep(std::time::Duration::from_secs(1)).await;library.lock().unwrap().expire();}}=>()
    }
    library.lock().unwrap().live = None;
    Ok(())
}
