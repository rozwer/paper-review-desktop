#![cfg_attr(
    all(target_os = "windows", feature = "windowed"),
    windows_subsystem = "windows"
)]
mod i18n;
use i18n::Locale;
mod pdf;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};
fn now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}
fn id(n: usize) -> String {
    uuid::Uuid::new_v4().simple().to_string()[..n].to_owned()
}
fn box4(value: &Value) -> Result<[f64; 4]> {
    Ok(serde_json::from_value(value.clone())?)
}
fn rect(value: &Value) -> Result<[f64; 4]> {
    let r = box4(value)?;
    ensure!(
        r.iter().all(|x| (0.0..=1.0).contains(x)),
        "invalid coordinates"
    );
    Ok(r)
}
mod review;
use review::Review;
fn filename(p: &Path) -> Result<String> {
    Ok(p.file_name()
        .and_then(|s| s.to_str())
        .context("invalid filename")?
        .to_owned())
}
fn ext(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn valid_id(s: &str) -> bool {
    s.len() == 10 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key].as_str().with_context(|| format!("{key} が必要です"))
}
fn cli(args: &[String]) -> Result<()> {
    pdf::init()?;
    let p = std::path::absolute(args.get(1).context("Specify a PDF")?)?;
    let mut review = Review::open(&p, Locale::system())?;
    match args[0].as_str() {
        "read" => println!("{}", serde_json::to_string_pretty(&review.context())?),
        "propose" | "resolve" => {
            let value = serde_json::from_slice(&fs::read(
                args.get(2).context("Specify suggestions.json")?,
            )?)?;
            println!(
                "{}",
                if args[0] == "resolve" {
                    review.resolve_selected(&value)?
                } else {
                    review.propose(&value)?
                }
            )
        }
        "export" => {
            use std::io::Write;
            let pdf = review.export(&json!({"mtime":review.mtime,"scope":"all"}))?;
            fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(args.get(2).context("Specify a new PDF filename")?)?
                .write_all(&pdf)?;
        }
        _ => anyhow::bail!("unknown command"),
    }
    Ok(())
}
mod inputs;
mod network;
mod server;
fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if matches!(
        args.first().map(String::as_str),
        Some("read" | "propose" | "resolve" | "export")
    ) {
        return cli(&args);
    }
    let mut paths = vec![];
    let mut desktop = true;
    let mut smoke = false;
    let mut source = None;
    let mut port = 0;
    let mut iter = args.into_iter();
    while let Some(a) = iter.next() {
        match a.as_str() {
            "--no-browser" => desktop = false,
            "--smoke" => smoke = true,
            "--source" => {
                source = Some(PathBuf::from(
                    iter.next().context("元ファイルを指定してください")?,
                ))
            }
            "--port" => port = iter.next().context("port")?.parse()?,
            _ => paths.push(std::path::absolute(a)?),
        }
    }
    if let Some(src) = source {
        ensure!(
            paths.len() == 1 && paths[0].is_file() && ext(&paths[0]) == "pdf",
            "--source はPDF 1件と指定してください"
        );
        inputs::attach(&paths[0], &filename(&src)?, &fs::read(&src)?)?;
    }
    if !desktop && port == 0 {
        port = std::env::var("PORT")
            .unwrap_or_default()
            .parse()
            .unwrap_or(0)
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let (stop, halt) = tokio::sync::oneshot::channel();
    let handle = std::thread::spawn(move || -> Result<()> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(server::run(paths, desktop, port, tx, halt))
    });
    let Ok(port) = rx.recv() else {
        return handle.join().unwrap();
    };
    let url = format!("http://127.0.0.1:{port}/");
    if !desktop {
        println!("{url}");
        return handle.join().unwrap();
    }
    use tao::{
        event::{Event, WindowEvent},
        event_loop::{ControlFlow, EventLoop},
        window::WindowBuilder,
    };
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Paper Review")
        .with_inner_size(tao::dpi::LogicalSize::new(1320., 860.))
        .build(&event_loop)?;
    let loaded = std::rc::Rc::new(std::cell::Cell::new(false));
    let signal = loaded.clone();
    let view = wry::WebViewBuilder::new()
        .with_url(&url)
        .with_navigation_handler(move |next| next.starts_with(&url))
        .with_ipc_handler(move |request| signal.set(request.body() == "ready"))
        .build(&window)?;
    let mut backend = Some((stop, handle));
    let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
    event_loop.run(move |event, _, flow| {
        let _keep = (&view, &window);
        *flow = if smoke {
            ControlFlow::WaitUntil(
                std::time::Instant::now() + std::time::Duration::from_millis(150),
            )
        } else {
            ControlFlow::Wait
        };
        if matches!(
            event,
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
        ) || smoke && (loaded.get() || std::time::Instant::now() >= end)
        {
            if let Some((shutdown, thread)) = backend.take() {
                let _ = shutdown.send(());
                let _ = thread.join();
            }
            if smoke && !loaded.get() {
                std::process::exit(1)
            }
            *flow = ControlFlow::Exit
        }
    })
}
