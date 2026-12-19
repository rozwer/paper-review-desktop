use super::*;
use std::process::{Command, Stdio};
use std::time::Duration;
use wait_timeout::ChildExt;
pub fn safe_name(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && !name.starts_with(['.', '-'])
            && !name.contains(['/', '\\', ':', '\n', '\r', '\0'])
            && Path::new(name).file_name().is_some_and(|s| s == name),
        "ファイル名を変更してください"
    );
    Ok(())
}
pub fn attach(pdf: &Path, name: &str, data: &[u8]) -> Result<PathBuf> {
    safe_name(name)?;
    ensure!(
        matches!(ext(Path::new(name)).as_str(), "tex" | "pptx"),
        "元ファイルはTeXかPPTXを指定してください"
    );
    let parent = review::folder(pdf).join("source");
    let key = id(32);
    let target = parent.join(&key).join(name);
    fs::create_dir_all(target.parent().unwrap())?;
    fs::write(&target, data)?;
    fs::write(parent.join("current"), key)?;
    Ok(target)
}
fn convert(source: &Path, target: &Path) -> Result<()> {
    let work = std::env::temp_dir().join(format!("paper-review-{}", id(16)));
    fs::create_dir_all(&work)?;
    let pptx = ext(source) == "pptx";
    let (mut cmd, out) = if pptx {
        let exe = [
            "/Applications/LibreOffice.app/Contents/MacOS/soffice",
            r"C:\Program Files\LibreOffice\program\soffice.exe",
        ]
        .into_iter()
        .find(|s| Path::new(s).is_file())
        .unwrap_or("soffice");
        let mut cmd = Command::new(exe);
        if cfg!(target_os = "macos") {
            cmd.env("SAL_USE_VCLPLUGIN", "osx");
        }
        let profile = url::Url::from_directory_path(work.join("profile"))
            .map_err(|_| anyhow::anyhow!("invalid temp path"))?;
        cmd.arg(format!("-env:UserInstallation={profile}"))
            .args([
                "--headless",
                "--convert-to",
                "pdf:impress_pdf_Export",
                "--outdir",
            ])
            .arg(&work)
            .arg(source);
        (
            cmd,
            work.join(source.file_name().unwrap()).with_extension("pdf"),
        )
    } else {
        let content = fs::read_to_string(source)?;
        let engine = content
            .lines()
            .take(12)
            .find_map(|line| {
                let lower = line.to_ascii_lowercase().replace(' ', "");
                lower
                    .strip_prefix("%!texprogram=")
                    .filter(|s| matches!(*s, "lualatex" | "xelatex" | "pdflatex"))
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "lualatex".into());
        let texdir = Path::new("/Library/TeX/texbin").join(&engine);
        let mut cmd = Command::new(if texdir.is_file() {
            texdir
        } else {
            PathBuf::from(engine)
        });
        cmd.args([
            "-no-shell-escape",
            "-interaction=nonstopmode",
            "-halt-on-error",
            "-jobname=preview",
        ])
        .arg(format!("-output-directory={}", work.display()))
        .arg(format!("./{}", filename(source)?))
        .env("openout_any", "p")
        .env("TEXMFOUTPUT", &work);
        (cmd, work.join("preview.pdf"))
    };
    cmd.current_dir(source.parent().unwrap())
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    for _ in 0..if pptx { 1 } else { 2 } {
        let mut child = cmd
            .spawn()
            .context("変換ソフトが見つかりません。作成済みのPDFからも開けます。")?;
        let Some(exit) = child.wait_timeout(Duration::from_secs(90))? else {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("変換がタイムアウトしました")
        };
        ensure!(
            exit.success() && out.is_file(),
            "変換に失敗しました。原稿と変換ソフトを確認してください。"
        );
    }
    fs::create_dir_all(target.parent().unwrap())?;
    fs::copy(out, target)?;
    Ok(())
}
pub fn path_input(path: PathBuf) -> Result<PathBuf> {
    ensure!(path.is_file(), "原稿が見つかりません");
    match ext(&path).as_str() {
        "pdf" => Ok(path),
        "tex" | "pptx" => {
            let name = filename(&path)?;
            let pdf = review::folder(&path).join(format!("{name}.pdf"));
            convert(&path, &pdf)?;
            attach(&pdf, &name, &fs::read(path)?)?;
            Ok(pdf)
        }
        _ => anyhow::bail!("PDF、TeX、PPTXを指定してください"),
    }
}
pub type File = (String, Vec<u8>);
pub fn upload(dir: &Path, key: &str, doc: File, source: Option<File>) -> Result<PathBuf> {
    safe_name(&doc.0)?;
    safe_name(key)?;
    let folder = dir.join(id(32));
    fs::create_dir_all(&folder)?;
    let pdf = folder.join(key);
    match ext(Path::new(&doc.0)).as_str() {
        "pdf" => {
            fs::write(&pdf, &doc.1)?;
            if let Some((name, data)) = source {
                attach(&pdf, &name, &data)?;
            }
        }
        "tex" | "pptx" => {
            let file = attach(&pdf, &doc.0, &doc.1)?;
            convert(&file, &pdf)?;
        }
        _ => anyhow::bail!("PDF、TeX、PPTXを指定してください"),
    }
    Ok(pdf)
}
