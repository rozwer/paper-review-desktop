use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    io::Write,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use wait_timeout::ChildExt;

fn ts() -> Command {
    let exe = std::env::var_os("TAILSCALE_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            [
                "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
                r"C:\Program Files\Tailscale\tailscale.exe",
            ]
            .iter()
            .map(PathBuf::from)
            .find(|p| p.is_file())
            .unwrap_or("tailscale".into())
        });
    Command::new(exe)
}
fn command(args: &[&str]) -> Result<String> {
    let output = ts()
        .args(args)
        .stdin(Stdio::null())
        .output()
        .context("Tailscale CLIを確認してください")?;
    ensure!(output.status.success(), "Tailscaleの接続を確認してください");
    Ok(String::from_utf8(output.stdout)?)
}
pub fn identity() -> Result<(String, String)> {
    let state: Value = serde_json::from_str(&command(&["status", "--json"])?)?;
    ensure!(
        state["BackendState"] == "Running",
        "Tailscaleに接続してください"
    );
    let login = string(
        &state["User"][state["Self"]["UserID"].to_string()],
        "LoginName",
    )?;
    let dns = string(&state["Self"], "DNSName")?.trim_end_matches('.');
    ensure!(
        !dns.is_empty() && !login.is_empty(),
        "Tailscaleにログインしてください"
    );
    Ok((dns.to_owned(), login.to_lowercase()))
}
pub fn targets() -> Result<Vec<Value>> {
    let output = command(&["file", "cp", "--targets"])?;
    Ok(output
        .lines()
        .filter_map(|l| {
            let mut fields = l.split_whitespace();
            let ip = fields.next()?.parse::<std::net::Ipv4Addr>().ok()?;
            Some(json!({"ip":ip.to_string(),"name":fields.next()?.trim_end_matches('.')}))
        })
        .collect())
}
pub fn send(device: &Value, pdf: &[u8]) -> Result<Value> {
    ensure!(targets()?.contains(device), "送信先を選び直してください");
    let name = format!(
        "review-{}.pdf",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    let mut proc = ts()
        .args([
            "file",
            "cp",
            "--name",
            &name,
            "-",
            &format!("{}:", string(device, "ip")?),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    let mut input = proc.stdin.take().context("Taildrop stdin")?;
    let bytes = pdf.to_vec();
    let writer = std::thread::spawn(move || input.write_all(&bytes));
    let Some(exit) = proc.wait_timeout(Duration::from_secs(120))? else {
        let _ = proc.kill();
        let _ = proc.wait();
        anyhow::bail!("送信タイムアウト")
    };
    ensure!(
        exit.success() && matches!(writer.join(), Ok(Ok(()))),
        "Taildropで送信できませんでした"
    );
    Ok(json!({"filename":name}))
}
fn config() -> Result<Value> {
    Ok(serde_json::from_str(&command(&[
        "serve", "status", "--json",
    ])?)?)
}
pub struct Live {
    pub doc: String,
    pub host: String,
    pub owner: String,
    pub guest: String,
    pub prefix: String,
    pub expires: i64,
    process: Child,
}
impl Drop for Live {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
impl Live {
    pub fn active(&mut self) -> bool {
        chrono::Utc::now().timestamp_millis() < self.expires
            && matches!(self.process.try_wait(), Ok(None))
    }
    pub fn details(&self) -> Result<Value> {
        let url = format!("https://{}{}/", self.host, self.prefix);
        let qr = qrcode::QrCode::new(&url)?
            .render::<qrcode::render::svg::Color>()
            .build();
        Ok(
            json!({"doc":self.doc,"guest":self.guest,"url":url,"expires":self.expires,"qr":format!("data:image/svg+xml;base64,{}",STANDARD.encode(qr))}),
        )
    }
    pub fn start(key: &str, settings: &Value, port: u16) -> Result<Self> {
        let (dns, owner) = identity()?;
        let guest = match string(settings, "mode")? {
            "personal" => String::new(),
            "friend" => {
                let name = string(settings, "login")?.trim().to_lowercase();
                ensure!(
                    name.contains('@') && !name.contains(char::is_whitespace),
                    "ログイン名を確認してください"
                );
                name
            }
            _ => anyhow::bail!("Invalid mode"),
        };
        let mins = settings["minutes"].as_i64().context("duration")?;
        ensure!(matches!(mins, 30 | 60 | 180), "invalid duration");
        let state = config()?.to_string();
        let public = (8470..8570)
            .find(|p| !state.contains(&p.to_string()))
            .context("空きポートがありません")?;
        let host = format!("{dns}:{public}");
        let target = format!("http://127.0.0.1:{port}");
        let child = ts()
            .args(["serve", &format!("--https={public}"), &target])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut live = Self {
            doc: key.into(),
            owner,
            guest,
            host,
            prefix: format!("/r/{}", id(32)),
            expires: chrono::Utc::now().timestamp_millis() + mins * 60000,
            process: child,
        };
        let until = Instant::now() + Duration::from_secs(6);
        while Instant::now() < until && live.active() {
            let cfg = config()?;
            ensure!(cfg["AllowFunnel"][&live.host] != true, "Funnelは使えません");
            if cfg["Foreground"].as_object().is_some_and(|map| {
                map.values().any(|v| {
                    v["Web"][&live.host]["Handlers"]["/"]["Proxy"]
                        .as_str()
                        .is_some_and(|p| p.trim_end_matches('/') == target)
                })
            }) {
                return Ok(live);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        anyhow::bail!("Tailscale ServeのHTTPS設定を確認してください")
    }
}
