//! Save PDF (V2 slice 3, owner pick B2 A): Microsoft Edge, which comes with
//! Windows, prints a receipt page to a PDF file without showing a window
//! (`--headless`), the way the receipts were measured. Nothing is installed
//! and nothing leaves the PC. It runs in its own profile folder so a running
//! Edge isn't disturbed (that folder stays on this PC; the page Edge opens is
//! always named receipt.html). When Edge is missing or fails, the caller opens
//! the print window instead.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};

/// Edge is given this long to write the PDF.
const TIMEOUT: Duration = Duration::from_secs(60);

/// Where Edge is installed, in the order Windows usually has it.
fn candidates(env: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(env)
        .map(|base| PathBuf::from(base).join(r"Microsoft\Edge\Application\msedge.exe"))
        .collect()
}

/// Edge on this PC, if it is there.
pub fn find() -> Option<PathBuf> {
    candidates(|k| std::env::var_os(k)).into_iter().find(|p| p.is_file())
}

/// A file path as a `file:///` address, every byte outside the plain ones
/// written as %XX (a folder can have spaces or accents).
fn file_url(path: &Path) -> String {
    let plain = path.to_string_lossy().replace('\\', "/");
    let mut url = String::from("file:///");
    for b in plain.trim_start_matches('/').bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    url
}

/// Writes `page` (a receipt page) as a PDF at `out`. `work` holds the page
/// and the PDF while Edge works and is left empty; `profile` is Edge's own
/// folder for this.
pub fn save(page: &str, work: &Path, profile: &Path, out: &Path) -> Result<()> {
    let edge = find().ok_or_else(|| anyhow!("Microsoft Edge is not on this PC"))?;
    save_with(&edge, page, work, profile, out)
}

/// [`save`] with a given Edge. The page and the PDF hold a client's details,
/// so both leave the work folder whatever happens.
fn save_with(edge: &Path, page: &str, work: &Path, profile: &Path, out: &Path) -> Result<()> {
    std::fs::create_dir_all(work).with_context(|| format!("Could not create {}", work.display()))?;
    let src = work.join("receipt.html");
    let pdf = work.join("receipt.pdf");
    let _ = std::fs::remove_file(&pdf);
    let made = std::fs::write(&src, super::receipt::without_auto_print(page))
        .context("Could not write the page for Edge")
        .and_then(|()| run(edge, &src, &pdf, profile))
        .and_then(|()| std::fs::read(&pdf).context("Edge wrote no PDF"));
    let _ = std::fs::remove_file(&src);
    let _ = std::fs::remove_file(&pdf);
    let bytes = made?;
    if !bytes.starts_with(b"%PDF") {
        bail!("Edge's file is not a PDF");
    }
    std::fs::write(out, bytes).with_context(|| format!("Could not save {}", out.display()))
}

/// Ends Edge and the helpers it started, which would otherwise keep its
/// profile folder busy for the next PDF.
fn end(child: &mut std::process::Child) {
    let mut cmd = Command::new("taskkill");
    cmd.args(["/T", "/F", "/PID", &child.id().to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    hidden(&mut cmd);
    let _ = cmd.status();
    let _ = child.kill();
    let _ = child.wait();
}

/// No console window flashes up.
fn hidden(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // CREATE_NO_WINDOW
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

fn run(edge: &Path, src: &Path, pdf: &Path, profile: &Path) -> Result<()> {
    let mut cmd = Command::new(edge);
    cmd.args([
        "--headless=new",
        "--disable-gpu",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-extensions",
        "--no-pdf-header-footer",
    ])
    .arg(format!("--user-data-dir={}", profile.display()))
    .arg(format!("--print-to-pdf={}", pdf.display()))
    .arg(file_url(src))
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    hidden(&mut cmd);
    let mut child = cmd.spawn().context("Could not start Microsoft Edge")?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return if pdf.is_file() { Ok(()) } else { Err(anyhow!("Edge ended ({status}) without a PDF")) };
        }
        if started.elapsed() > TIMEOUT {
            end(&mut child);
            bail!("Edge took too long to make the PDF");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_is_looked_for_where_windows_installs_it() {
        let env = |k: &str| match k {
            "ProgramFiles(x86)" => Some(OsString::from(r"C:\Program Files (x86)")),
            "LOCALAPPDATA" => Some(OsString::from(r"C:\Users\Alex\AppData\Local")),
            _ => None,
        };
        assert_eq!(
            candidates(env),
            [
                PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
                PathBuf::from(r"C:\Users\Alex\AppData\Local\Microsoft\Edge\Application\msedge.exe"),
            ]
        );
    }

    #[test]
    fn a_folder_with_spaces_or_accents_becomes_a_working_address() {
        assert_eq!(
            file_url(Path::new(r"C:\Users\José Pérez\Acervus\receipts\pdf-work\receipt.html")),
            "file:///C:/Users/Jos%C3%A9%20P%C3%A9rez/Acervus/receipts/pdf-work/receipt.html"
        );
    }

    /// Edge missing or ending without a PDF leaves nothing in the work folder,
    /// not even a PDF left from before.
    #[test]
    fn a_failed_pdf_leaves_no_client_details_behind() {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join("work");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(work.join("receipt.pdf"), b"%PDF old").unwrap();
        let out = dir.path().join("out.pdf");
        let no_edge = dir.path().join("msedge.exe");
        assert!(save_with(&no_edge, "<p>Marta Quiroga</p>", &work, &dir.path().join("profile"), &out).is_err());
        // where.exe ends at once with an error and writes no PDF.
        let quits = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\where.exe");
        assert!(save_with(&quits, "<p>Marta Quiroga</p>", &work, &dir.path().join("profile"), &out).is_err());
        assert_eq!(std::fs::read_dir(&work).unwrap().count(), 0);
        assert!(!out.exists());
    }

    /// Makes a real PDF with this PC's Edge (V2 slice 3's check):
    /// `cargo test -- --ignored edge_makes_a_pdf`.
    #[test]
    #[ignore = "starts Microsoft Edge"]
    fn edge_makes_a_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("Recibo 000024 · PA-0100-01.pdf");
        let page = "<!doctype html><html><head><meta charset=utf-8><title>Receipt</title></head><body><p>Préstamos Aurora · PA-0100-01</p></body></html>";
        save(page, &dir.path().join("work"), &dir.path().join("profile"), &out).unwrap();
        assert!(std::fs::read(&out).unwrap().starts_with(b"%PDF"));
        assert_eq!(std::fs::read_dir(dir.path().join("work")).unwrap().count(), 0, "the work folder is left empty");
    }
}
